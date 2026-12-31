//! One outstanding frame per device. Dropping the client abandons the
//! exchange without involving the worker's stop, radio or inspection paths.
#[path = "../guest/abi.rs"]
mod abi;
mod apps;
pub use apps::{AppActionError, AppStep, QuickApp, QuickApps, StopOutcome};
mod data;
pub use data::{GuestAppData, GuestDataTransfer};
mod files;
#[cfg(feature = "api")]
#[doc(hidden)]
pub use files::list_page;
pub use files::{Files, GuestEntry, GuestStat};
mod diagnostics;
pub use diagnostics::{
    GuestDiagnostics, GuestHeap, GuestPreferences, GuestStorage, GuestTask, GuestTasks, GuestUsage,
};
mod logs;
use logs::GuestLog;
pub use logs::GuestLogCursor;
pub(crate) mod controls;
mod image;
mod install;
#[path = "../guest/preferences.rs"]
mod preferences;
mod profile;
pub use profile::firmware_bindings;
mod program;
pub(crate) use program::Program;
mod romfs;
pub(crate) mod setup;
mod startup;
mod terminal;
pub use terminal::{GuestTerminal, NshCommands, TerminalFrame};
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
    time::{Instant, timeout_at},
};
use wire::*;

const WAIT: Duration = Duration::from_secs(3);
// The first exchange with the system loop can queue behind stock app
// imports. Bound the whole greeting and dispatch together. Interactive
// diagnostics and other individual frames retain their shorter budget.
const UI_WAIT: Duration = Duration::from_secs(16);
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

struct Reply {
    arg: u32,
    data: Vec<u8>,
}

fn protocol(message: &'static str) -> crate::OperationError {
    crate::ErrorCode::GuestProtocol.with_message(message)
}

struct Client {
    link: Option<Connection>,
    session: Session,
    boot: String,
    /// Virtual clock at the greeting, for timing actions on slow TCG guests.
    virtual_ms: u32,
    since: Instant,
    /// All frames of a bounded observation share its wall-clock deadline.
    deadline: Option<Instant>,
    id: u32,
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
    async fn system_ready(&mut self) -> Result<bool> {
        let response = self.exchange(Op::SystemReady, 0, &[]).await?;
        ensure!(
            response.data.is_empty() && response.arg <= 1,
            "原厂系统服务状态无效"
        );
        Ok(response.arg == 1)
    }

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
        let peer = match self.deadline {
            Some(deadline) => self.session.guest_until(deadline).await?,
            None => self.session.resume_stream().await?,
        };
        ensure!(peer.boot == self.boot, crate::OperationError::changed());
        *self = peer;
        Ok(())
    }

    async fn exchange(&mut self, op: Op, arg: u32, data: &[u8]) -> Result<Reply> {
        self.exchange_for(op, arg, data, WAIT).await
    }

    async fn exchange_for(
        &mut self,
        op: Op,
        arg: u32,
        data: &[u8],
        limit: Duration,
    ) -> Result<Reply> {
        ensure!(data.len() <= CAPACITY - HEADER, "Guest Tools 请求过大");
        let deadline = self.deadline.unwrap_or_else(|| Instant::now() + limit);
        ensure!(
            deadline > Instant::now(),
            crate::ErrorCode::Timeout.with_message(format!("等待 Guest Tools 超时，未发送 {op:?}"))
        );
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
        // Return the connection only after consuming the complete reply. A cancelled
        // or incomplete frame must not be mistaken for the next command's result.
        let mut link = self.link.take().context(LinkError::Disconnected)?;
        let (status, reply) = timeout_at(deadline, async {
            let stream = &mut link.stream;
            let mut header = [0; HEADER];
            stream
                .write_all(&request)
                .await
                .context(LinkError::Disconnected)?;
            // A length-only frame comes from the mailbox, before the
            // firmware has accepted this request. EOF alone is ambiguous.
            stream
                .read_exact(&mut header[..4])
                .await
                .context(LinkError::Disconnected)?;
            ensure!(
                word(&header, 0) != 4,
                crate::ErrorCode::Busy
                    .with_message("Guest Tools 仍在处理前一个请求，本次请求未送达设备")
            );
            stream
                .read_exact(&mut header[4..])
                .await
                .context(LinkError::Disconnected)?;
            let [len, magic, id, operation, status, arg]: [u32; HEADER / 4] =
                std::array::from_fn(|i| word(&header, i));
            let len = len as usize;
            ensure!(
                (HEADER..=CAPACITY).contains(&len)
                    && magic == MAGIC
                    && id == self.id
                    && operation == op as u32,
                LinkError::Protocol
            );
            let mut data = vec![0; len - HEADER];
            stream
                .read_exact(&mut data)
                .await
                .context(LinkError::Disconnected)?;
            Ok::<_, anyhow::Error>((status as i32, Reply { arg, data }))
        })
        .await
        .with_context(|| {
            format!("Guest Tools {op:?} 无响应，请检查设备启动状态，操作结果未知")
        })??;
        self.link = Some(link);
        if status != 0 {
            return Err(GuestError(status).into());
        }
        Ok(reply)
    }
}

impl Session {
    /// Confirm that the actual system task can process a message. No
    /// assumptions about dial layout, splash images or the screen state.
    pub(crate) async fn system_ready(&self) -> Result<bool> {
        // Waiting behind a diagnostic request is not a failed firmware
        // handshake. Start the UI deadline only after owning the mailbox.
        let (mut client, _) = self
            .greeting(getrandom::u32()?, self.device.boot_wait_limit(false), None)
            .await?;
        client.deadline = Some(Instant::now() + UI_WAIT);
        client.system_ready().await
    }

    fn run_lock_file(&self, name: &str) -> Result<File> {
        Ok(File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.device.logs_dir(self.id()).join(name))?)
    }

    // Check the live target and version before any file operation.
    async fn greeting(
        &self,
        challenge: u32,
        queue: Duration,
        deadline: Option<Instant>,
    ) -> Result<(Client, GuestInfo)> {
        let run = self.active()?;
        let port = run.endpoints.guest.context(LinkError::Disabled)?;
        let next = self.run_lock_file("guest-next.lock")?;
        let slot = self.run_lock_file("guest.lock")?;
        // One mailbox per run, including across separate CLI processes.
        // Wait for local ownership only. Never retry an exchange.
        let limit = deadline.unwrap_or_else(|| Instant::now() + queue);
        acquire(&next, limit).await?;
        acquire(&slot, limit).await?;
        next.unlock()?;
        let stream = timeout_at(
            deadline.unwrap_or_else(|| Instant::now() + WAIT),
            TcpStream::connect((Ipv4Addr::LOCALHOST, port)),
        )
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
            deadline,
            id: getrandom::u32()?,
        };
        let reply = client.exchange(Op::Info, challenge, &[]).await?;
        let info = self.info_from_reply(&reply.data, challenge)?;
        // QMP system_reset preserves the QEMU session and virtual clock,
        // but not the NuttX tasks or their open files.
        client.boot.push_str(&format!("/{}", info.service_start_ms));
        client.virtual_ms = info.virtual_ms;
        Ok((client, info))
    }

    async fn guest(&self) -> Result<Client> {
        Ok(self.greeting(getrandom::u32()?, SLOT_WAIT, None).await?.0)
    }

    async fn guest_until(&self, deadline: Instant) -> Result<Client> {
        Ok(self
            .greeting(getrandom::u32()?, SLOT_WAIT, Some(deadline))
            .await?
            .0)
    }

    // Extend only the local queue timeout for an ongoing transfer, live
    // log or terminal. The NSH lease is 30 virtual seconds.
    async fn resume_stream(&self) -> Result<Client> {
        Ok(self
            .greeting(getrandom::u32()?, Duration::from_secs(15), None)
            .await?
            .0)
    }

    pub async fn guest_info(&self, challenge: u32) -> Result<GuestInfo> {
        Ok(self.greeting(challenge, SLOT_WAIT, None).await?.1)
    }

    fn info_from_reply(&self, b: &[u8], challenge: u32) -> Result<GuestInfo> {
        ensure!(
            b.len() == INFO_WORDS * 4,
            protocol("Guest Tools 握手长度无效")
        );
        let [
            echo,
            version,
            image,
            requests,
            virtual_ms,
            uptime,
            ns,
            rtc_lo,
            rtc_hi,
            rtc_ns,
            abi,
            service_start_ms,
        ]: [u32; INFO_WORDS] = std::array::from_fn(|i| word(b, i));
        ensure!(
            echo == challenge
                && version == VERSION
                && abi == ABI_TAG
                && image == self.device.guest_profile()?.id(),
            protocol("Guest Tools 版本、固件或回显不符")
        );
        let rtc = (i64::from(rtc_hi) << 32) | i64::from(rtc_lo);
        ensure!(
            ns < 1_000_000_000 && rtc_ns < 1_000_000_000,
            protocol("设备时间无效")
        );
        Ok(GuestInfo {
            target: format!(
                "{}@{}",
                self.device.identity().board,
                self.device.identity().version
            ),
            version,
            echo,
            requests,
            virtual_ms,
            service_start_ms,
            uptime_ms: u64::from(uptime) * 1000 + u64::from(ns / 1_000_000),
            realtime_ms: rtc
                .checked_mul(1000)
                .and_then(|v| v.checked_add(i64::from(rtc_ns / 1_000_000)))
                .with_context(|| protocol("设备时钟溢出"))?,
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
            -3 => "ESRCH 会话已过期或不存在",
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
            -110 => "ETIMEDOUT 设备请求超时，操作结果未知",
            -125 => "ECANCELED 设备请求已在执行前取消",
            _ => "设备服务错误",
        };
        write!(f, "Guest Tools {reason} ({code})")
    }
}
