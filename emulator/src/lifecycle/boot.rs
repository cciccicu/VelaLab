//! Observe firmware readiness without waking or changing the guest.
use super::{Probe, ScreenState, modified, tail_since};
use crate::{Device, firmware::layout::BootGate, worker};
use anyhow::{Context, Result, bail, ensure};
use std::{fs, path::Path, time::Duration};
use tokio::time::{Instant, sleep};

/// Keep timing relative to signals from the guest. Formatting a fresh
/// disk may take tens of seconds before these signals occur.
#[derive(Default)]
struct BootProgress {
    frame: Option<String>,
    since: Option<Instant>,
    rejected: Option<(String, Instant, String)>,
    page_drawn: bool,
    pre_scan: bool,
}

#[derive(Debug, PartialEq)]
enum BootStep<'a> {
    Wait(&'a str),
    CheckService,
    CheckPage,
    Ready,
}

impl BootProgress {
    fn native_step(p: &Probe) -> BootStep<'static> {
        if p.qmp != "running" {
            BootStep::Wait("QEMU 运行")
        } else if !p.bt_page_scan {
            BootStep::Wait("蓝牙开放连接")
        } else {
            BootStep::CheckService
        }
    }

    fn step(&mut self, gate: BootGate, p: &Probe) -> BootStep<'_> {
        use BootStep::{CheckPage, Ready, Wait};
        if p.last_frame.is_none() {
            // The LCD controller clears its transfer timestamp on reset.
            *self = Self::default();
            return Wait("固件首帧");
        }
        if p.qmp != "running" {
            *self = Self::default();
            return Wait("QEMU 运行");
        }
        let radio = p.bt_page_scan;
        // XRING can open page scan just before its display goes idle. Only
        // report a ready device once the active dial and radio coincide.
        if p.xring.is_some() {
            if p.screen_state() != ScreenState::Awake {
                *self = Self::default();
                return Wait("固件点亮屏幕");
            }
            if !radio {
                self.pre_scan = true;
            }
            if self.pre_scan && (radio || self.frame != p.last_frame) {
                self.page_drawn = false;
                self.pre_scan = !radio;
            }
        }
        if gate == BootGate::ActivePage && !self.page_drawn {
            // A paired watch may draw its dial and already go to sleep
            // while the radio is coming up. Observe the actual page while
            // lit. Never wake it or infer a page from standby or a scan.
            if !p.panel_visible {
                return Wait("固件点亮屏幕");
            }
            // Between a static splash and radio startup a full discovery
            // can cost 68 MiB. Observe new frames, not the same rejected
            // picture every two seconds while the radio is still down.
            if let Some((frame, at, reason)) = &self.rejected
                && ((Some(frame) == p.last_frame.as_ref()
                    && (!radio || at.elapsed() < Duration::from_secs(2)))
                    || at.elapsed() < Duration::from_millis(400))
            {
                return Wait(reason);
            }
            self.frame.clone_from(&p.last_frame);
            return CheckPage;
        }
        if !radio {
            self.since = None;
            self.frame.clone_from(&p.last_frame);
            return Wait("蓝牙开放连接");
        }
        // n67 can produce one more logo frame before its dial. q63
        // draws an animated welcome page, so it must not require idle.
        let settle_ms = match gate {
            BootGate::NextFrame if self.frame == p.last_frame => return Wait("蓝牙开放后的下一帧"),
            BootGate::NextFrame => 1600,
            BootGate::AnimationEnd => {
                if self.frame != p.last_frame {
                    self.frame.clone_from(&p.last_frame);
                    self.since = None;
                }
                600
            }
            BootGate::ActivePage if p.xring.is_some() => 0,
            BootGate::ActivePage | BootGate::Scan => 600,
        };
        let elapsed = self.since.get_or_insert_with(Instant::now).elapsed();
        if elapsed < Duration::from_millis(settle_ms) {
            Wait("开机画面切换")
        } else {
            Ready
        }
    }

    fn page_observed(&mut self, frame: String, error: Option<String>) {
        let now = Instant::now();
        self.page_drawn = error.is_none();
        self.since = None;
        self.rejected = error.map(|reason| (frame, now, reason));
    }
}

// The transient full-screen containers that precede a dial are not a page.
// LVGL 8 can omit class names. Keep image-only dials and localized setup
// screens independent of language, widget counts and firmware addresses.
fn page_drawn(nodes: &[crate::WidgetNode]) -> bool {
    let Some((root, rest)) = nodes.split_first() else {
        return false;
    };
    rest.iter().any(|n| {
        n.visible != Some(false)
            && (n.bounds != root.bounds
                || n.text.as_ref().is_some_and(|s| !s.is_empty())
                || matches!(n.kind.as_str(), "image" | "img" | "wfimg"))
    })
}

// A welcome animation may cover a full-panel background image. Both
// are genuine widgets and can be inspected, but neither indicates that
// setup is ready. Keep still image-only dials and inset controls valid.
fn boot_animation(nodes: &[crate::WidgetNode]) -> bool {
    let Some(root) = nodes.first() else {
        return false;
    };
    let mut animation = false;
    for n in nodes.iter().filter(|n| n.visible != Some(false)) {
        if n.bounds != root.bounds || n.text.as_ref().is_some_and(|s| !s.is_empty()) {
            return false;
        }
        animation |= n.kind == "vg_anim_player";
    }
    animation
}

// Some devices construct the complete LVGL page while the LCD still shows
// a static splash. These are CRC-32s of *negative* frames on the supported
// firmware revisions (unscaled, tightly packed RGB888 in scanline order).
// Never identify a dial or application by its pixel contents. In particular
// a user dial with black borders and a centered clock must remain valid.
pub(crate) fn boot_image(frame: &crate::Frame, splash_crc: &[u32]) -> bool {
    const CRC: crc::Crc<u32> = crc::Crc::<u32>::new(&crc::CRC_32_ISO_HDLC);
    frame.rgb.iter().all(|&b| b == 0) || splash_crc.contains(&CRC.checksum(&frame.rgb))
}

impl Device {
    async fn check_boot_page(&self, service: &worker::Service) -> Result<()> {
        let nodes = service.inspect().await?.nodes;
        ensure!(page_drawn(&nodes), "开机页面尚未绘制");
        ensure!(
            !self.model.is_xring() || !crate::xring::starting_animation(&nodes),
            "XRING 正在播放开机动画"
        );
        ensure!(!boot_animation(&nodes), "全屏开机动画尚未结束");
        Ok(())
    }

    fn boot_probe_seconds(&self) -> u8 {
        if cfg!(windows) && self.model.is_xring() {
            15
        } else {
            5
        }
    }

    pub(crate) fn boot_wait_limit(&self, sync: bool) -> Duration {
        let mut limit = Duration::from_secs(self.model.boot_seconds);
        if sync {
            limit += companion::CONNECT_TIMEOUT
                + companion::Operation::BootSync {
                    locale: None,
                    twelve_hour: None,
                }
                .timeout();
            if self.model.is_xring() {
                limit += crate::xring::CONTROLLER_TIMEOUT;
            }
        }
        limit
    }

    /// The worker owns this observation even if the client that started the
    /// device does not wait, disconnects, or exits before the first frame.
    pub(crate) async fn wait_for_firmware(
        &self,
        service: &worker::Service,
        logs: &Path,
        after_reset: bool,
        setup: Option<&crate::Session>,
    ) -> Result<()> {
        let native = match setup {
            Some(session) if session.native_setup()? => Some(session),
            _ => None,
        };
        let mut boot = BootProgress::default();
        let mut phase = String::new();
        let uart_path = self.uart(logs);
        // A panic from a previous boot is still present in the same UART log.
        let offset = if after_reset && uart_path.try_exists()? {
            fs::metadata(&uart_path)?.len()
        } else {
            0
        };
        let mut uart_updated = None;
        loop {
            let probe = service.probe(self.boot_probe_seconds()).await?;
            // QMP can stay responsive after a panic inside the guest.
            let updated = modified(&uart_path)?;
            if updated != uart_updated {
                uart_updated = updated;
                let uart = tail_since(&uart_path, 120, offset)?;
                if let Some(line) = uart.lines().find(|line| crate::faults::is_fault(line)) {
                    bail!(
                        "固件启动时崩溃，实例已保留。{line}，日志 {}",
                        logs.display()
                    );
                }
            }
            let step = if native.is_some() {
                BootProgress::native_step(&probe)
            } else {
                boot.step(self.firmware.layout.boot_gate, &probe)
            };
            let waiting = match step {
                BootStep::CheckService => {
                    let session = native.context("缺少开发初始化会话")?;
                    if session.setup_ready().await? {
                        return Ok(());
                    }
                    "原厂系统服务就绪"
                }
                BootStep::Ready => return Ok(()),
                BootStep::Wait(reason) => reason,
                BootStep::CheckPage => {
                    let frame = probe.last_frame.clone().context("缺少固件送帧时间")?;
                    let error = self
                        .check_boot_page(service)
                        .await
                        .err()
                        .map(|e| format!("活动页面（{e:#}）"));
                    boot.page_observed(frame, error);
                    "活动页面"
                }
            };
            if phase != waiting {
                eprintln!("正在等待{waiting}");
                waiting.clone_into(&mut phase);
            }
            let interval = if probe.xring.is_some() && boot.page_drawn {
                50
            } else {
                200
            };
            sleep(Duration::from_millis(interval)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_boot_waits_for_the_radio_and_system_service_without_a_frame() {
        use BootStep::{CheckService, Wait};
        let mut p = Probe {
            qmp: "running".into(),
            panel_visible: false,
            last_frame: None,
            xring: None,
            bt_page_scan: false,
        };
        assert_eq!(BootProgress::native_step(&p), Wait("蓝牙开放连接"));
        p.bt_page_scan = true;
        assert_eq!(BootProgress::native_step(&p), CheckService);
        p.xring = Some(crate::XringDiagnostics::default());
        assert_eq!(BootProgress::native_step(&p), CheckService);
        p.qmp = "paused".into();
        assert_eq!(BootProgress::native_step(&p), Wait("QEMU 运行"));
    }

    #[test]
    fn xring_page_and_scan_must_coincide() {
        use BootStep::{CheckPage, Ready, Wait};
        let mut progress = BootProgress::default();
        let gate = BootGate::ActivePage;
        let mut p = Probe {
            xring: Some(crate::XringDiagnostics::default()),
            qmp: "running".into(),
            panel_visible: true,
            last_frame: Some("dial".into()),
            bt_page_scan: false,
        };
        assert_eq!(progress.step(gate, &p), CheckPage);
        progress.page_observed("dial".into(), None);
        assert_eq!(progress.step(gate, &p), Wait("蓝牙开放连接"));
        p.last_frame = Some("new screen".into());
        assert_eq!(progress.step(gate, &p), CheckPage);
        progress.page_observed("new screen".into(), None);
        p.bt_page_scan = true;
        assert_eq!(progress.step(gate, &p), CheckPage);
        progress.page_observed("new screen".into(), None);
        assert_eq!(progress.step(gate, &p), Ready);
        assert_eq!(p.screen_state(), ScreenState::Awake);
        p.xring.as_mut().unwrap().panel_idle = true;
        assert_eq!(p.screen_state(), ScreenState::AlwaysOn);
        assert_eq!(progress.step(gate, &p), Wait("固件点亮屏幕"));
        p.panel_visible = false;
        assert_eq!(p.screen_state(), ScreenState::Off);
        p.panel_visible = true;
        p.xring.as_mut().unwrap().panel_idle = false;
        assert_eq!(progress.step(gate, &p), CheckPage);
    }

    #[test]
    fn radio_scan_cannot_release_a_stale_frame() {
        use BootStep::{CheckPage, Ready, Wait};
        let mut progress = BootProgress::default();
        let gate = BootGate::ActivePage;
        let mut p = Probe {
            xring: None,
            qmp: "running".into(),
            panel_visible: true,
            last_frame: None,
            bt_page_scan: false,
        };
        assert_eq!(progress.step(gate, &p), Wait("固件首帧"));
        p.last_frame = Some("logo".into());
        assert_eq!(progress.step(gate, &p), CheckPage);
        progress.page_observed("logo".into(), Some("empty".into()));
        p.bt_page_scan = true;
        assert_eq!(progress.step(gate, &p), Wait("empty"));
        p.bt_page_scan = false;
        progress.rejected.as_mut().unwrap().1 = Instant::now() - Duration::from_secs(4);
        assert_eq!(progress.step(gate, &p), Wait("empty"));
        p.bt_page_scan = true;
        assert_eq!(progress.step(gate, &p), CheckPage);
        p.last_frame = Some("dial".into());
        p.qmp = "paused".into();
        assert_eq!(progress.step(gate, &p), Wait("QEMU 运行"));
        p.qmp = "running".into();
        p.panel_visible = false;
        assert_eq!(progress.step(gate, &p), Wait("固件点亮屏幕"));
        p.panel_visible = true;
        assert_eq!(progress.step(gate, &p), CheckPage);
        progress.page_observed("dial".into(), None);
        assert_eq!(progress.step(gate, &p), Wait("开机画面切换"));
        progress.since = Some(Instant::now() - Duration::from_secs(1));
        assert_eq!(progress.step(gate, &p), Ready);
        p.bt_page_scan = false;
        assert_eq!(progress.step(gate, &p), Wait("蓝牙开放连接"));
        p.last_frame = None;
        assert_eq!(progress.step(gate, &p), Wait("固件首帧"));
        p.last_frame = Some("logo".into());
        assert_eq!(progress.step(gate, &p), CheckPage);
        assert!(progress.rejected.is_none());
    }

    #[test]
    fn paired_dial_can_sleep_before_scan_without_waking_the_device() {
        use BootStep::{CheckPage, Ready, Wait};
        let mut progress = BootProgress::default();
        let gate = BootGate::ActivePage;
        let mut p = Probe {
            xring: None,
            qmp: "running".into(),
            panel_visible: false,
            last_frame: Some("dial".into()),
            bt_page_scan: true,
        };
        assert_eq!(progress.step(gate, &p), Wait("固件点亮屏幕"));
        p.panel_visible = true;
        p.bt_page_scan = false;
        assert_eq!(progress.step(gate, &p), CheckPage);
        progress.page_observed("dial".into(), None);
        p.panel_visible = false;
        assert_eq!(progress.step(gate, &p), Wait("蓝牙开放连接"));
        p.bt_page_scan = true;
        assert_eq!(progress.step(gate, &p), Wait("开机画面切换"));
        progress.since = Some(Instant::now() - Duration::from_secs(1));
        assert_eq!(progress.step(gate, &p), Ready);
    }

    #[test]
    fn first_frame_guard_does_not_require_a_known_dial() {
        let mut rgb = vec![0; 212 * 520 * 3];
        let frame = |data: &[u8]| crate::Frame {
            model: crate::Model::find("o66").unwrap(),
            raw_screen: false,
            captured: String::new(),
            rgb: data.into(),
        };
        assert!(boot_image(&frame(&rgb), &[]));
        // Even a small, centered monochrome time display can be a valid
        // user face. Brightness, location and occupied area are not gates.
        rgb[(260 * 212 + 106) * 3..(260 * 212 + 110) * 3].fill(255);
        assert!(!boot_image(&frame(&rgb), &[]));
    }

    #[test]
    fn empty_shell_does_not_confirm_first_page() {
        let root = crate::WidgetNode {
            id: 1,
            parent: None,
            kind: "object".into(),
            text: None,
            bounds: [0, 0, 211, 519],
            unclipped_bounds: None,
            properties: vec![],
            visible: None,
        };
        let mut layer = crate::WidgetNode {
            id: 2,
            parent: Some(1),
            kind: "pageview".into(),
            ..root.clone()
        };
        assert!(!page_drawn(&[]));
        assert!(!page_drawn(&[root.clone(), layer.clone()]));
        layer.kind = "image".into();
        assert!(page_drawn(&[root.clone(), layer.clone()]));
        let mut layers = vec![root.clone(), layer.clone()];
        assert!(!boot_animation(&layers));
        let mut player = layer.clone();
        player.id = 3;
        player.kind = "vg_anim_player".into();
        layers.push(player);
        assert!(boot_animation(&layers));
        layers[2].bounds = [4, 8, 32, 64];
        assert!(!boot_animation(&layers));
        layer.kind = "other".into();
        layer.bounds = [2, 3, 4, 5];
        assert!(page_drawn(&[root.clone(), layer.clone()]));
        layer.visible = Some(false);
        assert!(!page_drawn(&[root, layer]));
    }
}
