//! VelaLab headless emulator control API.
mod console;
pub use console::{FirmwareLog, LogEntry, LogSource};
mod development;
pub mod faults;
mod firmware;
pub mod guest;
mod host;
pub use host::local_host;
mod input;
mod inspection;
pub mod install;
mod lifecycle;
mod model;
mod nsh;
mod protocol;
mod provision;
pub use protocol::{BootState, WorkerCode, WorkerError};
mod qmp;
mod screen;
mod sensors;
mod worker;
mod xring;
pub use sensors::{GnssFix, MotionReadings, SensorInput, SensorInputs};
pub use xring::Diagnostics as XringDiagnostics;

pub use companion::{App, CanopusInfo, Deployment, Module, State as BluetoothState, Watchface};
pub use input::{Touch, Wake};
pub use inspection::{WidgetLayer, WidgetNode, WidgetProperty, WidgetTree};
pub use lifecycle::{
    DebugPorts, DeviceInfo, Exit, Logs, Probe, StartOptions, Started, Status, Stopped,
};
pub use model::{
    Button, Firmware, MODELS, Model, Platform, QuickAppNote, ScreenShape, Storage, WakeMethod,
};
pub use screen::{Frame, Screenshot};

use anyhow::{Context, Result, ensure};
use chrono::{
    DateTime, FixedOffset, Local, NaiveDateTime, NaiveTime, SecondsFormat, TimeZone, Utc,
};
use companion::{Operation, Outcome};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::SystemTime,
};
use tokio::{sync::watch, time::timeout};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    pub instance_id: uuid::Uuid,
    pub board: String,
    pub product: String,
    pub version: String,
    pub mac: String,
    pub firmware: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_files: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_pages: Option<u32>,
}

/// Parse a local wall time, local date and time, or an explicit RFC 3339 instant.
pub fn parse_time(value: &str) -> Result<DateTime<FixedOffset>> {
    if let Ok(time) = DateTime::parse_from_rfc3339(value) {
        return Ok(time);
    }
    let local = ["%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M"]
        .iter()
        .find_map(|fmt| NaiveDateTime::parse_from_str(value, fmt).ok())
        .or_else(|| {
            ["%H:%M:%S", "%H:%M"]
                .iter()
                .find_map(|fmt| NaiveTime::parse_from_str(value, fmt).ok())
                .map(|time| Local::now().date_naive().and_time(time))
        })
        .context(
            "时间格式无效，例如 09:30、\"2026-12-01 09:30:00\" 或 2026-12-01T09:30:00+08:00",
        )?;
    let time = Local
        .from_local_datetime(&local)
        .single()
        .context("该本地时间不存在或有歧义，请指定带时区的 RFC 3339 时间")?;
    Ok(time.fixed_offset())
}

fn format_time(t: SystemTime) -> String {
    DateTime::<Utc>::from(t).to_rfc3339_opts(SecondsFormat::Millis, true)
}
fn stamp() -> String {
    format_time(SystemTime::now())
}
fn timestamp(ms: i64) -> Result<String> {
    Ok(DateTime::from_timestamp_millis(ms)
        .context("时间戳无效")?
        .to_rfc3339_opts(SecondsFormat::Millis, true))
}
fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let bytes = fs::read(path).with_context(|| path.display().to_string())?;
    serde_json::from_slice(&bytes).with_context(|| path.display().to_string())
}
fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().context("无效路径")?)?;
    tmp.write_all(bytes)?;
    tmp.persist(path)
        .with_context(|| format!("写入 {}", path.display()))?;
    Ok(())
}
fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    replace(path, &serde_json::to_vec_pretty(value)?)
}

/// A single latest value is held, even when the UI renders slowly.
/// Closing all receivers stops the producer. A terminal error is explicit.
pub type Subscription<T> = watch::Receiver<Result<T, std::sync::Arc<anyhow::Error>>>;

/// Paths are explicit so that a desktop client can use the same host binary
/// and disk images as the CLI without invoking a command for each operation.
#[derive(Clone, Debug)]
pub struct Host {
    instances: PathBuf,
    executable: PathBuf,
    qemu: PathBuf,
}

/// Persistent instance. Use a [Session] for display and user input.
#[derive(Clone, Debug)]
pub struct Device {
    host: Host,
    path: PathBuf,
    name: String,
    config: Config,
    model: &'static Model,
}

/// A window's view of one running instance. Cloning preserves the binding.
/// Closing the last window does not stop the device.
#[derive(Clone, Debug)]
pub struct Session {
    device: Device,
    id: String,
    raw_screen: bool,
}

impl Session {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn device(&self) -> &Device {
        &self.device
    }

    pub fn model(&self) -> &'static Model {
        self.device.model()
    }

    /// Use the entire framebuffer for PNGs and touch input on this handle only.
    pub fn with_raw_screen(mut self, raw: bool) -> Self {
        self.raw_screen = raw;
        self
    }

    // Resolve once at the start of an operation. The worker also checks
    // the same session id on the wire before accepting a new request.
    fn active(&self) -> Result<lifecycle::Run> {
        self.device.active_in(self.id())
    }
}

/// A lifecycle failure that callers can handle without parsing diagnostics.
#[derive(Debug)]
pub enum InstanceError {
    InvalidName,
    NotFound,
    AlreadyExists,
    Replaced,
    NotRunning,
    Running(u32),
    QuickAppUnavailable(&'static str, QuickAppNote),
}

impl std::fmt::Display for InstanceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidName => f.write_str(
                "实例名需以字母或数字开头，只能含字母、数字、下划线和短横线，最长 48 字符",
            ),
            Self::NotFound => f.write_str("实例不存在"),
            Self::AlreadyExists => f.write_str("实例已存在"),
            Self::Replaced => f.write_str("同名实例已重建，请重新打开"),
            Self::NotRunning => f.write_str("实例未运行"),
            Self::Running(pid) => write!(f, "实例正在运行，PID {pid}"),
            Self::QuickAppUnavailable(board, note) => write!(f, "{board} {note}"),
        }
    }
}

impl std::error::Error for InstanceError {}

/// Shared by single operations and individual outcomes in a deployment batch.
pub fn operation_error(
    error: &anyhow::Error,
    default_code: &'static str,
) -> (&'static str, String) {
    if let Some(reason) = error.downcast_ref::<InstanceError>() {
        let code = match reason {
            InstanceError::InvalidName => "invalid_instance_name",
            InstanceError::NotFound => "instance_not_found",
            InstanceError::AlreadyExists => "instance_already_exists",
            InstanceError::Replaced => "instance_replaced",
            InstanceError::NotRunning => "instance_not_running",
            InstanceError::Running(_) => "instance_running",
            InstanceError::QuickAppUnavailable(..) => "quickapp_unavailable",
        };
        return (code, reason.to_string());
    }
    let code = if let Some(failure) = error.downcast_ref::<WorkerError>() {
        match failure.code {
            WorkerCode::Busy => "busy",
            WorkerCode::Timeout => "timeout",
            WorkerCode::WidgetPending => "widget_pending",
            WorkerCode::SessionChanged => "session_changed",
            WorkerCode::BootFailed => "boot_failed",
            WorkerCode::Transport => "transport_failed",
            WorkerCode::DeviceOperationFailed => default_code,
        }
    } else if let Some(guest::GuestError(errno)) = error.downcast_ref::<guest::GuestError>() {
        match errno {
            -2 => "path_not_found",
            -1 | -13 | -30 => "permission_denied",
            -16 => "busy",
            -17 => "path_already_exists",
            -28 => "no_space",
            -38 => "unsupported",
            _ => "guest_error",
        }
    } else if let Some(link) = error.downcast_ref::<guest::LinkError>() {
        match link {
            guest::LinkError::Disabled => "guest_disabled",
            guest::LinkError::Protocol => "guest_protocol",
            _ => "transport_failed",
        }
    } else if error.is::<tokio::sync::TryLockError>() || error.is::<std::fs::TryLockError>() {
        "busy"
    } else if error.is::<install::ReadbackFailure>() {
        "readback_failed"
    } else if error.is::<install::ModuleFailure>() {
        "module_failed"
    } else if error.is::<tokio::time::error::Elapsed>() {
        "timeout"
    } else if let Some(io) = error.downcast_ref::<std::io::Error>() {
        match io.kind() {
            std::io::ErrorKind::NotFound => "path_not_found",
            std::io::ErrorKind::PermissionDenied => "permission_denied",
            std::io::ErrorKind::AlreadyExists => "path_already_exists",
            std::io::ErrorKind::TimedOut => "timeout",
            _ => default_code,
        }
    } else {
        default_code
    };
    (code, format!("{error:#}"))
}

#[derive(Debug, Serialize)]
pub struct DeviceIssue {
    pub instance: String,
    pub message: String,
}

impl Host {
    pub fn new(
        executable: impl Into<PathBuf>,
        qemu: impl Into<PathBuf>,
        instances: impl Into<PathBuf>,
    ) -> Self {
        Self {
            executable: executable.into(),
            qemu: qemu.into(),
            instances: instances.into(),
        }
    }

    fn path(&self, name: &str) -> Result<PathBuf> {
        ensure!(
            (1..=48).contains(&name.len())
                && name.as_bytes()[0].is_ascii_alphanumeric()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
            InstanceError::InvalidName
        );
        Ok(self.instances.join(name))
    }

    pub fn device(&self, name: &str) -> Result<Device> {
        let path = self.path(name)?;
        let config: Config = read_json(&path.join("device.json")).map_err(|e| {
            if e.downcast_ref::<std::io::Error>()
                .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound)
            {
                anyhow::Error::new(InstanceError::NotFound).context(name.to_owned())
            } else {
                e
            }
        })?;
        let model = Model::from_config(&config)?;
        Ok(Device {
            host: self.clone(),
            name: name.to_owned(),
            path,
            config,
            model,
        })
    }

    /// A broken instance never hides the other devices in the directory.
    pub fn devices(&self) -> Result<Vec<Result<DeviceInfo, DeviceIssue>>> {
        let mut list = Vec::new();
        if !self.instances.try_exists()? {
            return Ok(list);
        }
        for entry in fs::read_dir(&self.instances)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let info = self.device(&name).and_then(|d| Ok(d.info(d.running()?)));
            list.push(info.map_err(|error| DeviceIssue {
                instance: name,
                message: format!("{error:#}"),
            }));
        }
        fn name(row: &Result<DeviceInfo, DeviceIssue>) -> &str {
            match row {
                Ok(info) => &info.instance,
                Err(issue) => &issue.instance,
            }
        }
        list.sort_by(|a, b| name(a).cmp(name(b)));
        Ok(list)
    }

    #[doc(hidden)]
    pub async fn run_worker(
        &self,
        name: &str,
        instance_id: uuid::Uuid,
        session: &str,
        debug: bool,
    ) -> Result<()> {
        ensure!(
            !session.is_empty() && session.bytes().all(|b| b.is_ascii_digit() || b == b'-'),
            "运行编号无效"
        );
        let d = self.device(name)?;
        ensure!(d.config.instance_id == instance_id, InstanceError::Replaced);
        worker::run(d, session, debug).await
    }
}

impl Device {
    /// Attach to this run. After a restart the caller must attach again.
    pub fn session(&self) -> Result<Session> {
        Ok(Session {
            device: self.clone(),
            id: self.active()?.session,
            raw_screen: false,
        })
    }

    pub fn model(&self) -> &'static Model {
        self.model
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn config(&self) -> &Config {
        &self.config
    }

    async fn radio(&self, run: &lifecycle::Run, op: Operation) -> Result<Outcome> {
        let limit = op.timeout() + self.boot_wait_limit(true);
        match (self.model.quick_app_note, &op) {
            (
                Some(note @ QuickAppNote::NoService(v)),
                Operation::Apps
                | Operation::Uninstall { .. }
                | Operation::DeployApp { .. }
                | Operation::Launch { .. },
            )
            | (Some(note @ QuickAppNote::LaunchCrash(v)), Operation::Launch { .. })
                if self.config.version == v =>
            {
                return Err(InstanceError::QuickAppUnavailable(self.model.board, note).into());
            }
            _ => {}
        }
        timeout(limit, protocol::request(run, protocol::Request::Radio(op)))
            .await
            .context("等待蓝牙管理进程超时")?
    }

    pub async fn apps(&self) -> Result<Vec<App>> {
        let Outcome::Apps { apps } = self.radio(&self.active()?, Operation::Apps).await? else {
            anyhow::bail!("应用列表响应无效")
        };
        Ok(apps)
    }
    pub async fn launch(&self, package: &str, page: &str) -> Result<()> {
        self.launch_in(&self.active()?, package, page).await
    }
    async fn launch_in(&self, run: &lifecycle::Run, package: &str, page: &str) -> Result<()> {
        self.radio(
            run,
            Operation::Launch {
                package: package.to_owned(),
                page: page.to_owned(),
            },
        )
        .await?;
        Ok(())
    }
    /// Set an instant while keeping the same host time zone as boot synchronization.
    pub async fn set_time(&self, time: DateTime<FixedOffset>) -> Result<String> {
        let Outcome::Time { time_sent } = self
            .radio(&self.active()?, Operation::SyncTime(Some(time), None))
            .await?
        else {
            anyhow::bail!("校时响应无效")
        };
        Ok(time_sent)
    }
}
