//! Power belongs to the persistent device. Deployment and log readers always
//! refer to the run selected by the extension, even across separate RPCs.
use anyhow::{Context, Result, bail, ensure};
use emulator::{
    BootState, ConfigUpdate, DebugService, DevelopmentSetup, Device, ErrorCode, Host, LogSource,
    MODELS, Session, SetupChange, StartOptions, Status,
    guest::GuestLogCursor,
    install::{InstallDetails, InstallStatus, ResourceKind},
};
use serde::Deserialize;
use serde_json::{Value, from_value, json, to_value};
use std::path::PathBuf;
use velalab_project::ProjectKind;

#[derive(Deserialize)]
struct Create {
    id: String,
    name: String,
    board: String,
    version: String,
    ota: Option<PathBuf>,
    token: String,
}

pub async fn create(host: &Host, params: Value, out: crate::Sender) -> Result<Value> {
    let args: Create = from_value(params)?;
    let config = ConfigUpdate {
        display_name: Some(args.name),
        debug_service: Some(DebugService::Enabled),
        development_setup: SetupChange::Set(DevelopmentSetup {
            language: "zh_CN".into(),
        }),
    };
    host.create_with_progress(
        &args.board,
        Some(&args.version),
        &args.id,
        args.ota.as_deref(),
        config,
        move |event| {
            let live = matches!(
                event,
                emulator::CreateProgress::Download {
                    finished: false,
                    ..
                }
            );
            let _ = out.send(json!({
                "jsonrpc":"2.0", "method":"$/progress",
                "params":{"token":args.token,"value":{"message":event.to_string(),"live":live}}
            }));
        },
    )
    .await?;
    Ok(json!({"id":args.id}))
}

fn list(host: &Host) -> Result<Value> {
    let devices = host.devices()?.into_iter().map(|item| match item {
        Ok(d) => json!({
            "id":d.instance, "name":d.display_name, "board":d.model,
            "model":d.model_name, "version":d.version, "running":d.pid.is_some()
        }),
        Err(issue) => json!({"id":issue.instance, "error":issue.error.message}),
    });
    Ok(Value::Array(devices.collect()))
}

fn presets() -> Value {
    let models = MODELS.iter().map(|m| {
        json!({
            "board":m.board, "name":m.name, "experimental":m.experimental,
            "versions":m.versions.iter().map(|v| v.version).collect::<Vec<_>>()
        })
    });
    Value::Array(models.collect())
}

pub fn state(device: &Device, status: &Status) -> Result<Value> {
    let running = status.device.pid.is_some();
    let fault = match &status.boot {
        Some(BootState::Failed { error }) => Some(error),
        _ => status.worker_error.as_ref().or(status.qmp_error.as_ref()),
    };
    // A stopped device can still have a previous session for archived logs.
    Ok(json!({
        "running":running, "session":status.session.as_ref().filter(|_| running),
        "ready":matches!(status.boot, Some(BootState::Ready)),
        "fault":fault.map(ToString::to_string), "bluetooth":status.bluetooth,
        "tools":device.config()?.debug_service == DebugService::Enabled,
        "screen":status.probe.as_ref().map(|p| p.screen_state()),
        "generation":status.boot_generation
    }))
}

pub fn session(host: &Host, params: &Value) -> Result<Session> {
    let device = host.device(params["id"].as_str().context("请先选择设备")?)?;
    let session = device.session()?;
    ensure!(
        params["session"].as_str() == Some(session.id()),
        ErrorCode::SessionChanged.with_message("设备运行会话已改变，请重新连接")
    );
    Ok(session)
}

#[derive(Deserialize)]
struct Settings {
    name: Option<String>,
    service: Option<DebugService>,
    language: Option<String>,
}

fn configure(device: &Device, settings: Settings) -> Result<Value> {
    let development_setup = match settings.language {
        None => SetupChange::Keep,
        Some(language) if language.is_empty() => SetupChange::Clear,
        Some(language) => SetupChange::Set(DevelopmentSetup { language }),
    };
    Ok(to_value(device.update_config(ConfigUpdate {
        display_name: settings.name,
        debug_service: settings.service,
        development_setup,
    })?)?)
}

#[derive(Deserialize)]
struct Install {
    kind: ProjectKind,
    path: PathBuf,
}

async fn install(session: &Session, args: Install) -> Result<Value> {
    let kind = match args.kind {
        ProjectKind::QuickApp => ResourceKind::QuickApp,
        ProjectKind::Watchface => ResourceKind::Watchface,
        ProjectKind::Canopus => ResourceKind::Canopus,
    };
    // Preserve the typed Failure (including accepted but unreadable ACKs)
    // for the RPC error response. Never infer the ID from the filename.
    let receipt = session.install_resource(kind, &args.path, false).await?;
    let (resource, current) = match &receipt.details {
        InstallDetails::QuickApp { package, .. } => (package, None),
        InstallDetails::Watchface(face) => (&face.id, face.current),
        InstallDetails::Canopus(module) => (&module.id, None),
    };
    Ok(json!({
        "resource":resource, "status":receipt.status, "current":current,
        "rebootRequired":receipt.details.reboot_required(),
        "details":receipt.details
    }))
}

#[derive(Deserialize)]
struct Launch {
    kind: ProjectKind,
    resource: String,
    #[serde(default)]
    restart: bool,
}

async fn launch(session: &Session, args: Launch) -> Result<Value> {
    let id = &args.resource;
    Ok(match args.kind {
        ProjectKind::QuickApp if args.restart => {
            let pid = session.restart_app(id, None).await?;
            json!({"status":"confirmed", "rebootRequired":null, "pid":pid})
        }
        ProjectKind::QuickApp => {
            session.launch_app(id, None).await?;
            json!({"status":"sent", "rebootRequired":null})
        }
        ProjectKind::Watchface => {
            session.set_watchface(id).await?;
            json!({"status":"confirmed", "rebootRequired":null})
        }
        ProjectKind::Canopus => {
            let reply = session.activate_module(id).await?;
            json!({
                "status":InstallStatus::from_ack(reply.confirmed),
                "rebootRequired":reply.reboot_required, "details":reply
            })
        }
    })
}

#[derive(Deserialize)]
struct Logs {
    source: LogSource,
    cursor: Option<GuestLogCursor>,
}

async fn logs(session: &Session, args: Logs) -> Result<Value> {
    let batch = session
        .read_log(args.source, 500, false, args.cursor.as_ref())
        .await?;
    let mut reply = to_value(&batch)?;
    for (n, entry) in batch.entries.iter().enumerate() {
        reply["entries"][n]["error"] = json!(entry.is_error());
    }
    Ok(reply)
}

pub async fn handle(host: &Host, method: &str, params: Value) -> Result<Value> {
    match method {
        "device/list" => return list(host),
        "device/presets" => return Ok(presets()),
        _ => {}
    }
    let selected = || host.device(params["id"].as_str().context("请先选择设备")?);
    match method {
        "device/start" => {
            let device = selected()?;
            let started = device
                .start(StartOptions {
                    debug: true,
                    wait: true,
                    wait_timeout: None,
                })
                .await?;
            return state(&device, &started.status);
        }
        "device/status" => {
            let device = selected()?;
            return state(&device, &device.status().await?);
        }
        "device/stop" => return Ok(to_value(selected()?.stop(false).await?)?),
        "device/config" => return Ok(to_value(selected()?.config()?)?),
        "device/configure" => return configure(&selected()?, from_value(params)?),
        "device/delete" => {
            selected()?.delete()?;
            return Ok(Value::Null);
        }
        "device/display" => {
            let device = selected()?;
            let model = device.model();
            return Ok(json!({"size":model.screen,"radius":model.corner_radius,
                "buttons":model.buttons, "crown":model.crown}));
        }
        "device/skin" => {
            return Ok(to_value(velalab_device_io::skin::load(
                selected()?.model(),
            )?)?);
        }
        _ => {}
    }
    let session = session(host, &params)?;
    match method {
        _ if method.starts_with("device/inspect/") => {
            crate::inspect::handle(&session, method, params).await
        }
        _ if method.starts_with("device/hardware/") => {
            crate::hardware::handle(&session, method, params).await
        }
        "device/wake" => {
            session.wake().await?;
            Ok(Value::Null)
        }
        "device/button" => {
            let button = from_value(params["button"].clone())?;
            let duration = from_value(params["duration"].clone())?;
            session.button(button, duration).await?;
            Ok(Value::Null)
        }
        "device/install" => install(&session, from_value(params)?).await,
        "device/launch" => launch(&session, from_value(params)?).await,
        "device/logs" => logs(&session, from_value(params)?).await,
        "device/screenshot" => {
            let path = params["path"].as_str().context("请指定截图保存位置")?;
            let png = session.frame().await?.png()?;
            std::fs::write(path, png).with_context(|| format!("无法保存截图到 {path}"))?;
            Ok(json!({"path":path}))
        }
        _ => bail!("未知的设备操作 {method}"),
    }
}
