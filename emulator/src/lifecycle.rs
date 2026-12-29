use crate::{
    BluetoothState, BootState, Device, ErrorCode, OperationError, Session, Subscription,
    format_time, model::BootGate, protocol, qmp, read_json, timestamp, worker,
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{ErrorKind, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tokio::{
    process::Command,
    time::{Instant, sleep, timeout},
};

#[derive(Debug, Clone, Copy)]
pub struct StartOptions {
    pub wait: bool,
    /// Client-side deadline after QEMU starts. None uses the device default.
    pub wait_timeout: Option<Duration>,
    /// Open loopback GDB and UART sockets for this boot only.
    pub debug: bool,
}

impl StartOptions {
    fn validate(self) -> Result<()> {
        if let Some(limit) = self.wait_timeout {
            ensure!(
                self.wait && !limit.is_zero(),
                "仅等待启动时可指定大于零的超时时间"
            );
        }
        Ok(())
    }
}

/// Setup readback is independent of subsequent host status updates.
#[derive(Clone, Debug, Serialize)]
pub struct Started {
    pub status: Status,
    pub guest_preferences: Option<crate::guest::GuestPreferences>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct DebugPorts {
    pub gdb: u16,
    pub uart: u16,
}

#[derive(Serialize, Deserialize, Debug)]
pub(crate) struct Endpoints {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guest: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debug: Option<DebugPorts>,
    pub control: u16,
    pub service: u16,
    pub vnc: u16,
}
#[derive(Serialize, Deserialize, Debug)]
pub(crate) struct Run {
    pub instance_id: uuid::Uuid,
    pub session: String,
    pub pid: u32,
    pub created: f64,
    pub endpoints: Endpoints,
}
impl Run {
    fn alive(&self) -> Result<bool> {
        Ok(process_time(self.pid)? == Some(self.created as u64))
    }
}
fn system(pid: u32) -> Result<System> {
    let mut sys = System::new()?;
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[Pid::from_u32(pid)]),
        true,
        ProcessRefreshKind::nothing(),
    );
    Ok(sys)
}
pub(crate) fn process_time(pid: u32) -> Result<Option<u64>> {
    Ok(system(pid)?
        .process(Pid::from_u32(pid))
        .map(|p| p.start_time()))
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DeviceInfo {
    pub instance_id: uuid::Uuid,
    pub instance: String,
    /// Model identifier used at creation, e.g. n66.
    pub model: String,
    pub model_name: &'static str,
    pub version: String,
    pub screen: [u16; 2],
    pub pid: Option<u32>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Probe {
    pub qmp: String,
    pub panel_visible: bool,
    pub last_frame: Option<String>,
    pub bt_page_scan: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xring: Option<crate::XringDiagnostics>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ScreenState {
    Off,
    AlwaysOn,
    Awake,
}

impl Probe {
    /// XRING can display an always-on face without an interactive page.
    pub fn screen_state(&self) -> ScreenState {
        if !self.panel_visible {
            ScreenState::Off
        } else if self.xring.as_ref().is_some_and(|d| d.panel_idle) {
            ScreenState::AlwaysOn
        } else {
            ScreenState::Awake
        }
    }
}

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
    CheckPage,
    Ready,
}

impl BootProgress {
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
pub(crate) fn page_drawn(nodes: &[crate::WidgetNode]) -> bool {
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Exit {
    pub code: Option<i32>,
    pub reason: Option<String>,
    pub at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requested: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Status {
    #[serde(flatten)]
    pub device: DeviceInfo,
    pub session: Option<String>,
    pub started: Option<String>,
    pub logs: Option<PathBuf>,
    pub uart_updated: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debug: Option<DebugPorts>,
    pub boot: Option<BootState>,
    /// Counts guest resets during this worker session.
    pub boot_generation: Option<u64>,
    pub bluetooth: Option<BluetoothState>,
    /// Last clock message queued this boot. The guest has no acknowledgement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_sent: Option<String>,
    /// Failure of the boot-time synchronization, independent of manual changes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock_error: Option<OperationError>,
    #[serde(flatten)]
    pub probe: Option<Probe>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qmp_error: Option<OperationError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worker_error: Option<OperationError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit: Option<Exit>,
}
#[derive(Debug, Serialize)]
pub struct Stopped {
    pub instance: String,
    pub pid: u32,
    pub stopped: bool,
    pub reason: String,
}
#[derive(Debug, Serialize)]
pub struct Logs {
    pub instance: String,
    pub path: PathBuf,
    pub qemu: String,
    pub companion: String,
    pub uart: String,
}

// QEMU can close its TCP monitor before the final quit reply is read. Only
// the independent stdio SHUTDOWN event and a clean process exit in *this*
// session can confirm that case. EOF or a vanished PID alone prove nothing.
async fn confirm_closed_quit(dir: &Path, error: anyhow::Error) -> Result<()> {
    if !error.downcast_ref::<std::io::Error>().is_some_and(|e| {
        matches!(
            e.kind(),
            ErrorKind::UnexpectedEof
                | ErrorKind::ConnectionReset
                | ErrorKind::ConnectionAborted
                | ErrorKind::BrokenPipe
        )
    }) {
        return Err(error);
    }
    let path = dir.join("exit.json");
    // The caller's two-second quit deadline also covers this wait.
    while !path.try_exists()? {
        sleep(Duration::from_millis(20)).await;
    }
    let exit: Exit = read_json(&path)?;
    if exit.code == Some(0) && exit.reason.as_deref() == Some("host-qmp-quit") {
        return Ok(());
    }
    Err(error).with_context(|| format!("未确认正常关机，请检查 {}", path.display()))
}

fn tail(path: &Path, n: usize) -> Result<String> {
    tail_since(path, n, 0)
}

fn tail_since(path: &Path, n: usize, offset: u64) -> Result<String> {
    if !path.try_exists()? {
        return Ok(String::new());
    }
    let mut f = File::open(path)?;
    let start = f.metadata()?.len().saturating_sub(128 * 1024).max(offset);
    f.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<_> = text.lines().rev().take(n).collect();
    lines.reverse();
    Ok(lines.join("\n"))
}
fn modified(path: &Path) -> Result<Option<String>> {
    if !path.try_exists()? {
        return Ok(None);
    }
    Ok(Some(format_time(fs::metadata(path)?.modified()?)))
}

impl Device {
    pub(super) fn check_identity(&self) -> Result<()> {
        let current = self.host.device(&self.name)?;
        ensure!(
            self.config.instance_id == current.config.instance_id,
            crate::InstanceError::Replaced
        );
        Ok(())
    }

    fn current(&self) -> Result<Option<Run>> {
        self.check_identity()?;
        let path = self.path.join("current.json");
        if !path.try_exists()? {
            return Ok(None);
        }
        let run: Run = read_json(&path)?;
        ensure!(
            run.instance_id == self.config.instance_id,
            crate::InstanceError::Replaced
        );
        Ok(Some(run))
    }
    pub(super) fn active_run(&self) -> Result<Option<Run>> {
        if let Some(run) = self.current()?
            && run.alive()?
        {
            return Ok(Some(run));
        }
        Ok(None)
    }
    pub(super) fn running(&self) -> Result<Option<u32>> {
        Ok(self.active_run()?.map(|run| run.pid))
    }
    pub(super) fn active(&self) -> Result<Run> {
        self.active_run()?
            .ok_or(crate::InstanceError::NotRunning)
            .with_context(|| self.name.clone())
    }
    pub(super) fn active_in(&self, session: &str) -> Result<Run> {
        let run = self.active()?;
        ensure!(run.session == session, OperationError::changed());
        Ok(run)
    }
    pub(super) fn info(&self, pid: Option<u32>) -> DeviceInfo {
        DeviceInfo {
            instance_id: self.config.instance_id,
            instance: self.name.clone(),
            model: self.config.board.clone(),
            model_name: self.model.name,
            version: self.config.version.clone(),
            screen: self.model.screen,
            pid,
        }
    }
    pub(super) fn logs_dir(&self, id: &str) -> PathBuf {
        self.path.join("runs").join(id)
    }
    fn uart(&self, folder: &Path) -> PathBuf {
        folder.join(format!("uart{}.log", self.model.uart))
    }
    pub(super) fn uart_tail(&self, run: &Run, lines: usize) -> Result<String> {
        tail(&self.uart(&self.logs_dir(&run.session)), lines)
    }
    /// The most recent session's UART tail (128 KiB) survives a stop.
    /// A live sample is independent of Guest Tools, pairing and GDB.
    pub async fn faults(&self) -> Result<crate::faults::FaultReport> {
        self.fault_report(true).await
    }

    pub(crate) async fn fault_report(&self, registers: bool) -> Result<crate::faults::FaultReport> {
        let run = self.current()?.context("实例尚未启动过")?;
        let reset = self.logs_dir(&run.session).join("last-reset.json");
        let mut report = crate::faults::FaultReport {
            instance: self.name.clone(),
            session: run.session.clone(),
            last_reset: reset.try_exists()?.then(|| read_json(&reset)).transpose()?,
            live: None,
            live_error: None,
            uart: crate::faults::uart_faults(&self.uart_tail(&run, usize::MAX)?),
        };
        if registers && run.alive()? {
            match timeout(
                protocol::REQUEST_TIMEOUT,
                protocol::request(&run, protocol::Request::Cpu),
            )
            .await
            {
                Ok(Ok(sample)) => report.live = Some(sample),
                Ok(Err(e)) => report.live_error = Some(OperationError::classify(&e)),
                Err(_) => {
                    report.live_error = Some(OperationError {
                        code: ErrorCode::Timeout,
                        message: "读取 CPU 现场超时".into(),
                    })
                }
            }
        }
        Ok(report)
    }
    pub fn logs(&self, lines: usize) -> Result<Logs> {
        crate::console::validate_lines(lines)?;
        let run = self.current()?.context("实例尚未启动过")?;
        let path = self.logs_dir(&run.session);
        Ok(Logs {
            instance: self.name.clone(),
            qemu: tail(&path.join("qemu.log"), lines)?,
            companion: tail(&path.join("companion.log"), lines)?,
            uart: self.uart_tail(&run, lines)?,
            path,
        })
    }
    async fn health(run: &Run, timeout_secs: u8) -> Result<protocol::Health> {
        timeout(
            Duration::from_secs(u64::from(timeout_secs) + 1),
            protocol::request(run, protocol::Request::Status { timeout_secs }),
        )
        .await
        .context("等待管理进程超时")?
    }
    fn probe_seconds(&self) -> u8 {
        if cfg!(windows) && self.model.is_xring() {
            5
        } else {
            1
        }
    }

    pub(crate) async fn probe(&self, run: &Run) -> Result<Probe> {
        Self::health(run, self.probe_seconds())
            .await?
            .probe
            .map_err(anyhow::Error::new)
    }
    pub async fn status(&self) -> Result<Status> {
        self.status_for(None).await
    }
    async fn status_for(&self, session: Option<&str>) -> Result<Status> {
        let mut s = Status {
            device: self.info(None),
            session: None,
            started: None,
            logs: None,
            uart_updated: None,
            debug: None,
            boot: None,
            boot_generation: None,
            worker_error: None,
            bluetooth: None,
            time_sent: None,
            clock_error: None,
            probe: None,
            qmp_error: None,
            exit: None,
        };
        let Some(run) = self.current()? else {
            ensure!(session.is_none(), crate::InstanceError::NotRunning);
            return Ok(s);
        };
        ensure!(
            session.is_none_or(|id| id == run.session),
            OperationError::changed()
        );
        let dir = self.logs_dir(&run.session);
        s.session = Some(run.session.clone());
        s.started = Some(timestamp((run.created * 1000.0) as i64)?);
        s.uart_updated = modified(&self.uart(&dir))?;
        if run.alive()? {
            s.device.pid = Some(run.pid);
            s.debug = run.endpoints.debug;
            match Self::health(&run, self.probe_seconds()).await {
                Ok(h) => {
                    s.bluetooth = Some(h.bluetooth);
                    s.boot = Some(h.startup.boot);
                    s.boot_generation = Some(h.startup.generation);
                    s.time_sent = h.startup.time_sent;
                    s.clock_error = h.startup.clock.and_then(Result::err);
                    match h.probe {
                        Ok(p) => s.probe = Some(p),
                        Err(e) => s.qmp_error = Some(e),
                    }
                }
                Err(e) => s.worker_error = Some(OperationError::new(e, ErrorCode::TransportFailed)),
            }
        } else {
            ensure!(session.is_none(), crate::InstanceError::NotRunning);
            let path = dir.join("exit.json");
            let mut exit: Exit = if path.try_exists()? {
                read_json(&path)?
            } else {
                Exit {
                    code: None,
                    reason: Some("unobserved".to_owned()),
                    at: None,
                    requested: None,
                }
            };
            if dir.join("stop.txt").try_exists()? {
                exit.requested = Some(fs::read_to_string(dir.join("stop.txt"))?);
            }
            s.exit = Some(exit);
        }
        s.logs = Some(dir);
        Ok(s)
    }

    /// Observe state across restarts. A hung guest appears as Status::qmp_error.
    /// XRING activity counters refresh in place without waking idle observers.
    pub async fn subscribe_status(&self) -> Result<Subscription<Status>> {
        self.watch_status(None).await
    }
}

mod status;
pub(crate) use status::StatusStreams;

impl Session {
    /// Read only this run. Use Device::status for the last exit or a later run.
    pub async fn status(&self) -> Result<Status> {
        self.device.status_for(Some(self.id())).await
    }

    /// Like the frame stream, this subscription ends when this run ends.
    pub async fn subscribe_status(&self) -> Result<Subscription<Status>> {
        self.device.watch_status(Some(self.id.clone())).await
    }
}

impl Device {
    fn try_lock(&self, name: &str) -> Result<File> {
        let file = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.path.join(name))?;
        file.try_lock()
            .with_context(|| format!("{} 正在启动或停止", self.name))?;
        Ok(file)
    }
    pub(super) fn lifecycle_lock(&self) -> Result<File> {
        let lock = self.try_lock("lifecycle.lock")?;
        self.check_identity()?;
        Ok(lock)
    }
    /// Only a stopped, named instance may be removed. Keep both locks during deletion.
    pub fn delete(&self) -> Result<()> {
        let _lifecycle = self.lifecycle_lock()?;
        let _startup = self.startup_lock()?;
        std::fs::remove_dir_all(&self.path).with_context(|| format!("无法删除实例 {}", self.name))
    }
    /// The client may disappear at any time after spawning the supervisor.
    /// A second supervisor must not open these images until the first has
    /// either failed or made its live PID discoverable in current.json.
    pub(super) fn startup_lock(&self) -> Result<File> {
        let lock = self.try_lock("starting.lock")?;
        if let Some(pid) = self.running()? {
            return Err(crate::InstanceError::Running(pid)).context(self.name.clone());
        }
        Ok(lock)
    }
    async fn spawn(&self, debug: bool) -> Result<Run> {
        // The worker rechecks under this same lock before it opens the images.
        drop(self.startup_lock()?);
        ensure!(
            self.host.qemu.is_file(),
            "缺少文件 {}",
            self.host.qemu.display()
        );
        for name in self
            .model
            .firmware_files
            .iter()
            .chain(self.model.images())
            .chain(&["companion/companion.json"])
        {
            let path = self.path.join(name);
            ensure!(path.is_file(), "缺少文件 {}", path.display());
        }
        let session = chrono::Local::now().format("%Y%m%d-%H%M%S-%6f").to_string();
        let dir = self.logs_dir(&session);
        fs::create_dir_all(self.path.join("runs"))?;
        fs::create_dir(&dir).with_context(|| format!("创建运行目录 {}", dir.display()))?;
        let log = File::create(dir.join("companion.log"))?;
        let mut cmd = Command::new(&self.host.executable);
        cmd.arg(&self.name)
            .arg(self.config.instance_id.to_string())
            .arg(&session)
            .env("VELALAB_INSTANCES", &self.host.instances)
            .env("VELALAB_QEMU", &self.host.qemu)
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log);
        if debug {
            cmd.arg("--debug");
        }
        #[cfg(windows)]
        cmd.creation_flags(0x08000000 | 0x200);
        #[cfg(unix)]
        cmd.process_group(0);
        let mut worker = cmd.spawn().context("启动管理进程失败")?;
        let until = Instant::now() + Duration::from_secs(12);
        loop {
            if let Some(code) = worker.try_wait()? {
                bail!(
                    "{} 启动退出 ({code})\n{}\n{}",
                    self.name,
                    tail(&dir.join("qemu.log"), 12)?,
                    tail(&dir.join("companion.log"), 12)?
                );
            }
            // Don't keep opening current.json while the worker replaces it on Windows.
            if dir.join("ready").try_exists()? {
                let run = self.current()?.context("未找到启动记录")?;
                ensure!(run.session == session, "启动记录与当前实例不符");
                return Ok(run);
            }
            ensure!(
                Instant::now() < until,
                "等待启动超时，日志 {}",
                dir.display()
            );
            sleep(Duration::from_millis(50)).await;
        }
    }
    async fn check_boot_page(&self, service: &worker::Service) -> Result<()> {
        let nodes = service.inspect().await?.nodes;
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

    pub(super) fn boot_wait_limit(&self, sync: bool) -> Duration {
        let mut limit = Duration::from_secs(self.model.boot_seconds);
        if sync {
            limit += companion::CONNECT_TIMEOUT + companion::Operation::BootSync(None).timeout();
            if self.model.is_xring() {
                limit += crate::xring::CONTROLLER_TIMEOUT;
            }
        }
        limit
    }

    /// The worker owns this observation even if the client that started the
    /// device does not wait, disconnects, or exits before the first frame.
    pub(super) async fn wait_for_firmware(
        &self,
        service: &worker::Service,
        logs: &Path,
        after_reset: bool,
    ) -> Result<()> {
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
                if let Some(line) = uart.lines().find(|s| {
                    s.trim() == crate::faults::EXCEPTION
                        || s.contains("PANIC!!!")
                        || s.contains("Assertion failed panic:")
                }) {
                    bail!(
                        "固件启动时崩溃，实例已保留。{line}，日志 {}",
                        logs.display()
                    );
                }
            }
            let gate = self.model.boot_gate;
            let waiting = match boot.step(gate, &probe) {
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
    async fn started(&self, run: Run, options: StartOptions) -> Result<Started> {
        let preferences = if options.wait {
            let setup = run.endpoints.guest.is_some()
                && self.guest_settings()?.is_some_and(|s| s.setup.is_some());
            let limit = options
                .wait_timeout
                .unwrap_or_else(|| self.boot_wait_limit(setup));
            timeout(limit, async {
                protocol::request::<()>(&run, protocol::Request::WaitBoot).await?;
                if run.endpoints.guest.is_some() {
                    self.bind_session(run.session.clone())
                        .guest_started(setup, limit)
                        .await
                        .context("固件已启动，Guest Tools 就绪检查失败")
                } else {
                    Ok(None)
                }
            })
            .await
            .with_context(|| {
                format!(
                    "等待启动超时（{} 秒），实例继续运行，可用 status 查看进度",
                    limit.as_secs()
                )
            })??
        } else {
            None
        };
        let status = self.status_for(Some(&run.session)).await.with_context(|| {
            format!(
                "读取启动结果，日志 {}",
                self.logs_dir(&run.session).display()
            )
        })?;
        Ok(Started {
            status,
            guest_preferences: preferences,
        })
    }
    pub async fn start(&self, options: StartOptions) -> Result<Started> {
        options.validate()?;
        let run = {
            let _lock = self.lifecycle_lock()?;
            self.spawn(options.debug).await?
        };
        self.started(run, options).await
    }
    async fn stop_run(&self, run: Run, force: bool) -> Result<Stopped> {
        let dir = self.logs_dir(&run.session);
        let reason = if force {
            let sys = system(run.pid)?;
            let p = sys
                .process(Pid::from_u32(run.pid))
                .context("模拟器进程已退出")?;
            ensure!(p.start_time() == run.created as u64, "模拟器进程已改变");
            ensure!(p.kill(), "无法结束进程 {}", run.pid);
            "forced"
        } else {
            timeout(Duration::from_secs(2), async {
                let mut q = qmp::Socket::open(run.endpoints.control).await?;
                match q.execute("quit", serde_json::json!({})).await {
                    Ok(_) => Ok(()),
                    Err(e) => confirm_closed_quit(&dir, e).await,
                }
            })
            .await
            .context("QMP quit 超时 (2s)")??;
            "quit"
        };
        let deadline = Instant::now() + Duration::from_secs(4);
        while run.alive()? {
            ensure!(
                Instant::now() < deadline,
                "等待进程退出超时，PID {}",
                run.pid
            );
            sleep(Duration::from_millis(40)).await;
        }
        fs::write(dir.join("stop.txt"), reason)?;
        Ok(Stopped {
            instance: self.name.clone(),
            pid: run.pid,
            stopped: true,
            reason: reason.to_owned(),
        })
    }
    pub async fn stop(&self, force: bool) -> Result<Stopped> {
        let _lock = self.lifecycle_lock()?;
        self.stop_run(self.active()?, force).await
    }
    pub async fn restart(&self, force: bool, options: StartOptions) -> Result<Started> {
        options.validate()?;
        let run = {
            let _lock = self.lifecycle_lock()?;
            if let Some(run) = self.current()?
                && run.alive()?
            {
                self.stop_run(run, force).await?;
            }
            self.spawn(options.debug).await?
        };
        self.started(run, options).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn test_device(host: &crate::Host, name: &str) -> Result<Device> {
        let dir = host.path(name)?;
        fs::create_dir(&dir)?;
        let config = crate::Model::select("o66", None)?.config("test".into(), String::new());
        crate::write_json(&dir.join("device.json"), &config)?;
        host.device(name)
    }

    fn publish_run(d: &Device, session: &str) -> Result<()> {
        let pid = std::process::id();
        let run = Run {
            instance_id: d.config.instance_id,
            session: session.into(),
            pid,
            created: process_time(pid)?.context("缺少测试进程")? as f64,
            endpoints: Endpoints {
                guest: None,
                debug: None,
                control: 0,
                service: 0,
                vnc: 0,
            },
        };
        crate::write_json(&d.path.join("current.json"), &run)
    }

    #[tokio::test]
    async fn window_cannot_follow_a_restarted_device() -> Result<()> {
        let root = tempfile::tempdir()?;
        let host = crate::Host::new("worker", "qemu", root.path());
        let device = test_device(&host, "band")?;
        publish_run(&device, "1")?;
        let window = device.session()?;
        let list = device.subscribe_status().await?;
        let old = window.subscribe_status().await?;
        assert!(old.same_channel(&window.subscribe_status().await?));
        // Same device and PID, only the published run changes. Every old
        // operation must fail before trying to reach any worker endpoint.
        publish_run(&device, "2")?;
        let new = device.session()?.subscribe_status().await?;
        assert_eq!(new.borrow().as_ref().unwrap().session.as_deref(), Some("2"));
        assert_eq!(
            list.borrow().as_ref().unwrap().session.as_deref(),
            Some("2")
        );
        assert!(old.borrow().is_err());
        assert_eq!(window.id(), "1");
        for error in [
            device
                .session()?
                .interconnect_messages(
                    None,
                    Some(&crate::interconnect::Cursor {
                        session: window.id().into(),
                        after: 1,
                    }),
                )
                .await
                .unwrap_err(),
            window.subscribe_frames().await.unwrap_err(),
            window.subscribe_status().await.unwrap_err(),
            window.inspect().await.unwrap_err(),
            window.tap([100, 250], 80).await.unwrap_err(),
            window.raw_hardware().await.unwrap_err(),
            window.files().list("/data").await.unwrap_err(),
            window.registered_apps().await.unwrap_err(),
            window.shell("date").await.unwrap_err(),
            window.tasks().await.unwrap_err(),
            window.enable_app_events().await.unwrap_err(),
            window.gdb_script().unwrap_err(),
            window
                .read_log(crate::LogSource::System, 10, false, None)
                .await
                .unwrap_err(),
        ] {
            assert_eq!(
                crate::OperationError::classify(&error).code,
                crate::ErrorCode::SessionChanged
            );
        }
        Ok(())
    }

    #[test]
    fn worker_owns_startup_until_pid_is_published() -> Result<()> {
        let root = tempfile::tempdir()?;
        let host = crate::Host::new("worker", "qemu", root.path());
        let d = test_device(&host, "one")?;
        let other = test_device(&host, "two")?;
        let client = d.lifecycle_lock()?;
        let starting = d.startup_lock()?;
        drop(client); // Client cancelled before the worker published its PID.
        let _second_client = d.lifecycle_lock()?;
        assert!(host.device("one")?.startup_lock().is_err());
        drop(other.startup_lock()?);
        publish_run(&d, "1")?;
        drop(starting);
        assert!(d.startup_lock().is_err());
        Ok(())
    }

    #[tokio::test]
    async fn lost_quit_reply_requires_independent_clean_exit() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("exit.json");
        let closed = || std::io::Error::from(ErrorKind::ConnectionReset).into();
        // No record in this session, even if the TCP monitor has closed.
        assert!(
            timeout(
                Duration::from_millis(35),
                confirm_closed_quit(dir.path(), closed())
            )
            .await
            .is_err()
        );
        for (code, reason, accepted) in [
            (0, "guest-shutdown", false),
            (1, "host-qmp-quit", false),
            (0, "host-qmp-quit", true),
        ] {
            crate::write_json(&path, &serde_json::json!({"code":code,"reason":reason}))?;
            assert_eq!(
                confirm_closed_quit(dir.path(), closed()).await.is_ok(),
                accepted
            );
        }
        // A protocol rejection must never be converted to success.
        assert!(
            confirm_closed_quit(dir.path(), anyhow::anyhow!("QMP error"))
                .await
                .is_err()
        );
        Ok(())
    }
}
