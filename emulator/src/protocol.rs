//! Local client ↔ supervisor protocol. One request per connection except
//! for a touch, which owns its connection until release or cancellation.
use crate::{Probe, lifecycle::Run};
use anyhow::{Context, Result, ensure};
use companion::{Operation, State};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{net::Ipv4Addr, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkerCode {
    Busy,
    Timeout,
    WidgetPending,
    SessionChanged,
    BootFailed,
    Transport,
    DeviceOperationFailed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerError {
    pub code: WorkerCode,
    pub message: String,
}

impl std::fmt::Display for WorkerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.message.fmt(f)
    }
}
impl std::error::Error for WorkerError {}

impl WorkerError {
    pub(crate) fn new(error: anyhow::Error, default: WorkerCode) -> Self {
        let code = if let Some(e) = error.downcast_ref::<Self>() {
            e.code
        } else if error.is::<tokio::sync::TryLockError>() {
            WorkerCode::Busy
        } else if error.is::<tokio::time::error::Elapsed>()
            || error
                .downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::TimedOut)
        {
            WorkerCode::Timeout
        } else {
            default
        };
        Self {
            code,
            message: format!("{error:#}"),
        }
    }

    pub(crate) fn changed() -> Self {
        Self {
            code: WorkerCode::SessionChanged,
            message: "设备已复位或重启，原操作已中断".into(),
        }
    }

    pub(crate) fn transport(error: impl Into<anyhow::Error>) -> Self {
        Self::new(error.into(), WorkerCode::Transport)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum BootState {
    Starting,
    Ready,
    Failed { error: WorkerError },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Startup {
    pub generation: u64,
    pub boot: BootState,
    pub clock: Option<Result<String, WorkerError>>,
}

impl Startup {
    pub fn new(generation: u64) -> Self {
        Self {
            generation,
            boot: BootState::Starting,
            clock: None,
        }
    }
}

pub(crate) const LOCAL: Ipv4Addr = Ipv4Addr::LOCALHOST;
pub(crate) const IO_TIMEOUT: Duration = Duration::from_secs(2);
// One extra second for the local request and reply. A failed press must
// also be allowed to finish its independent release before the caller leaves.
pub(crate) const REQUEST_TIMEOUT: Duration = IO_TIMEOUT.saturating_add(Duration::from_secs(1));
pub(crate) const PRESS_TIMEOUT: Duration = REQUEST_TIMEOUT.saturating_add(IO_TIMEOUT);
pub(crate) type Channel = BufReader<TcpStream>;

#[derive(Serialize, Deserialize)]
pub(crate) enum Request {
    Status { timeout_secs: u8 },
    Cpu,
    WaitBoot,
    Inspect,
    Radio(Operation),
    Button(crate::Button, u32),
    Crown(i16),
    Physical(crate::sensors::Physical),
    Down([u16; 2]),
}
#[derive(Serialize, Deserialize)]
pub(crate) enum Motion {
    Move([u16; 2]),
    Up,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Health {
    pub bluetooth: State,
    pub startup: Startup,
    pub probe: Result<Probe, WorkerError>,
}

pub(crate) async fn send(io: &mut Channel, value: impl Serialize) -> Result<()> {
    let mut line = serde_json::to_vec(&value).map_err(WorkerError::transport)?;
    line.push(b'\n');
    io.get_mut()
        .write_all(&line)
        .await
        .map_err(WorkerError::transport)?;
    Ok(())
}

pub(crate) async fn receive<T: DeserializeOwned>(io: &mut Channel) -> Result<T> {
    let mut line = String::new();
    ensure!(io.read_line(&mut line).await? != 0, "管理连接已关闭");
    Ok(serde_json::from_str(&line)?)
}

pub(crate) async fn response<T: DeserializeOwned>(io: &mut Channel) -> Result<T> {
    receive::<Result<T, WorkerError>>(io)
        .await
        .map_err(WorkerError::transport)?
        .map_err(anyhow::Error::new)
}

pub(crate) async fn open(run: &Run, req: Request) -> Result<Channel> {
    let stream = TcpStream::connect((LOCAL, run.endpoints.service))
        .await
        .map_err(WorkerError::transport)
        .context("管理进程无响应")?;
    stream.set_nodelay(true).map_err(WorkerError::transport)?;
    let mut io = BufReader::new(stream);
    send(&mut io, (&run.session, req)).await?;
    Ok(io)
}
pub(crate) async fn request<T: DeserializeOwned>(run: &Run, req: Request) -> Result<T> {
    response(&mut open(run, req).await?).await
}
