//! The official SDK has its own lifecycle. Only the view protocol is shared.
use crate::{Sender, preview::notify};
use anyhow::{Context, Result, bail, ensure};
use official::{Backend, Device, Session};
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;

pub async fn presets() -> Result<Value> {
    Backend::local()?.call(json!({"action":"presets"})).await
}

pub fn session(p: &Value) -> Result<Session> {
    Ok(Device::load(p["id"].as_str().context("未选择设备")?)?
        .bind(p["session"].as_str().context("未连接官方模拟器")?))
}

async fn state(d: &Device) -> Result<Value> {
    let s = d.status().await?;
    Ok(
        json!({"official":true,"session":s.session,"running":s.pid.is_some(),"ready":s.ready(),
        "paused":s.paused,"fault":s.fault,"screen":s.ready().then_some("awake"),"tools":false,
        "hasLogs":s.pid.is_some(),"bluetooth":null,"generation":null,"inspecting":s.inspecting,"canStopApp":s.can_stop_app}),
    )
}

fn progress(e: Value) -> Value {
    let label = e["label"].as_str().unwrap_or_default();
    let stage = e["stage"].as_str().unwrap_or_default();
    let text = match stage {
        "creating" => "创建设备",
        "cache" => "已缓存",
        "installed" => "安装完成",
        "download" => "下载中",
        _ => "准备组件",
    };
    let mut message = format!("{text} · {label}");
    if stage == "download" {
        let mib = |k: &str| e[k].as_f64().unwrap_or_default() / 1048576.0;
        message.push_str(&format!("  {:.1} MiB", mib("received")));
        if mib("total") > 0.0 {
            message.push_str(&format!(" / {:.1} MiB", mib("total")));
        }
        message.push_str(&format!(
            "  {:.1} MiB/s",
            e["speed"].as_f64().unwrap_or_default()
        ));
    }
    json!({"message":message,"live":stage=="download"})
}

pub async fn handle(
    method: &str,
    p: Value,
    out: Sender,
    input: Option<UnboundedReceiver<Value>>,
) -> Result<Value> {
    let id = p["id"].as_str().context("请先选择设备")?;
    let token = &p["token"];
    if method == "device/create" {
        let args = json!({"action":"create","name":id.trim_start_matches("official/"),
            "displayName":p["name"],"image":p["version"],"runtime":p["runtime"],"screen":p["screen"]});
        Backend::local()?
            .run(args, |e| {
                let _ = notify(&out, token, progress(e));
            })
            .await?;
        return Ok(json!({"id":id}));
    }
    let d = Device::load(id)?;
    match method {
        "device/observe" => {
            let mut last = Value::Null;
            loop {
                let value = state(&d).await?;
                if value != last {
                    notify(&out, token, value.clone())?;
                    last = value;
                }
                tokio::time::sleep(std::time::Duration::from_millis(750)).await;
            }
        }
        "device/status" => return state(&d).await,
        "device/display" => {
            return Ok(
                json!({"size":[d.screen.width,d.screen.height],"radius":d.screen.radius(),"buttons":["home"],"crown":false}),
            );
        }
        "device/skin" => return Ok(Value::Null),
        "device/start" => {
            Backend::local()?
                .call(json!({"action":"start","name":id,"debug":true}))
                .await?;
            return state(&d).await;
        }
        "device/stop" => {
            d.session().await?.call("stop", Value::Null).await?;
            return Ok(json!({"stopped":true,"reason":""}));
        }
        "device/delete" => {
            return Backend::local()?
                .call(json!({"action":"delete","name":id}))
                .await;
        }
        _ => {}
    }
    let s = session(&p)?;
    match method {
        "device/preview" => show(s, token, out, input.context("缺少画面通道")?).await,
        "device/pause" | "device/resume" => {
            let paused = method == "device/pause";
            s.call(if paused { "pause" } else { "resume" }, Value::Null)
                .await?;
            Ok(json!(paused))
        }
        "device/button" => {
            ensure!(p["button"] == "home", "此设备只提供主屏幕按键");
            s.call("press", json!({"key":102,"duration":p["duration"]}))
                .await
        }
        "device/screenshot" => {
            let path = p["path"].as_str().context("请指定截图保存位置")?;
            std::fs::write(path, s.screenshot().await?)
                .with_context(|| format!("无法保存截图到 {path}"))?;
            Ok(json!({"path":path}))
        }
        "device/install" | "device/launch" => {
            ensure!(p["kind"] == "quickapp", "官方模拟器仅支持快应用");
            if method == "device/install" {
                let r = s.call("install", p["path"].clone()).await?;
                Ok(
                    json!({"status":"confirmed","resource":r["target"],"current":null,"rebootRequired":false}),
                )
            } else {
                s.call("run", p["resource"].clone()).await?;
                Ok(json!({"status":"confirmed","rebootRequired":false}))
            }
        }
        "device/logs" => {
            let batch = s
                .call("logs", json!({"cursor":p["cursor"],"limit":500}))
                .await?;
            let entries=batch["entries"].as_array().context("无效的日志响应")?.iter().map(|e|
                json!({"time":"","task":0,"level":null,"tag":e["source"],"message":e["text"]})).collect::<Vec<_>>();
            Ok(
                json!({"entries":entries,"gap":batch["missed"].as_u64().unwrap_or(0)>0,"cursor":batch["cursor"],"truncated":false}),
            )
        }
        "device/officialAction" => {
            s.call(p["action"].as_str().context("缺少操作")?, p["arg"].clone())
                .await
        }
        _ => bail!("当前工具仅适用于真机固件模拟器"),
    }
}

async fn show(
    s: Session,
    token: &Value,
    out: Sender,
    mut events: UnboundedReceiver<Value>,
) -> Result<Value> {
    let mut frames = s.stream("frames", json!("PNG")).await?;
    let mut touch = s.stream("touch", Value::Null).await?;
    let mut painted = true;
    loop {
        tokio::select! {
            image=frames.next(),if painted=>{
                notify(&out,token,json!({"png":image?["image"]}))?;
                painted=false;
            }
            event=events.recv()=>{
                let Some(event)=event else{return Ok(Value::Null)};
                if event["kind"]=="painted" {painted=true}
                else { touch.send(event).await?;touch.next().await?; }
            }
        }
    }
}
