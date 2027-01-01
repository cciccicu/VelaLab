//! Each live console owns one long-running IPC call and a channel for keystrokes.
//! The frontend gets its input handle only after the guest or debugger is ready.
mod gdb;

use anyhow::{Context, Result, ensure};
use emulator::{Session, guest::GuestTerminal};
use serde::Deserialize;
use std::{
    collections::HashMap,
    net::Ipv4Addr,
    sync::{LazyLock, Mutex},
    time::Duration,
};
use tauri::ipc::{Channel, InvokeResponseBody};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::mpsc::{self, UnboundedReceiver, UnboundedSender},
    time::sleep,
};

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Nsh,
    Gdb,
    Uart,
}

type Commands = UnboundedReceiver<String>;
type Writers = HashMap<u32, UnboundedSender<String>>;
static INPUTS: LazyLock<Mutex<Writers>> = LazyLock::new(Default::default);

// A receiver lives until the last ShellClose completes, even after its
// input handle has been removed by the frontend.
static NSH: LazyLock<tokio::sync::watch::Sender<()>> =
    LazyLock::new(|| tokio::sync::watch::channel(()).0);

pub fn finish_shutdown() {
    tauri::async_runtime::block_on(async {
        if tokio::time::timeout(Duration::from_secs(3), NSH.closed())
            .await
            .is_err()
        {
            eprintln!("等待 NSH 终端关闭超时");
        }
    });
}

struct Output(Channel<InvokeResponseBody>);

impl Output {
    fn ready(&self) -> Result<()> {
        let meta = serde_json::json!({ "id": self.0.id() });
        self.0.send(InvokeResponseBody::Json(meta.to_string()))?;
        Ok(())
    }

    fn write(&self, data: impl Into<Vec<u8>>) -> Result<()> {
        self.0.send(InvokeResponseBody::Raw(data.into()))?;
        Ok(())
    }
}

pub fn shutdown() {
    INPUTS.lock().unwrap().clear();
}

#[tauri::command]
pub fn terminal_input(id: u32, data: Option<String>) -> Result<(), String> {
    let mut inputs = INPUTS.lock().unwrap();
    if let Some(data) = data {
        inputs
            .get(&id)
            .ok_or("终端已断开")?
            .send(data)
            .map_err(|_| "终端已断开".to_string())?;
    } else {
        inputs.remove(&id);
    }
    Ok(())
}

#[tauri::command]
pub async fn terminal_open(
    token: String,
    kind: Tool,
    stream: Channel<InvokeResponseBody>,
) -> Result<(), String> {
    let _nsh = matches!(kind, Tool::Nsh).then(|| NSH.subscribe());
    let official = crate::live::sdk_session(&token);
    let session = if official.is_none() {
        Some(crate::session(&token)?)
    } else {
        None
    };
    let id = stream.id();
    let (tx, rx) = mpsc::unbounded_channel();
    INPUTS.lock().unwrap().insert(id, tx);
    let result = match (official, session) {
        (Some(s), _) if matches!(kind, Tool::Nsh) => {
            let out = Output(stream);
            async {
                out.ready()?;
                s.terminal(rx, |data| out.write(data)).await
            }
            .await
        }
        (_, Some(s)) => run(s, kind, rx, Output(stream)).await,
        _ => Err(anyhow::anyhow!("官方镜像只提供 NSH 终端")),
    };
    INPUTS.lock().unwrap().remove(&id);
    result.map_err(|e| format!("{e:#}"))
}

async fn run(session: Session, kind: Tool, mut rx: Commands, output: Output) -> Result<()> {
    match kind {
        Tool::Nsh => {
            let mut term = session.terminal_as("桌面端（VelaLab Emulator UI）").await?;
            let result = nsh(&mut term, &mut rx, &output).await;
            let closed = term.close().await;
            result.and(closed)
        }
        Tool::Gdb | Tool::Uart => {
            let ports = session
                .status()
                .await?
                .debug
                .context("设备未开放调试端口，请重启并启用调试")?;
            if matches!(kind, Tool::Gdb) {
                gdb::run(&session, ports.gdb, rx, output).await
            } else {
                uart(ports.uart, &mut rx, &output).await
            }
        }
    }
}

async fn nsh(term: &mut GuestTerminal, rx: &mut Commands, output: &Output) -> Result<()> {
    output.ready()?;
    let mut pending = Vec::new();
    while !rx.is_closed() {
        let frame = term.step(&pending).await?;
        pending.drain(..frame.written);
        let busy = frame.written > 0 || !frame.output.is_empty();
        if !frame.output.is_empty() {
            output.write(frame.output)?;
        }
        if frame.closed {
            break;
        }
        // Poll an idle shell to drain background output and keep its FIFO lease.
        let data = if busy {
            let Ok(data) = rx.try_recv() else { continue };
            data
        } else {
            tokio::select! {
                command = rx.recv() => match command { Some(data) => data, None => break },
                _ = sleep(Duration::from_millis(80)) => continue,
            }
        };
        pending.extend_from_slice(data.as_bytes());
    }
    Ok(())
}

async fn uart(port: u16, rx: &mut Commands, output: &Output) -> Result<()> {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .await
        .with_context(|| format!("无法连接设备串口 127.0.0.1:{port}"))?;
    output.ready()?;
    let mut bytes = [0u8; 4096];
    loop {
        tokio::select! {
            n = stream.read(&mut bytes) => {
                let n = n.context("读取设备串口失败")?;
                ensure!(n > 0, "设备串口已断开");
                output.write(&bytes[..n])?;
            }
            command = rx.recv() => match command {
                Some(data) => stream.write_all(data.as_bytes()).await?,
                None => return Ok(()),
            }
        }
    }
}
