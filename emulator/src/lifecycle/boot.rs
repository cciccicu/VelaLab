//! Observe firmware readiness without waking or changing the guest.
use super::{Probe, modified, tail_since};
use crate::{Device, qmp, worker};
use anyhow::{Context, Result, bail};
use std::{fs, path::Path, time::Duration};
use tokio::time::sleep;

/// Addresses, never observations. The firmware registers the UI and screen
/// services on the same loop. booting_completed_cb releases the startup
/// session. A zero session alone also describes uninitialized BSS.
#[derive(Clone, Copy)]
pub(crate) struct SystemSignals {
    pub(super) screen: u32,
    words: [u32; 3],
    session: usize,
}

impl SystemSignals {
    pub(crate) fn new(ui: u32, screen: u32, session: u32) -> Self {
        let mut words = [ui, screen, session];
        words.sort_unstable();
        Self {
            screen,
            words,
            session: words.partition_point(|v| *v < session),
        }
    }

    pub(crate) async fn ready(self, monitor: &mut qmp::Socket) -> Result<bool> {
        let data = monitor
            .read_ram(&self.words.map(|addr| addr..addr + 4))
            .await
            .context("读取原厂系统启动状态")?;
        let values =
            std::array::from_fn(|i| u32::from_le_bytes(data[i * 4..][..4].try_into().unwrap()));
        Ok(self.released(values))
    }

    fn released(self, mut values: [u32; 3]) -> bool {
        values.swap(2, self.session);
        let [a, b, session] = values;
        a != 0 && a == b && session == 0
    }
}

fn waiting(state: &str, scanning: bool) -> Option<&'static str> {
    if state != "running" {
        Some("QEMU 运行")
    } else if !scanning {
        Some("蓝牙开放连接")
    } else {
        None
    }
}

// Without a verified AP layout, retain the existing first-frame check.
// This is weaker evidence than a released startup session.
fn fallback(probe: &Probe) -> Option<&'static str> {
    waiting(&probe.qmp, probe.bt_page_scan).or(probe.last_frame.is_none().then_some("首帧"))
}

impl Device {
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
            let path = self.path.join(crate::canopus_manager::PENDING);
            if path.is_file() {
                use companion::Operation;
                limit += Operation::Watchfaces.timeout()
                    + Operation::InstallWatchface { path }.timeout()
                    + Operation::SetWatchface { id: String::new() }.timeout();
            }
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
    ) -> Result<()> {
        let mut phase = "";
        let uart_path = self.uart(logs);
        // A panic from a previous boot is still present in the same UART log.
        let offset = if after_reset && uart_path.try_exists()? {
            fs::metadata(&uart_path)?.len()
        } else {
            0
        };
        let mut uart_updated = None;
        loop {
            let pending = service
                .read_probe(self.boot_probe_seconds(), async |monitor, signals| {
                    let Some(layout) = signals else {
                        return Ok(fallback(&monitor.probe(self.model).await?));
                    };
                    let (state, scan) = monitor.run_and_scan().await?;
                    if let Some(reason) = waiting(&state, scan) {
                        return Ok(Some(reason));
                    }
                    // The radio can advertise before the UI loop is ready.
                    // Never enter the guest mailbox during that window.
                    Ok((!layout.ready(monitor).await?).then_some("原厂系统服务就绪"))
                })
                .await?;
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
            // The Guest barrier can block. Release QMP and check for a
            // boot fault before waiting on it, even on a healthy monitor.
            let next = if let Some(reason) = pending {
                reason
            } else if service.guest_ready().await? {
                return Ok(());
            } else {
                "原厂系统服务就绪"
            };
            if phase != next {
                log::info!("正在等待{next}");
                phase = next;
            }
            sleep(Duration::from_millis(200)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn released_session_needs_two_registered_services_in_any_address_order() {
        for (session, index) in [(4, 0), (12, 1), (20, 2)] {
            let layout = SystemSignals::new(16, 8, session);
            assert_eq!(layout.session, index);
            assert!(layout.words.is_sorted());
            assert!(!layout.released([0; 3]));
            for (a, b, token, ready) in [
                (0, 5, 0, false),
                (5, 7, 0, false),
                (5, 5, 9, false),
                (5, 5, 0, true),
            ] {
                let mut values = [a, b, token];
                values.swap(2, index);
                assert_eq!(layout.released(values), ready);
            }
        }
    }

    #[test]
    fn run_and_radio_do_not_require_a_panel_observation() {
        assert_eq!(waiting("paused", false), Some("QEMU 运行"));
        assert_eq!(waiting("running", false), Some("蓝牙开放连接"));
        assert_eq!(waiting("running", true), None);
    }

    #[test]
    fn unknown_images_require_a_frame_and_scan_but_not_a_lit_panel() {
        let mut probe = Probe {
            qmp: "running".into(),
            panel_visible: false,
            last_frame: None,
            xring: None,
            firmware_aod: None,
            bt_page_scan: false,
        };
        assert_eq!(fallback(&probe), Some("蓝牙开放连接"));
        probe.bt_page_scan = true;
        assert_eq!(fallback(&probe), Some("首帧"));
        probe.xring = Some(crate::XringDiagnostics::default());
        probe.xring.as_mut().unwrap().panel_idle = true;
        probe.last_frame = Some("stale".into());
        assert_eq!(fallback(&probe), None);
        probe.qmp = "paused".into();
        assert_eq!(fallback(&probe), Some("QEMU 运行"));
    }
}
