use crate::message;
use anyhow::Result;
use official::{Backend, Device, Session, Status};
use serde_json::{Value, json};
use tauri::ipc::{Channel, InvokeResponseBody};
use tokio::sync::mpsc::UnboundedReceiver;

fn backend() -> Result<Backend> {
    #[cfg(feature = "custom-protocol")]
    {
        Backend::local()
    }
    #[cfg(not(feature = "custom-protocol"))]
    {
        Ok(Backend::at_root(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."),
        ))
    }
}

#[tauri::command]
pub async fn official_manage(request: Value, progress: Channel<Value>) -> Result<Value, String> {
    backend()
        .map_err(message)?
        .run(request, move |event| {
            let _ = progress.send(event);
        })
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn official_action(
    token: String,
    action: String,
    arg: Option<Value>,
) -> Result<Value, String> {
    let session = crate::live::sdk_session(&token).ok_or("请先连接官方模拟器")?;
    session
        .call(&action, arg.unwrap_or_default())
        .await
        .map_err(message)
}

pub async fn append(
    items: &mut Vec<Value>,
    models: &mut Vec<Value>,
    issues: &mut Vec<String>,
) -> Result<()> {
    for row in official::list()? {
        let d = match row {
            Ok(d) => d,
            Err(e) => {
                issues.push(message(e));
                continue;
            }
        };
        let pid = match d.status().await {
            Ok(s) => s.pid,
            Err(e) => {
                issues.push(message(e));
                None
            }
        };
        let screen = &d.screen;
        let instance = d.instance();
        let name = format!("官方 · {}", d.image.id);
        items.push(json!({"instance":instance,"display_name":d.label(),"model":instance,"model_name":name,"version":d.image.version,
            "screen":[screen.width,screen.height],"pid":pid,"official":true}));
        models.push(json!({"id":instance,"name":name,"official":true,"buttons":["home"],"radius":screen.radius(),
            "crown":false,"xring":false,"experimental":false,"versions":[d.version()],"screen":[screen.width,screen.height]}));
    }
    Ok(())
}
pub async fn power(instance: &str, action: &str) -> Result<()> {
    match action {
        "stop" | "force" => {
            let s = Device::load(instance)?.session().await?;
            s.call(if action == "force" { "kill" } else { "stop" }, Value::Null)
                .await?;
        }
        "start" | "delete" => {
            backend()?
                .call(json!({"action":action,"name":instance,"debug":true}))
                .await?;
        }
        _ => anyhow::bail!("官方镜像不支持此电源操作"),
    }
    Ok(())
}

pub async fn observe(d: Device, mut state: Status, updates: &Channel<Value>) -> Result<()> {
    let mut last = Value::Null;
    loop {
        let s = json!({
            "running":state.pid.is_some(),"pid":state.pid,"session":state.session,"paused":state.paused,
            "debug":true,"tools":false,"displayed":state.ready(),"panel":state.ready().then_some("awake"),
            "fault":state.fault,"boot":state.boot.as_ref().map(|b|json!({"state":b})), "inspecting":state.inspecting,"canStopApp":state.can_stop_app
        });
        if s != last {
            updates.send(json!({"status":s}))?;
            last = s;
        }
        tokio::time::sleep(std::time::Duration::from_millis(750)).await;
        state = d.status().await?;
    }
}

pub async fn input(
    session: Session,
    mut events: UnboundedReceiver<crate::live::Input>,
) -> Result<()> {
    let mut stream = None;
    while let Some(event) = events.recv().await {
        if stream.is_none() {
            stream = Some(session.stream("touch", Value::Null).await?);
        }
        if let Some(channel) = &mut stream {
            channel.send(serde_json::to_value(event)?).await?;
            channel.next().await?;
        }
    }
    Ok(())
}

pub async fn frames(session: Session, output: Channel<InvokeResponseBody>) -> Result<()> {
    let mut frames = session.stream("frames", json!("RGB888")).await?;
    loop {
        let frame = frames.next().await?;
        output.send(InvokeResponseBody::Raw(official::decode(&frame["image"])?))?;
    }
}
