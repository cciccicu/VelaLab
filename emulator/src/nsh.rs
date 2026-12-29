//! A single UART exchange. Never send a command based on an old log prompt.
use crate::Session;
use anyhow::{Context, Result, ensure};
use std::{
    net::Ipv4Addr,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

async fn prompt(stream: &mut TcpStream) -> Result<String> {
    let mut data = Vec::new();
    let mut buf = [0; 4096];
    loop {
        let n = stream.read(&mut buf).await?;
        ensure!(n > 0, "设备串口已断开");
        let start = data.len().saturating_sub(6);
        data.extend_from_slice(&buf[..n]);
        ensure!(
            data.len() <= 1 << 20,
            "串口输出超过 1 MiB，仍未收到 NSH 提示符"
        );
        for i in start..data.len() {
            if (i == 0 || data[i - 1] == b'\n')
                && (data[i..].starts_with(b"ap> ") || data[i..].starts_with(b"nsh> "))
            {
                return Ok(String::from_utf8_lossy(&data[..i])
                    .replace("\r\n", "\n")
                    .replace("\x1b[K", ""));
            }
        }
    }
}

impl Session {
    /// Wait for a live prompt, send once, and return the actual serial transcript.
    pub async fn serial_shell(&self, command: &str) -> Result<String> {
        ensure!(
            !command.trim().is_empty() && !command.contains(['\r', '\n', '\0']),
            "请输入一行 NSH 命令"
        );
        let run = self.active()?;
        let ports = run
            .endpoints
            .debug
            .ok_or_else(crate::OperationError::debug_required)?;
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, ports.uart))
            .await
            .context("连接设备串口失败")?;
        let elapsed = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs_f64() - run.created;
        let wait = (30.0 - elapsed).clamp(3.0, 30.0);
        // A CR queued before NSH starts would elicit a second prompt, which
        // could otherwise be mistaken for completion of the user's command.
        if self
            .device
            .uart_tail(&run, 500)?
            .lines()
            .any(|line| line.starts_with("ap> ") || line.starts_with("nsh> "))
        {
            stream.write_all(b"\r").await?;
        }
        timeout(Duration::from_secs_f64(wait), prompt(&mut stream))
            .await
            .context("串口未返回 NSH 提示符，未发送命令。部分固件仅在开机时短暂开放 NSH")??;
        stream.write_all(format!("{command}\r").as_bytes()).await?;
        let result = timeout(Duration::from_secs(15), prompt(&mut stream))
            .await
            .context("已发送命令，未等到下一条 NSH 提示符。请查看串口日志")??;
        Ok(result.trim_end().to_owned())
    }
}
