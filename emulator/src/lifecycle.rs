use crate::{
    BluetoothState, BootState, Device, ErrorCode, OperationError, Session, Subscription,
    format_time, protocol, qmp, read_json, timestamp,
};
use anyhow::{Context, Result, ensure};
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
    io::{AsyncBufReadExt, BufReader},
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
    #[serde(default)]
    pub guest_tools: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debug: Option<DebugPorts>,
    pub control: u16,
    pub service: u16,
    pub vnc: u16,
}
#[derive(Serialize, Deserialize, Debug)]
pub(crate) struct Run {
    pub(crate) instance_id: uuid::Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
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
        .filter(|p| p.status() != sysinfo::ProcessStatus::Zombie)
        .map(|p| p.start_time()))
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DeviceInfo {
    /// Stable ASCII key for paths and automation.
    pub instance: String,
    pub display_name: String,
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
    /// Live AOD sample. Absence means that only hardware diagnostics are available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmware_aod: Option<bool>,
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
    /// VM execution state, independent of the panel's power mode.
    pub fn paused(&self) -> bool {
        self.qmp == "paused"
    }

    /// Live probes distinguish a visible always-on face from an interactive
    /// page using the stock screen service.
    pub fn screen_state(&self) -> ScreenState {
        if !self.panel_visible {
            ScreenState::Off
        } else if self
            .firmware_aod
            .unwrap_or_else(|| self.xring.as_ref().is_some_and(|d| d.panel_idle))
        {
            ScreenState::AlwaysOn
        } else {
            ScreenState::Awake
        }
    }
}

mod boot;
mod display;
pub(crate) use boot::SystemSignals;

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
    pub session: String,
    pub running: bool,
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

pub(super) fn tail(path: &Path, n: usize) -> Result<String> {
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

// Never create a file or request write access while inspecting an instance.
fn lock_held(path: &Path) -> Result<bool> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e).with_context(|| format!("无法读取实例锁 {}", path.display())),
    };
    match file.try_lock_shared() {
        Ok(()) => Ok(false),
        Err(std::fs::TryLockError::WouldBlock) => Ok(true),
        Err(std::fs::TryLockError::Error(e)) => {
            Err(e).with_context(|| format!("无法检查实例锁 {}", path.display()))
        }
    }
}

impl Device {
    pub(super) fn check_identity(&self) -> Result<Device> {
        let current = self.host.device(&self.name)?;
        // A firmware switch preserves the instance UUID. This handle still
        // carries the previous partition layout and Guest Tools profile.
        ensure!(
            self.config.instance_id == current.config.instance_id
                && self.model.board == current.model.board
                && self.firmware.version == current.firmware.version,
            crate::InstanceError::Replaced
        );
        Ok(current)
    }

    fn current(&self) -> Result<Option<(Run, bool)>> {
        self.check_identity()?;
        self.read_run()
    }

    // The worker owns a marker unique to this boot. A read-only observer can
    // check it even when the OS hides processes belonging to another sandbox.
    fn read_run(&self) -> Result<Option<(Run, bool)>> {
        let run = self.run_record()?;
        if let Some(run) = run {
            let marker = self.logs_dir(&run.session).join("ready");
            // QEMU can outlive a crashed worker. Keep the PID + start-time
            // check for that case and for lifecycle operations.
            if lock_held(&marker)? || run.alive()? {
                return Ok(Some((run, true)));
            }
            self.check_idle()?;
            Ok(Some((run, false)))
        } else {
            self.check_idle()?;
            Ok(None)
        }
    }

    fn check_idle(&self) -> Result<()> {
        ensure!(
            !lock_held(&self.path.join("starting.lock"))?,
            ErrorCode::Busy.with_message("实例正被占用，尚无可确认的运行记录")
        );
        Ok(())
    }

    fn run_record(&self) -> Result<Option<Run>> {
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
        Ok(self.current()?.and_then(|(run, live)| live.then_some(run)))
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
            instance: self.name.clone(),
            display_name: self.display_name().to_owned(),
            model: self.identity().board.clone(),
            model_name: self.model.name,
            version: self.identity().version.clone(),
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
        self.fault_report(true, None).await
    }

    pub(crate) async fn fault_report(
        &self,
        registers: bool,
        mut issues: Option<&mut std::collections::BTreeMap<String, OperationError>>,
    ) -> Result<crate::faults::FaultReport> {
        let (run, live) = self.current()?.context("实例尚未启动过")?;
        let reset = self.logs_dir(&run.session).join("last-reset.json");
        let reset = reset
            .try_exists()
            .map_err(anyhow::Error::from)
            .and_then(|present| present.then(|| read_json(&reset)).transpose());
        let uart = self
            .uart_tail(&run, usize::MAX)
            .map(|lines| crate::faults::uart_faults(&lines));
        let (last_reset, uart) = match issues.as_mut() {
            Some(issues) => (
                crate::overview::observe(issues, "reset", reset).flatten(),
                crate::overview::observe(issues, "uart", uart).unwrap_or_default(),
            ),
            None => (reset?, uart?),
        };
        let mut report = crate::faults::FaultReport {
            instance: self.name.clone(),
            session: run.session.clone(),
            last_reset,
            live: None,
            live_error: None,
            uart,
        };
        if registers && live {
            match timeout(protocol::REQUEST_TIMEOUT, protocol::cpu(&run)).await {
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
    /// Current or last run's log directory, independent of guest readiness.
    pub fn host_log_dir(&self) -> Result<Option<(String, PathBuf)>> {
        Ok(self
            .current()?
            .map(|(run, _)| (run.session.clone(), self.logs_dir(&run.session))))
    }

    pub fn logs(&self, lines: usize) -> Result<Logs> {
        crate::console::validate_lines(lines)?;
        let (run, live) = self.current()?.context("实例尚未启动过")?;
        let path = self.logs_dir(&run.session);
        Ok(Logs {
            instance: self.name.clone(),
            qemu: tail(&path.join("qemu.log"), lines)?,
            companion: tail(&path.join("companion.log"), lines)?,
            uart: self.uart_tail(&run, lines)?,
            running: live,
            session: run.session,
            path,
        })
    }
    async fn health(run: &Run, timeout_secs: u8) -> Result<protocol::Health> {
        timeout(
            Duration::from_secs(u64::from(timeout_secs) + 1),
            protocol::health(run, timeout_secs),
        )
        .await
        .context("连接本机模拟器管理进程超时，请检查进程响应和本机回环连接权限")?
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
        let current = self.check_identity()?;
        let mut s = Status {
            device: current.info(None),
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
        let Some((run, live)) = current.read_run()? else {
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
        if live {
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
            let exit: Exit = if path.try_exists()? {
                read_json(&path)?
            } else {
                Exit {
                    code: None,
                    reason: Some("unobserved".to_owned()),
                    at: None,
                    requested: None,
                }
            };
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
    /// Identity of the firmware boot, shared by execution, app control and input.
    pub(crate) async fn boot_generation(&self) -> Result<u64> {
        timeout(
            protocol::REQUEST_TIMEOUT,
            protocol::boot_generation(&self.active()?),
        )
        .await
        .context("读取设备复位代次超时")?
    }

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
        let path = self.path.join(name);
        let file = crate::writing(
            &path,
            "打开实例锁文件",
            File::options()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(&path),
        )?;
        file.try_lock()
            .with_context(|| format!("{} 正在启动或停止", self.name))?;
        Ok(file)
    }
    pub(super) fn lifecycle_lock(&self) -> Result<File> {
        let lock = self.try_lock("lifecycle.lock")?;
        self.check_identity()?;
        Ok(lock)
    }
    /// Only a stopped, named instance may be removed. Keep both locks while removing its data.
    pub fn delete(&self) -> Result<()> {
        let _lifecycle = self.lifecycle_lock()?;
        let _startup = self.startup_lock()?;
        let result = fs::remove_dir_all(&self.path);
        // Windows may defer unlinking the two lock files until their last
        // handles close. Once device.json is gone, no new worker can pass
        // the identity check. Never recurse again after dropping the locks.
        #[cfg(windows)]
        let result = match result {
            Err(e)
                if e.kind() == ErrorKind::DirectoryNotEmpty
                    && !self.path.join("device.json").try_exists()? =>
            {
                drop((_startup, _lifecycle));
                fs::remove_dir(&self.path)
            }
            result => result,
        };
        result.with_context(|| format!("无法删除实例 {}", self.name))
    }
    /// The client may disappear at any time after spawning the supervisor.
    /// A second supervisor must not open these images until the first has
    /// exited or released the device after a failed start.
    pub(super) fn startup_lock(&self) -> Result<File> {
        let lock = self.try_lock("starting.lock");
        self.check_identity()?;
        if let Some(run) = self.run_record()?
            && run.alive()?
        {
            return Err(crate::InstanceError::Running(run.pid)).context(self.name.clone());
        }
        lock
    }
    pub(super) fn check_start_files(&self) -> Result<()> {
        ensure!(
            self.host.qemu.is_file(),
            "缺少文件 {}",
            self.host.qemu.display()
        );
        for name in self
            .model
            .firmware_files
            .iter()
            .copied()
            .chain(self.model.images())
            .chain(["companion/companion.json"])
        {
            let path = self.path.join(name);
            ensure!(path.is_file(), "缺少文件 {}", path.display());
        }
        self.check_guest_start()
    }
    async fn launch(&self, options: StartOptions, restart: Option<bool>) -> Result<Started> {
        options.validate()?;
        self.check_identity()?;
        let mut cmd = Command::new(&self.host.executable);
        cmd.arg(&self.name)
            .arg(self.config.instance_id.to_string())
            .arg("--instances")
            .arg(&self.host.instances)
            .arg("--qemu")
            .arg(std::path::absolute(&self.host.qemu)?)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if options.debug {
            cmd.arg("--debug");
        }
        if let Some(force) = restart {
            cmd.arg("--restart");
            if force {
                cmd.arg("--force");
            }
        }
        #[cfg(windows)]
        cmd.creation_flags(0x08000000 | 0x200);
        #[cfg(unix)]
        cmd.process_group(0);
        let run = {
            let mut worker = cmd.spawn().with_context(|| {
                format!("无法启动模拟器管理进程 {}", self.host.executable.display())
            })?;
            let output = worker.stdout.take().context("无法读取模拟器启动结果")?;
            protocol::next_response(&mut BufReader::new(output).lines()).await?
        };
        self.started(run, options).await
    }
    async fn started(&self, run: Run, options: StartOptions) -> Result<Started> {
        let preferences = if options.wait {
            let setup = run.endpoints.guest_tools
                && self.guest_settings()?.is_some_and(|s| s.setup.is_some());
            let limit = options
                .wait_timeout
                .unwrap_or_else(|| self.boot_wait_limit(setup));
            timeout(limit, async {
                protocol::wait_boot(&run).await?;
                if run.endpoints.guest_tools {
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
                    "等待启动超时（{} 秒），实例继续运行，启动阶段见 {}",
                    limit.as_secs(),
                    self.logs_dir(&run.session).join("companion.log").display()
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
        self.launch(options, None).await
    }
    pub(super) async fn stop_run(&self, run: Run, force: bool) -> Result<Stopped> {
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
        // The supervisor releases the image lock before releasing this
        // session's marker. Restart can then safely acquire the images.
        let marker = dir.join("ready");
        while run.alive()? || lock_held(&marker)? {
            ensure!(
                Instant::now() < deadline,
                "等待模拟器退出超时，PID {}",
                run.pid
            );
            sleep(Duration::from_millis(40)).await;
        }
        Ok(Stopped {
            instance: self.name.clone(),
            pid: run.pid,
            stopped: true,
            reason: reason.to_owned(),
        })
    }
    pub async fn stop(&self, force: bool) -> Result<Stopped> {
        // A running worker has already created this file. Serialize with
        // restart and offline operations without ever opening it for write.
        let path = self.path.join("lifecycle.lock");
        let lock = match File::open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                self.check_identity()?;
                return Err(crate::InstanceError::NotRunning).context(self.name.clone());
            }
            Err(e) => return Err(e).with_context(|| format!("无法读取实例锁 {}", path.display())),
        };
        lock.try_lock()
            .with_context(|| format!("{} 正在启动或停止", self.name))?;
        self.stop_run(self.active()?, force).await
    }
    pub async fn restart(&self, force: bool, options: StartOptions) -> Result<Started> {
        self.launch(options, Some(force)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_device(host: &crate::Host, name: &str) -> Result<Device> {
        let dir = host.path(name)?;
        fs::create_dir(&dir)?;
        let config = crate::Model::select("o66", None)?.config("test".into(), String::new());
        crate::write_json(
            &dir.join("device.json"),
            &crate::StoredInstance::new(config),
        )?;
        host.device(name)
    }

    fn publish_run(d: &Device, session: &str) -> Result<()> {
        let pid = std::process::id();
        let run = Run {
            instance_id: d.config.instance_id,
            version: Some(env!("CARGO_PKG_VERSION").to_owned()),
            session: session.into(),
            pid,
            created: process_time(pid)?.context("缺少测试进程")? as f64,
            endpoints: Endpoints {
                guest_tools: false,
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
    fn delete_keeps_both_guards_and_rejects_reused_names() -> Result<()> {
        let root = tempfile::tempdir()?;
        let host = crate::Host::new("worker", "qemu", root.path());
        let d = test_device(&host, "band")?;
        let payload = d.path.join("runs").join("trace");
        fs::create_dir(d.path.join("runs"))?;
        fs::write(&payload, b"first")?;
        for acquire in [Device::lifecycle_lock, Device::startup_lock] {
            let guard = acquire(&d)?;
            assert!(d.delete().is_err());
            assert_eq!(fs::read(&payload)?, b"first");
            drop(guard);
        }
        d.delete()?;
        assert!(!d.path.try_exists()?);

        let replacement = test_device(&host, "band")?;
        assert_ne!(d.config.instance_id, replacement.config.instance_id);
        assert!(d.delete().is_err());
        replacement.check_identity()?;
        replacement.delete()
    }

    #[test]
    fn stale_handles_cannot_use_another_selection_with_the_same_uuid() -> Result<()> {
        let root = tempfile::tempdir()?;
        let host = crate::Host::new("worker", "qemu", root.path());
        let old = test_device(&host, "band")?;
        let record = old.path.join("device.json");
        let mut current = old.config.clone();
        current.identity.display_name = Some("renamed".into());
        current.identity.firmware = "local-copy".into();
        crate::write_json(&record, &current)?;
        assert_eq!(old.check_identity()?.display_name(), "renamed");

        for (board, version) in [("o66", "3.1.28"), ("o66nfc", old.firmware.version)] {
            current.identity = crate::Model::select(board, Some(version))?
                .config("other".into(), old.identity().mac.clone());
            crate::write_json(&record, &current)?;
            for err in [
                old.check_identity().unwrap_err(),
                old.lifecycle_lock().unwrap_err(),
                old.config().unwrap_err(),
            ] {
                assert_eq!(
                    crate::OperationError::classify(&err).code,
                    crate::ErrorCode::InstanceReplaced
                );
            }
            host.device("band")?.check_identity()?;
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
