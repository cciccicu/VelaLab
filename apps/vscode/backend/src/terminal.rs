//! One request owns one console. Cancelling it drops the input sender,
//! allowing even a busy guest shell to finish its current step and close.
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use emulator::{DebugService, Host, Session, guest::GuestTerminal};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    net::Ipv4Addr,
    sync::{LazyLock, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::mpsc::{self, UnboundedReceiver, UnboundedSender},
    time::sleep,
};

type Writers = HashMap<String, UnboundedSender<String>>;
static INPUTS: LazyLock<Mutex<Writers>> = LazyLock::new(Default::default);

struct InputLease(String);

impl Drop for InputLease {
    fn drop(&mut self) {
        INPUTS.lock().unwrap().remove(&self.0);
    }
}

struct Output {
    token: String,
    out: crate::Sender,
}

impl Output {
    // Null marks readiness. Preserve bytes across split UTF-8 characters.
    fn send(&self, bytes: Option<&[u8]>) -> Result<()> {
        self.out.send(json!({
            "jsonrpc": "2.0", "method": "$/progress",
            "params": { "token": self.token, "value": bytes.map(|b| STANDARD.encode(b)) }
        }))?;
        Ok(())
    }
}

pub async fn handle(host: &Host, method: &str, params: Value, out: crate::Sender) -> Result<Value> {
    if method == "terminal/gdb" {
        let session = crate::device::session(host, &params)?;
        let script = if session.device().config()?.debug_service == DebugService::Enabled {
            session.gdb_script()?
        } else {
            let port = debug_ports(&session).await?.gdb;
            format!("target remote 127.0.0.1:{port}\n")
        };
        return Ok(Value::String(script));
    }
    let token = params["token"].as_str().context("缺少终端标识")?;
    if method == "terminal/input" {
        let data = params["data"].as_str().context("缺少终端输入")?;
        INPUTS
            .lock()
            .unwrap()
            .get(token)
            .context("终端已关闭")?
            .send(data.to_owned())
            .context("终端已断开")?;
        return Ok(Value::Null);
    }
    ensure!(method == "terminal/open", "未知终端操作 {method}");
    let (tx, mut rx) = mpsc::unbounded_channel();
    {
        let mut inputs = INPUTS.lock().unwrap();
        ensure!(!inputs.contains_key(token), "终端标识重复");
        inputs.insert(token.to_owned(), tx);
    }
    let _lease = InputLease(token.to_owned());
    let output = Output {
        token: token.to_owned(),
        out,
    };
    if params["id"].as_str().is_some_and(official::is_official) {
        ensure!(params["tool"] == "nsh", "官方模拟器仅支持 NSH 终端");
        let session = crate::sdk::session(&params)?;
        output.send(None)?;
        session
            .terminal(rx, |bytes| output.send(Some(&bytes)))
            .await?;
        return Ok(Value::Null);
    }
    let session = crate::device::session(host, &params)?;
    match params["tool"].as_str() {
        Some("nsh") => {
            // The request can be cancelled while opening, reading or writing.
            // Keep the close handshake independent of the RPC lifetime.
            tokio::spawn(async move {
                let mut shell = session.terminal_as("VS Code 扩展").await?;
                let result = nsh(&mut shell, &mut rx, output).await;
                result.and(shell.close().await)
            })
            .await??;
        }
        Some("uart") => uart(debug_ports(&session).await?.uart, &mut rx, output).await?,
        _ => bail!("未知终端类型"),
    }
    Ok(Value::Null)
}

async fn debug_ports(session: &Session) -> Result<emulator::DebugPorts> {
    session
        .status()
        .await?
        .debug
        .context("本次启动没有开放调试端口，请以调试模式重启设备")
}

async fn nsh(
    shell: &mut GuestTerminal,
    rx: &mut UnboundedReceiver<String>,
    output: Output,
) -> Result<()> {
    output.send(None)?;
    let mut pending = Vec::new();
    while !rx.is_closed() {
        let frame = shell.step(&pending).await?;
        pending.drain(..frame.written);
        if !frame.output.is_empty() {
            output.send(Some(&frame.output))?;
        }
        if frame.closed {
            break;
        }
        if frame.written > 0 || !frame.output.is_empty() {
            if pending.is_empty()
                && let Ok(data) = rx.try_recv()
            {
                pending = data.into_bytes();
            }
            continue;
        }
        // Idle shells also need regular steps to drain background output.
        tokio::select! {
            data = rx.recv() => match data {
                Some(data) => pending.extend_from_slice(data.as_bytes()),
                None => break,
            },
            _ = sleep(Duration::from_millis(80)) => (),
        }
    }
    Ok(())
}

async fn uart(port: u16, rx: &mut UnboundedReceiver<String>, output: Output) -> Result<()> {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .await
        .with_context(|| format!("无法连接调试串口 127.0.0.1:{port}"))?;
    output.send(None)?;
    let mut bytes = [0; 4096];
    loop {
        tokio::select! {
            count = stream.read(&mut bytes) => {
                let count = count.context("读取串口失败")?;
                if count == 0 { return Ok(()) }
                output.send(Some(&bytes[..count]))?;
            },
            data = rx.recv() => match data {
                Some(data) => stream.write_all(data.as_bytes()).await.context("写入串口失败")?,
                None => return Ok(()),
            },
        }
    }
}
