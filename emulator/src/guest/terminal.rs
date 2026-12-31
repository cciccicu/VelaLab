//! Native NSH I/O on debug boots. A line is never replayed after a
//! timeout. Never keep a mailbox lock while an IDE processes a frame.
use super::{
    Client, Op, Session, protocol,
    wire::{CAPACITY, HEADER},
};
use anyhow::{Context, Result, ensure};
use std::time::Duration;
use tokio::time::{sleep, timeout};

mod commands;
pub use commands::NshCommands;

pub struct GuestTerminal {
    pub pid: u32,
    session: Session,
    boot: String,
    id: u32,
    closed: bool,
}

#[derive(Debug)]
pub struct TerminalFrame {
    pub written: usize,
    pub output: Vec<u8>,
    pub closed: bool,
}

impl GuestTerminal {
    async fn client(&self) -> Result<Client> {
        ensure!(!self.closed, "NSH 终端已关闭");
        let client = self.session.resume_stream().await?;
        ensure!(client.boot == self.boot, crate::OperationError::changed());
        Ok(client)
    }

    /// Feed at most one frame and drain any available output. The caller
    /// owns bytes after 'written'. Poll even with empty input to keep a
    /// terminal alive. The device reclaims abandoned FIFOs after 30 virtual s.
    pub async fn step(&mut self, input: &[u8]) -> Result<TerminalFrame> {
        let mut client = self.client().await?;
        let data = &input[..input.len().min(CAPACITY - HEADER)];
        let reply = client.exchange(Op::ShellIo, self.id, data).await?;
        let closed = reply.arg >> 31 != 0;
        let written = (reply.arg & 0x7fff_ffff) as usize;
        ensure!(written <= data.len(), protocol("NSH 输入计数无效"));
        self.closed = closed;
        Ok(TerminalFrame {
            written,
            output: reply.data,
            closed,
        })
    }

    pub async fn close(self) -> Result<()> {
        if !self.closed {
            self.client()
                .await?
                .exchange(Op::ShellClose, self.id, &[])
                .await?;
        }
        Ok(())
    }
}

impl Session {
    async fn start_shell(&self, args: &[u8]) -> Result<GuestTerminal> {
        let run = self.active()?;
        ensure!(
            run.endpoints.debug.is_some(),
            crate::OperationError::debug_required()
        );
        let mut client = self.guest().await?;
        self.active()?;
        let id = getrandom::u32()?;
        let reply = client.exchange(Op::ShellOpen, id, args).await?;
        Ok(GuestTerminal {
            pid: reply.arg,
            session: self.clone(),
            boot: client.boot,
            id,
            closed: false,
        })
    }

    /// The same guest task and working directory survive across lines.
    pub async fn terminal(&self) -> Result<GuestTerminal> {
        self.start_shell(&[]).await
    }

    /// Capture stdout and stderr from the firmware's sh -c. EOF does not
    /// carry a POSIX exit code. Long-running jobs belong in terminal.
    pub async fn shell(&self, command: &str) -> Result<Vec<u8>> {
        ensure!(
            !command.trim().is_empty()
                && !command.contains(['\0', '\r', '\n'])
                && command.len() <= 1024,
            crate::ErrorCode::InvalidArgument.with_message("请输入一行 NSH 命令，最多 1024 字节")
        );
        let mut args = command.as_bytes().to_vec();
        args.push(0);
        // The caller can stop waiting during ShellOpen or ShellIo. Finish the
        // exchange before releasing the pipes, even if the caller is gone.
        let session = self.clone();
        let (reply, wait) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            if !reply.is_closed() {
                let result = session.capture(&args, || reply.is_closed()).await;
                let _ = reply.send(result);
            }
        });
        wait.await?
    }

    async fn capture(&self, args: &[u8], cancelled: impl Fn() -> bool) -> Result<Vec<u8>> {
        let mut terminal = self.start_shell(args).await?;
        let result = timeout(Duration::from_secs(15), async {
            let mut bytes = vec![];
            loop {
                ensure!(!cancelled(), "已取消等待 NSH 输出");
                let frame = terminal.step(&[]).await?;
                ensure!(
                    frame.output.len() + bytes.len() <= 1024 * 1024,
                    "NSH 输出超过 1 MiB，请使用交互终端"
                );
                bytes.extend(&frame.output);
                if frame.closed {
                    return Ok::<_, anyhow::Error>(bytes);
                }
                if frame.output.is_empty() {
                    sleep(Duration::from_millis(10)).await;
                }
            }
        })
        .await
        .context("NSH 命令未在 15 秒内结束，执行结果未知")
        .and_then(|r| r);
        // A close releases the pipes. Never send the command again.
        if result.is_err() {
            let _ = timeout(super::WAIT, terminal.close()).await;
        }
        result
    }
}
