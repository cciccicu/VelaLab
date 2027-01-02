//! Private JSON-RPC peer for one VS Code extension host. The emulator worker
//! owns device lifetime, so EOF here only ends this client's jobs.
mod debug;
mod device;
mod files;
mod hardware;
mod inspect;
mod phone;
mod preview;
mod project;
mod sdk;
mod terminal;

use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{BufRead, Write},
    sync::RwLock,
};
use tokio::sync::{mpsc, oneshot};
use velalab_project::SelectionError;

#[derive(Deserialize)]
struct Message {
    id: Option<u64>,
    method: String,
    #[serde(default)]
    params: Value,
}

// vscode-jsonrpc uses Content-Length in bytes, including for non-ASCII paths.
fn read_frame(input: &mut impl BufRead) -> Result<Option<Vec<u8>>> {
    let mut length = None;
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        if line.trim().is_empty() {
            break;
        }
        if let Some(n) = line.strip_prefix("Content-Length:") {
            length = Some(n.trim().parse::<usize>()?);
        }
    }
    let mut body = vec![0; length.context("缺少 Content-Length")?];
    input.read_exact(&mut body)?;
    Ok(Some(body))
}

fn write_frames(mut rx: mpsc::UnboundedReceiver<Value>) -> Result<()> {
    let mut out = std::io::stdout().lock();
    while let Some(frame) = rx.blocking_recv() {
        let bytes = serde_json::to_vec(&frame)?;
        write!(out, "Content-Length: {}\r\n\r\n", bytes.len())?;
        out.write_all(&bytes)?;
        out.flush()?;
    }
    Ok(())
}

fn failure(error: anyhow::Error) -> Value {
    let data = if let Some(e) = error.downcast_ref::<emulator::settings::PublicationError>() {
        json!({"last":debug::reading_value(e.last.clone()),"cause":e.cause})
    } else if let Some(e) = error.downcast_ref::<emulator::InteractionError>() {
        json!({"completed":e.completed,"delivery":e.delivery,"cause":e.cause})
    } else if let Some(e) = error.downcast_ref::<velalab_canopus_development::Failure>() {
        json!({"report":e.report,"cause":e.cause})
    } else {
        match error.downcast_ref::<SelectionError>() {
            Some(SelectionError::MissingWatchfaceId) => json!({"missing":"id"}),
            Some(SelectionError::MultipleTargets(targets)) => {
                json!({"missing":"target","targets":targets})
            }
            _ => json!(error.downcast_ref::<emulator::install::Failure>()),
        }
    };
    let code = if error.is::<serde_json::Error>() {
        -32602
    } else {
        -32000
    };
    json!({"code":code,"message":format!("{error:#}"),"data":data})
}

type Sender = mpsc::UnboundedSender<Value>;

async fn dispatch(
    host: emulator::Host,
    id: u64,
    msg: Message,
    out: Sender,
    input: Option<mpsc::UnboundedReceiver<Value>>,
) -> Result<Value, Value> {
    let method = msg.method.as_str();
    match method {
        "project/build" | "project/installTools" => {
            let diagnostics = out.clone();
            let entry = msg.params["entry"].clone();
            velalab_toolchain::process::with_output(
                false,
                move |stage, stream, text| {
                    let _ = out.send(json!({"jsonrpc":"2.0","method":"project/output",
                    "params":{"id":id, "stage":stage, "stream":stream, "text":text}}));
                },
                velalab_toolchain::process::with_diagnostics(
                    move |item| {
                        let _ = diagnostics
                            .send(json!({"jsonrpc":"2.0","method":"project/diagnostic",
                      "params":{"entry":entry,"item":item}}));
                    },
                    project::handle(method, msg.params),
                ),
            )
            .await
        }
        _ if method.starts_with("project/") => project::handle(method, msg.params).await,
        "host/version" => Ok(json!({"version": env!("CARGO_PKG_VERSION")})),
        "device/officialPresets" => sdk::presets().await,
        _ if method.starts_with("device/")
            && msg.params["id"].as_str().is_some_and(official::is_official) =>
        {
            sdk::handle(method, msg.params, out, input).await
        }
        "device/observe" => preview::observe(&host, msg.params, out).await,
        "device/preview" => preview::show(&host, msg.params, out, input.unwrap()).await,
        _ if method.starts_with("terminal/") => {
            terminal::handle(&host, method, msg.params, out).await
        }
        "device/create" => device::create(&host, msg.params, out).await,
        _ if method.starts_with("device/") => device::handle(&host, method, msg.params).await,
        _ => return Err(json!({"code":-32601, "message":format!("未知方法 {method}")})),
    }
    .map_err(failure)
}

struct HostCache(RwLock<emulator::Host>);

impl HostCache {
    fn new() -> Result<Self> {
        Ok(Self(RwLock::new(emulator::local_host()?)))
    }

    fn current(&self) -> Result<emulator::Host> {
        let expected = velalab_paths::instances()?;
        {
            let guard = self.0.read().unwrap();
            if guard.instances_dir() == expected.as_path() {
                return Ok(guard.clone());
            }
        }
        let next = emulator::local_host()?;
        *self.0.write().unwrap() = next.clone();
        Ok(next)
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let hosts = HostCache::new()?;
    let (out, rx) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        if let Err(error) = write_frames(rx) {
            eprintln!("{error:#}");
        }
    });
    let mut requests = HashMap::<u64, oneshot::Sender<()>>::new();
    let mut viewer: Option<(Value, mpsc::UnboundedSender<Value>)> = None;
    let mut input = std::io::stdin().lock();
    while let Some(frame) = read_frame(&mut input)? {
        let msg: Message = match serde_json::from_slice(&frame) {
            Ok(msg) => msg,
            Err(e) => {
                out.send(json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":e.to_string()}}))?;
                continue;
            }
        };
        if msg.method == "$/cancelRequest" {
            if let Some(id) = msg.params["id"].as_u64()
                && let Some(cancel) = requests.remove(&id)
            {
                let _ = cancel.send(());
            }
            continue;
        }
        // Deliver pointer events in wire order. A replaced view can never
        // release or move the finger held by the next view.
        if msg.method == "preview/event" {
            if let Some((token, tx)) = &viewer
                && *token == msg.params["token"]
            {
                let _ = tx.send(msg.params);
            }
            continue;
        }
        let Some(id) = msg.id else { continue };
        let events = (msg.method == "device/preview").then(|| {
            let (tx, rx) = mpsc::unbounded_channel();
            viewer = Some((msg.params["token"].clone(), tx));
            rx
        });
        requests.retain(|_, cancel| !cancel.is_closed());
        let (cancel, cancelled) = oneshot::channel();
        requests.insert(id, cancel);
        let host = hosts.current();
        let out = out.clone();
        tokio::spawn(async move {
            let host = match host {
                Ok(host) => host,
                Err(error) => {
                    let _ = out.send(json!({"jsonrpc":"2.0","id":id,"error":failure(error)}));
                    return;
                }
            };
            // Let the current gesture release before stopping an input sequence.
            let result = if msg.method == "device/actions" {
                device::actions(&host, msg.params, cancelled)
                    .await
                    .map_err(failure)
            } else {
                tokio::select! {
                    _ = cancelled => Err(json!({"code":-32800,"message":"操作已取消"})),
                    result = dispatch(host, id, msg, out.clone(), events) => result,
                }
            };
            let _ = out.send(match result {
                Ok(value) => json!({"jsonrpc":"2.0","id":id,"result":value}),
                Err(error) => json!({"jsonrpc":"2.0","id":id,"error":error}),
            });
        });
    }
    Ok(())
}
