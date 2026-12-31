//! Explicit QEMU execution changes. No guest, companion or lifecycle action
//! is coupled to pausing or continuing the virtual CPUs.
use super::Service;
use crate::{
    ErrorCode, OperationError, Session,
    protocol::{self, IO_TIMEOUT, REQUEST_TIMEOUT, Request, Startup},
    qmp::{Monitor, Rejected},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::watch,
    time::{Instant, timeout_at},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    Paused,
    Running,
}

/// An ordinary error means no execution command was sent. Preserve positive
/// and negative acknowledgements even if a later status read is unavailable.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Receipt {
    Unchanged,
    Confirmed,
    Rejected(OperationError),
    Unknown(OperationError),
    /// The command was accepted, but readback diverged or failed.
    Accepted {
        readback: Result<String, OperationError>,
    },
}

impl Session {
    /// Pause the current boot. Returns false if it was already paused.
    pub async fn pause(&self) -> Result<bool> {
        self.change_execution(Target::Paused).await
    }

    /// Continue a paused boot without restarting it.
    pub async fn resume(&self) -> Result<bool> {
        self.change_execution(Target::Running).await
    }

    async fn change_execution(&self, target: Target) -> Result<bool> {
        let generation = self.boot_generation().await?;
        match self.set_execution(generation, target).await? {
            Receipt::Confirmed => Ok(true),
            Receipt::Unchanged => Ok(false),
            Receipt::Rejected(e) => Err(e.into()),
            Receipt::Unknown(e) => Err(anyhow::Error::from(e).context("执行状态变更结果未知")),
            Receipt::Accepted { readback: Err(e) } => {
                Err(anyhow::Error::from(e).context("已接受命令，未能确认执行状态"))
            }
            Receipt::Accepted {
                readback: Ok(state),
            } => anyhow::bail!("已接受命令，实际执行状态为 {state}"),
        }
    }

    // The caller chooses a generation from this session's status. Never
    // acquire a replacement session or infer a target by toggling a flag.
    pub async fn set_execution(&self, generation: u64, target: Target) -> Result<Receipt> {
        let run = self.active()?;
        let deadline = Instant::now() + REQUEST_TIMEOUT;
        let mut io = timeout_at(deadline, protocol::connect(&run))
            .await
            .context("连接设备管理进程超时")??;
        let request = Request::Execution { generation, target };
        // Keep transport failures distinct from an explicit worker refusal.
        let response = timeout_at(deadline, async {
            protocol::send(&mut io, (&run.session, request)).await?;
            protocol::receive::<Result<Receipt, OperationError>>(&mut io).await
        })
        .await
        .context("等待 QEMU 执行状态回执超时")
        .and_then(|r| r);
        match response {
            Ok(reply) => reply.map_err(Into::into),
            Err(e) => Ok(Receipt::Unknown(OperationError::transport(e))),
        }
    }
}

impl Service {
    // Never pause between press and release. This lock also serializes
    // execution changes, leaving the probe and quit channels independent.
    pub(super) async fn execution(&self, generation: u64, target: Target) -> Result<Receipt> {
        let mut endpoint = self
            .input
            .try_lock()
            .context("设备正在处理输入或切换执行状态")?;
        let deadline = Instant::now() + IO_TIMEOUT;
        let mut monitor = timeout_at(deadline, endpoint.take())
            .await
            .context("连接 QMP 执行控制通道超时")??;
        let result = target
            .apply(&mut monitor, &self.startup, generation, deadline)
            .await?;
        if matches!(result, Receipt::Unchanged | Receipt::Confirmed) {
            endpoint.release(monitor);
        }
        Ok(result)
    }
}

async fn status(
    q: &mut Monitor<impl AsyncRead + Unpin, impl AsyncWrite + Unpin>,
    deadline: Instant,
) -> Result<String> {
    let value = timeout_at(deadline, q.execute("query-status", json!({})))
        .await
        .context("读取 QMP 执行状态超时")??;
    let status = value["status"].as_str().context("缺少 QMP 执行状态")?;
    ensure!(
        value["running"].as_bool() == Some(status == "running"),
        "QMP 运行标志与状态 {status} 不符"
    );
    Ok(status.into())
}

impl Target {
    async fn apply(
        self,
        q: &mut Monitor<impl AsyncRead + Unpin, impl AsyncWrite + Unpin>,
        startup: &watch::Sender<Startup>,
        generation: u64,
        deadline: Instant,
    ) -> Result<Receipt> {
        let current = || -> Result<()> {
            ensure!(
                startup.borrow().generation == generation,
                OperationError::changed()
            );
            Ok(())
        };
        let (command, expected) = match self {
            Self::Paused => ("stop", "paused"),
            Self::Running => ("cont", "running"),
        };
        let before = status(q, deadline).await?;
        current()?;
        if before == expected {
            return Ok(Receipt::Unchanged);
        }
        // QMP stop/cont can also alter other states, including suspend and
        // migration. Leave debug stops, guest failures and those states alone.
        ensure!(
            matches!(before.as_str(), "running" | "paused"),
            ErrorCode::Unsupported.with_message(format!("QEMU 状态 {before} 不支持此操作"))
        );
        ensure!(
            Instant::now() < deadline,
            ErrorCode::Timeout.with_message("QMP 请求已超时，未切换运行状态")
        );
        let acknowledgement = timeout_at(deadline, q.execute(command, json!({})))
            .await
            .with_context(|| format!("等待 QMP {command} 回执超时"))
            .and_then(|r| r);
        match acknowledgement {
            Err(e) if e.is::<Rejected>() => {
                return Ok(Receipt::Rejected(OperationError::classify(&e)));
            }
            Err(e) => return Ok(Receipt::Unknown(OperationError::transport(e))),
            Ok(_) => {}
        }
        let readback = async {
            current()?;
            let observed = status(q, deadline).await?;
            current()?;
            Ok::<_, anyhow::Error>(observed)
        }
        .await
        .map_err(|e| OperationError::new(e, ErrorCode::ReadbackFailed));
        if readback.as_deref() == Ok(expected) {
            Ok(Receipt::Confirmed)
        } else {
            Ok(Receipt::Accepted { readback })
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod live;
