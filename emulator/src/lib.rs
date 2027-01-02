//! VelaLab headless emulator control API.
//! Open a [Device] through [Host]. Bind a [Session] once per running window.

pub mod canopus_manager;
mod config;
mod console;
mod creation;
mod development;
mod error;
pub mod faults;
mod firmware;
pub mod guest;
pub mod hardware;
mod host;
mod input;
mod inspection;
pub mod install;
mod interaction;
pub mod interconnect;
mod lifecycle;
mod model;
mod nsh;
pub mod offline;
mod overview;
mod peripheral;
pub mod phone;
mod protocol;
mod provision;
mod qmp;
mod radio;
mod screen;
mod sensors;
#[cfg(windows)]
mod sparse;
pub mod update;
mod worker;
mod xring;

pub use companion::{App, CanopusInfo, Deployment, Module, State as BluetoothState, Watchface};
pub use config::{ConfigUpdate, DebugService, DevelopmentSetup, DeviceConfig, SetupChange};
pub use console::{LogBatch, LogEntry, LogSource};
pub use creation::CreateProgress;
pub use error::{ErrorCode, InstanceError, OperationError};
pub use firmware::cache::{
    Entry as CacheEntry, Inventory as FirmwareCache, State as CacheState, Version as CachedVersion,
    managed::Cleanup as CacheRemoval,
};
pub use firmware::{Firmware, QuickAppNote};
pub use guest::controls::settings;
pub use guest::{AppActionError, AppStep, QuickApp, QuickApps, StopOutcome};
pub use hardware::{GnssFix, HardwareCapability, HardwareInput, HardwareReading};
pub use host::{DeviceIssue, local_host};
pub use input::{Touch, Wake};
pub use inspection::{WidgetLayer, WidgetNode, WidgetProperty, WidgetTree};
pub use install::CanopusStatus;
pub use interaction::{InputAction, InputDelivery, InputStep, InteractionError};
pub use lifecycle::{
    DebugPorts, DeviceInfo, Exit, Logs, Probe, ScreenState, StartOptions, Started, Status, Stopped,
};
pub use model::{Button, MODELS, Model, Platform, ScreenShape, Storage, Variant};
pub use overview::{HostResources, Overview, OverviewOptions};
pub use protocol::BootState;
pub use radio::HourCycle;
pub use screen::{Frame, Screenshot};
pub use sensors::{GnssReading, MotionReadings, RawHardware};
pub use worker::execution::{Receipt as ExecutionReceipt, Target as ExecutionTarget};
pub use xring::Diagnostics as XringDiagnostics;

use anyhow::{Context, Result};
use chrono::{
    DateTime, FixedOffset, Local, NaiveDateTime, NaiveTime, SecondsFormat, TimeZone, Utc,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::SystemTime,
};
use tokio::sync::watch;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InstanceIdentity {
    /// Optional user-facing label. Never used to locate the instance.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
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

/// Only the on-disk record carries the generation used to reject stale handles.
#[derive(Clone, Serialize, Deserialize)]
struct StoredInstance {
    instance_id: uuid::Uuid,
    #[serde(flatten)]
    identity: InstanceIdentity,
}

impl StoredInstance {
    fn new(identity: InstanceIdentity) -> Self {
        Self {
            instance_id: uuid::Uuid::new_v4(),
            identity,
        }
    }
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
        .with_context(|| {
            ErrorCode::InvalidArgument.with_message(
                "时间格式无效，例如 09:30、\"2026-12-01 09:30:00\" 或 2026-12-01T09:30:00+08:00",
            )
        })?;
    let time = Local
        .from_local_datetime(&local)
        .single()
        .with_context(|| {
            ErrorCode::InvalidArgument
                .with_message("该本地时间不存在或有歧义，请指定带时区的 RFC 3339 时间")
        })?;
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
/// Report the actual failed operation. Opening a read-only instance for
/// observation must never require a probe write.
fn writing<T>(path: &Path, action: &str, result: std::io::Result<T>) -> Result<T> {
    result.map_err(|error| {
        let reason = match error.kind() {
            std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => {
                "写入权限不足，无法"
            }
            _ => "无法",
        };
        anyhow::Error::new(error).context(format!("{reason}{action} {}", path.display()))
    })
}
fn staged(path: &Path, bytes: &[u8]) -> Result<tempfile::NamedTempFile> {
    let parent = path.parent().context("无效路径")?;
    let mut tmp = writing(
        path,
        "创建临时文件以写入",
        tempfile::NamedTempFile::new_in(parent),
    )?;
    writing(path, "写入", tmp.write_all(bytes))?;
    Ok(tmp)
}
fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    writing(
        path,
        "保存",
        staged(path, bytes)?.persist(path).map_err(|e| e.error),
    )?;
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
#[derive(Clone)]
pub struct Host {
    instances: PathBuf,
    executable: PathBuf,
    qemu: PathBuf,
    status_streams: lifecycle::StatusStreams,
}

impl std::fmt::Debug for Host {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Host")
            .field("instances", &self.instances)
            .field("executable", &self.executable)
            .field("qemu", &self.qemu)
            .finish_non_exhaustive()
    }
}

/// Persistent instance. Use a [Session] for operations on a running system.
#[derive(Clone)]
pub struct Device {
    host: Host,
    path: PathBuf,
    name: String,
    config: StoredInstance,
    model: &'static Model,
    firmware: &'static Firmware,
}

impl std::fmt::Debug for Device {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Device")
            .field("instance", &self.name)
            .field("identity", self.identity())
            .finish_non_exhaustive()
    }
}

/// A window's view of one running instance. Cloning preserves the binding.
/// Closing the last window does not stop the device.
#[derive(Clone, Debug)]
pub struct Session {
    device: Device,
    id: String,
    raw_screen: bool,
    sequence_generation: Option<u64>,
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

impl Device {
    /// Attach to this run. After a restart the caller must attach again.
    pub fn session(&self) -> Result<Session> {
        Ok(self.bind_session(self.active()?.session))
    }

    fn bind_session(&self, id: String) -> Session {
        Session {
            device: self.clone(),
            id,
            raw_screen: false,
            sequence_generation: None,
        }
    }

    pub fn model(&self) -> &'static Model {
        self.model
    }
    fn selection(&self) -> model::Selection {
        model::Selection {
            model: self.model,
            firmware: self.firmware,
        }
    }
    pub fn firmware(&self) -> &'static Firmware {
        self.firmware
    }
    pub fn instance(&self) -> &str {
        &self.name
    }
    fn display_name(&self) -> &str {
        self.identity()
            .display_name
            .as_deref()
            .unwrap_or(&self.name)
    }
    pub fn identity(&self) -> &InstanceIdentity {
        &self.config.identity
    }
}
