//! One outstanding frame per device. Dropping the client abandons the
//! exchange without involving the worker's stop, radio or inspection paths.
#[path = "../guest/abi.rs"]
mod abi;
mod apps;
pub use apps::{AppActionError, AppStep, QuickApp, QuickApps, StopOutcome};
mod data;
pub use data::{GuestAppData, GuestDataTransfer};
mod files;
pub use files::{Files, GuestEntry, GuestStat};
mod diagnostics;
pub use diagnostics::{
    GuestDiagnostics, GuestHeap, GuestPreferences, GuestStorage, GuestTask, GuestTasks, GuestUsage,
};
mod logs;
use logs::GuestLog;
pub use logs::GuestLogCursor;
mod image;
mod install;
mod profile;
pub use profile::firmware_bindings;
mod program;
pub(crate) use program::Program;
mod romfs;
pub(crate) mod setup;
mod terminal;
pub use terminal::{GuestTerminal, TerminalFrame};
#[path = "../guest/wire.rs"]
mod wire;
use crate::{Device, Session};
use anyhow::{Context, Result, ensure};
pub(crate) use install::GuestSettings;
pub(crate) use install::ROM;
use serde::Serialize;
use std::{fs::File, net::Ipv4Addr, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::{Instant, timeout},
};
use wire::*;

const WAIT: Duration = Duration::from_secs(3);
const SLOT_WAIT: Duration = Duration::from_millis(750);
#[derive(Debug)]
pub(crate) enum LinkError {
    Disabled,
    Connect,
    Disconnected,
    Protocol,
}

impl std::fmt::Display for LinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Disabled => "本次运行未启用调试服务",
            Self::Connect => "无法连接 Guest Tools",
            Self::Disconnected => "Guest Tools 通信中断，操作结果未知",
            Self::Protocol => "Guest Tools 响应头无效，操作结果未知",
        })
    }
}
impl std::error::Error for LinkError {}

#[test]
fn link_failures_keep_their_machine_codes() {
    for (kind, code) in [
        (LinkError::Disabled, crate::ErrorCode::GuestDisabled),
        (LinkError::Connect, crate::ErrorCode::TransportFailed),
        (LinkError::Disconnected, crate::ErrorCode::TransportFailed),
        (LinkError::Protocol, crate::ErrorCode::GuestProtocol),
    ] {
        let error = anyhow::Error::new(kind).context("guest");
        assert_eq!(crate::OperationError::classify(&error).code, code);
    }
}

struct Connection {
    stream: TcpStream,
    _slot: File,
    next: File,
}

struct Client {
    link: Option<Connection>,
    session: Session,
    boot: String,
    /// Virtual clock at the greeting, for timing actions on slow TCG guests.
    virtual_ms: u32,
    since: Instant,
    id: u32,
    reply_arg: u32,
}

async fn acquire(file: &File, deadline: Instant) -> Result<()> {
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(()),
            Err(std::fs::TryLockError::WouldBlock) => {
                if Instant::now() >= deadline {
                    return Err(GuestError(-16)).context("此实例的 Guest Tools 正忙");
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
        }
    }
}

fn word(buf: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(buf[index * 4..][..4].try_into().unwrap())
}

impl Client {
    // Only between complete chunks. A waiting peer holds 'next' until it
    // has the slot, so it cannot be overtaken by the transfer resuming.
    // No disconnect on an uncontended transfer, and no frame is replayed.
    async fn share_slot(&mut self) -> Result<()> {
        if self.since.elapsed() < Duration::from_millis(200) {
            return Ok(());
        }
        self.since = Instant::now();
        let next = &self.link.as_ref().context(LinkError::Disconnected)?.next;
        match next.try_lock() {
            Ok(()) => return Ok(next.unlock()?),
            Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
            Err(std::fs::TryLockError::WouldBlock) => (),
        }
        drop(self.link.take());
        let peer = self.session.resume_stream().await?;
        ensure!(peer.boot == self.boot, crate::OperationError::changed());
        *self = peer;
        Ok(())
    }

    async fn exchange(&mut self, op: Op, arg: u32, data: &[u8]) -> Result<Vec<u8>> {
        self.exchange_for(op, arg, data, WAIT).await
    }

    async fn exchange_for(
        &mut self,
        op: Op,
        arg: u32,
        data: &[u8],
        limit: Duration,
    ) -> Result<Vec<u8>> {
        ensure!(data.len() <= CAPACITY - HEADER, "Guest Tools 请求过大");
        self.id = self.id.wrapping_add(1);
        let mut request = Vec::with_capacity(HEADER + data.len());
        for w in [
            (HEADER + data.len()) as u32,
            MAGIC,
            self.id,
            op as u32,
            0,
            arg,
        ] {
            request.extend(w.to_le_bytes());
        }
        request.extend(data);
        let stream = &mut self.link.as_mut().context(LinkError::Disconnected)?.stream;
        let mut header = [0; HEADER];
        let body = timeout(limit, async {
            stream
                .write_all(&request)
                .await
                .context(LinkError::Disconnected)?;
            stream
                .read_exact(&mut header)
                .await
                .context(LinkError::Disconnected)?;
            let len = word(&header, 0) as usize;
            ensure!(
                (HEADER..=CAPACITY).contains(&len)
                    && word(&header, 1) == MAGIC
                    && word(&header, 2) == self.id
                    && word(&header, 3) == op as u32,
                LinkError::Protocol
            );
            let mut body = vec![0; len - HEADER];
            stream
                .read_exact(&mut body)
                .await
                .context(LinkError::Disconnected)?;
            Ok::<_, anyhow::Error>(body)
        })
        .await
        .with_context(|| {
            format!("Guest Tools {op:?} 无响应，请检查设备启动状态，操作结果未知")
        })??;
        self.reply_arg = word(&header, 5);
        let status = word(&header, 4) as i32;
        if status != 0 {
            return Err(GuestError(status).into());
        }
        Ok(body)
    }
}

impl Session {
    fn run_lock_file(&self, name: &str) -> Result<File> {
        Ok(File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.device.logs_dir(self.id()).join(name))?)
    }

    // Check the live target and version before any file operation.
    async fn greeting(&self, challenge: u32, queue: Duration) -> Result<(Client, Vec<u8>)> {
        let run = self.active()?;
        let port = run.endpoints.guest.context(LinkError::Disabled)?;
        let next = self.run_lock_file("guest-next.lock")?;
        let slot = self.run_lock_file("guest.lock")?;
        // One mailbox per run, including across separate CLI processes.
        // Wait for local ownership only. Never retry an exchange.
        let limit = Instant::now() + queue;
        acquire(&next, limit).await?;
        acquire(&slot, limit).await?;
        next.unlock()?;
        let stream = timeout(WAIT, TcpStream::connect((Ipv4Addr::LOCALHOST, port)))
            .await
            .context("连接 Guest Tools 超时")?
            .context(LinkError::Connect)?;
        stream.set_nodelay(true)?;
        self.active()?;
        let mut client = Client {
            link: Some(Connection {
                stream,
                _slot: slot,
                next,
            }),
            session: self.clone(),
            boot: run.session,
            virtual_ms: 0,
            since: Instant::now(),
            id: getrandom::u32()?,
            reply_arg: 0,
        };
        let b = client.exchange(Op::Info, challenge, &[]).await?;
        ensure!(
            b.len() == INFO_WORDS * 4
                && word(&b, 0) == challenge
                && word(&b, 1) == VERSION
                && word(&b, 10) == ABI_TAG
                && word(&b, 2) == self.device.guest_profile()?.id(),
            "Guest Tools 版本、固件或回显不符"
        );
        // QMP system_reset preserves the QEMU session and virtual clock,
        // but not the NuttX tasks or their open files.
        client.boot.push_str(&format!("/{}", word(&b, 11)));
        client.virtual_ms = word(&b, 4);
        Ok((client, b))
    }

    async fn guest(&self) -> Result<Client> {
        Ok(self.greeting(getrandom::u32()?, SLOT_WAIT).await?.0)
    }

    // Extend only the local queue timeout for an ongoing transfer, live
    // log or terminal. The NSH lease is 30 virtual seconds.
    async fn resume_stream(&self) -> Result<Client> {
        Ok(self
            .greeting(getrandom::u32()?, Duration::from_secs(15))
            .await?
            .0)
    }

    pub async fn guest_info(&self, challenge: u32) -> Result<GuestInfo> {
        let (_, b) = self.greeting(challenge, SLOT_WAIT).await?;
        self.info_from_reply(&b)
    }

    fn info_from_reply(&self, b: &[u8]) -> Result<GuestInfo> {
        let ns = word(b, 6);
        let rtc = i64::from_le_bytes(b[28..36].try_into()?);
        let rtc_ns = word(b, 9);
        ensure!(ns < 1_000_000_000 && rtc_ns < 1_000_000_000, "设备时间无效");
        Ok(GuestInfo {
            target: format!(
                "{}@{}",
                self.device.config.board, self.device.config.version
            ),
            version: word(b, 1),
            echo: word(b, 0),
            requests: word(b, 3),
            virtual_ms: word(b, 4),
            service_start_ms: word(b, 11),
            uptime_ms: u64::from(word(b, 5)) * 1000 + u64::from(ns / 1_000_000),
            realtime_ms: rtc
                .checked_mul(1000)
                .and_then(|v| v.checked_add(i64::from(rtc_ns / 1_000_000)))
                .context("设备时钟溢出")?,
        })
    }
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct GuestInfo {
    pub target: String,
    pub version: u32,
    pub echo: u32,
    pub requests: u32,
    pub virtual_ms: u32,
    /// QEMU virtual clock at the start of this NuttX task.
    pub service_start_ms: u32,
    pub uptime_ms: u64,
    pub realtime_ms: i64,
}

#[derive(Debug)]
pub struct GuestError(pub i32);
impl std::error::Error for GuestError {}
impl std::fmt::Display for GuestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let code = self.0;
        let reason = match code {
            -2 => "ENOENT 路径不存在",
            -3 => "ESRCH 终端已过期或关闭",
            -5 => "EIO 设备读写失败",
            -11 => "EAGAIN 资源暂不可用",
            -12 => "ENOMEM 内存不足",
            -13 => "EACCES 访问受限",
            -16 => "EBUSY 通道或文件忙",
            -17 => "EEXIST 路径已存在",
            -20 => "ENOTDIR 不是目录",
            -21 => "EISDIR 是目录",
            -22 => "EINVAL 参数无效",
            -27 => "EFBIG 文件过大",
            -30 => "EROFS 只读文件系统",
            -36 => "ENAMETOOLONG 路径过长",
            -18 => "EXDEV 不能跨挂载点重命名",
            -1 => "EPERM 权限不足",
            -28 => "ENOSPC 空间不足",
            -38 => "ENOSYS 设备未提供所需服务",
            -39 => "ENOTEMPTY 目录非空",
            _ => "设备文件服务错误",
        };
        write!(f, "Guest Tools {reason} ({code})")
    }
}
