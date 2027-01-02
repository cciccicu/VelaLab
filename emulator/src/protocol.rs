//! Local client ↔ supervisor protocol. One request per connection except
//! for streams and operations whose ownership lasts until disconnect.
use crate::{OperationError, Probe, lifecycle::Run};
use anyhow::{Context, Result, ensure};
use companion::{Operation, State};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{net::Ipv4Addr, time::Duration};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    net::TcpStream,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum BootState {
    Starting,
    Ready,
    Failed { error: OperationError },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Startup {
    pub generation: u64,
    pub boot: BootState,
    pub clock: Option<Result<(), OperationError>>,
    pub time_sent: Option<String>,
}

impl Startup {
    pub fn new(generation: u64) -> Self {
        Self {
            generation,
            boot: BootState::Starting,
            clock: None,
            time_sent: None,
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
    Status {
        timeout_secs: u8,
    },
    Cpu,
    Execution {
        generation: u64,
        target: crate::worker::execution::Target,
    },
    WaitBoot,
    Guest(Option<u64>),
    LockApp(String),
    LockKmsg,
    ClaimShell(String),
    Inspect,
    Interconnect {
        package: Option<String>,
        after: u64,
        follow: bool,
    },
    Radio(Operation, Option<u64>),
    Transfer(Operation, Option<u64>),
    BootGeneration,
    Button(crate::Button, u32, Option<u64>),
    Crown(i16, Option<u64>),
    Physical(crate::sensors::Physical),
    Peripheral(crate::hardware::io::Operation),
    Down([u16; 2], Option<u64>),
}

impl Request {
    /// Unbound window operations follow the live boot. A sequence can only
    /// join the exact generation selected by its caller.
    pub(super) fn generation(&self, current: u64) -> Result<u64> {
        let expected = match self {
            Self::Execution { generation, .. } => Some(*generation),
            Self::Guest(generation)
            | Self::Radio(_, generation)
            | Self::Transfer(_, generation)
            | Self::Button(_, _, generation)
            | Self::Crown(_, generation)
            | Self::Down(_, generation) => *generation,
            _ => None,
        };
        ensure!(
            expected.is_none_or(|value| value == current),
            OperationError::changed()
        );
        Ok(current)
    }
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
    pub probe: Result<Probe, OperationError>,
}

pub(crate) async fn send(io: &mut Channel, value: impl Serialize) -> Result<()> {
    let mut line = serde_json::to_vec(&value).map_err(OperationError::transport)?;
    line.push(b'\n');
    io.get_mut()
        .write_all(&line)
        .await
        .map_err(OperationError::transport)?;
    Ok(())
}

pub(crate) async fn receive<T: DeserializeOwned>(io: &mut Channel) -> Result<T> {
    let mut line = String::new();
    ensure!(io.read_line(&mut line).await? != 0, "管理连接已关闭");
    Ok(serde_json::from_str(&line)?)
}

pub(crate) async fn response<T: DeserializeOwned>(io: &mut Channel) -> Result<T> {
    next_response(&mut io.lines()).await
}

pub(crate) async fn next_response<T: DeserializeOwned>(
    lines: &mut Lines<impl AsyncBufRead + Unpin>,
) -> Result<T> {
    let line = lines
        .next_line()
        .await
        .map_err(OperationError::transport)?
        .context("管理连接已关闭")
        .map_err(OperationError::transport)?;
    serde_json::from_str::<Result<T, OperationError>>(&line)
        .map_err(OperationError::transport)?
        .map_err(anyhow::Error::new)
}

pub(crate) async fn connect(run: &Run) -> Result<Channel> {
    let stream = TcpStream::connect((LOCAL, run.endpoints.service))
        .await
        .map_err(OperationError::transport)
        .context("无法连接本机模拟器管理进程，请检查运行状态及本机回环连接权限")?;
    stream
        .set_nodelay(true)
        .map_err(OperationError::transport)?;
    Ok(BufReader::new(stream))
}

pub(crate) async fn open(run: &Run, req: Request) -> Result<Channel> {
    let mut io = connect(run).await?;
    send(&mut io, (&run.session, req)).await?;
    Ok(io)
}
pub(crate) fn version_mismatch_hint(run: &Run) -> Option<String> {
    let client = env!("CARGO_PKG_VERSION");
    match run.version.as_deref() {
        Some(worker) if worker == client => None,
        Some(worker) => Some(format!(
            "模拟器运行进程版本（{worker}）与当前客户端（{client}）不匹配，请重启该实例或统一升级到相同版本"
        )),
        None => Some(format!(
            "模拟器运行进程由旧版本核心启动，与当前客户端（{client}）不匹配，请重启该实例"
        )),
    }
}

pub(crate) async fn request<T: DeserializeOwned>(run: &Run, req: Request) -> Result<T> {
    let result = async { response(&mut open(run, req).await?).await }.await;
    match result {
        Ok(value) => Ok(value),
        Err(error) => {
            if let Some(hint) = version_mismatch_hint(run) {
                Err(error.context(hint))
            } else {
                Err(error)
            }
        }
    }
}

// Keep each single-response request and its wire type together. Touch and
// message subscriptions instead keep the channel open for further frames.
pub(crate) async fn health(run: &Run, timeout_secs: u8) -> Result<Health> {
    request(run, Request::Status { timeout_secs }).await
}
pub(crate) async fn cpu(run: &Run) -> Result<crate::faults::CpuSample> {
    request(run, Request::Cpu).await
}
pub(crate) async fn wait_boot(run: &Run) -> Result<()> {
    request(run, Request::WaitBoot).await
}
pub(crate) async fn inspect(run: &Run) -> Result<crate::inspection::Page> {
    request(run, Request::Inspect).await
}
#[derive(Serialize, Deserialize)]
pub(crate) enum TransferFrame {
    Percent(u8),
    Done(Box<companion::Outcome>),
}

pub(crate) async fn radio(
    run: &Run,
    op: Operation,
    generation: Option<u64>,
) -> Result<companion::Outcome> {
    if let Ok(report) = companion::TRANSFER.try_with(Clone::clone)
        && matches!(
            op,
            Operation::DeployApp { .. }
                | Operation::InstallWatchface { .. }
                | Operation::InstallModule { .. }
        )
    {
        let mut io = open(run, Request::Transfer(op, generation)).await?;
        loop {
            match response(&mut io).await? {
                TransferFrame::Percent(n) => report(n),
                TransferFrame::Done(result) => return Ok(*result),
            }
        }
    }
    request(run, Request::Radio(op, generation)).await
}
pub(crate) async fn boot_generation(run: &Run) -> Result<u64> {
    request(run, Request::BootGeneration).await
}
pub(crate) async fn physical(
    run: &Run,
    input: crate::sensors::Physical,
) -> Result<Option<crate::RawHardware>> {
    request(run, Request::Physical(input)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch(generation: Option<u64>) -> Request {
        Request::Radio(
            Operation::Launch {
                package: "org.velalab.test".into(),
                page: "pages/index".into(),
            },
            generation,
        )
    }

    #[test]
    fn sequence_generation_survives_transport_and_rejects_a_different_boot() -> Result<()> {
        for request in [
            launch(Some(0)),
            Request::Radio(Operation::Apps, Some(0)),
            Request::Button(crate::Button::Home, 100, Some(0)),
            Request::Down([1, 2], Some(0)),
            Request::Crown(1, Some(0)),
        ] {
            let wire = serde_json::to_vec(&request)?;
            let request: Request = serde_json::from_slice(&wire)?;
            assert_eq!(request.generation(0)?, 0);
            let error = request.generation(1).unwrap_err();
            assert_eq!(
                OperationError::classify(&error).code,
                crate::ErrorCode::SessionChanged
            );
        }
        Ok(())
    }

    #[test]
    fn unbound_radio_uses_the_current_boot() -> Result<()> {
        for request in [launch(None), Request::Radio(Operation::Apps, None)] {
            let wire = serde_json::to_vec(&request)?;
            let request: Request = serde_json::from_slice(&wire)?;
            assert_eq!(request.generation(0)?, 0);
            assert_eq!(request.generation(2)?, 2);
        }
        Ok(())
    }
}
