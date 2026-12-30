use crate::{device, message, session};
use anyhow::{Context, Result, bail};
use emulator::{Device, InputAction, InputDelivery, OverviewOptions, Session};
use serde_json::{Value, to_value};

#[tauri::command]
pub async fn diagnostic(
    instance: String,
    token: String,
    kind: String,
    arg: String,
    raw: bool,
) -> Result<Value, String> {
    let d = device(&instance)?;
    let s = if token.is_empty() {
        None
    } else {
        Some(session(&token)?.with_raw_screen(raw))
    };
    query(d, s, &token, &kind, arg).await.map_err(message)
}

async fn query(
    device: Device,
    session: Option<Session>,
    token: &str,
    index: &str,
    arg: String,
) -> Result<Value> {
    // Host observations also work after shutdown. Never acquire a replacement
    // session for an operation issued against the window's current binding.
    match index {
        "overview" => {
            return Ok(to_value(
                device.overview(OverviewOptions::default()).await?,
            )?);
        }
        "faults" => return Ok(to_value(&device.faults().await?)?),
        _ => {}
    }
    let session = session.context("请先连接正在运行的设备")?;
    Ok(match index {
        "system" => to_value(&session.diagnostics().await?)?,
        "tasks" => to_value(&session.tasks().await?)?,
        "storage" => {
            let path = if arg.is_empty() { "/data" } else { &arg };
            to_value(&session.storage(path).await?)?
        }
        "script" => session.gdb_script()?.into(),
        "guest" => to_value(
            &session
                .guest_info(chrono::Utc::now().timestamp_subsec_nanos())
                .await?,
        )?,
        "hardware" => to_value(&session.raw_hardware().await?)?,
        "actions" => {
            let actions: Vec<InputAction> =
                serde_json::from_str(&arg).context("无法解析动作数组")?;
            match session
                .interact_until(&actions, crate::live::unbound(token))
                .await
            {
                Ok(steps) => to_value(&steps)?,
                Err(error) => {
                    let delivery = match error.delivery {
                        InputDelivery::NotSent => "未发送",
                        InputDelivery::Unknown => "发送结果未知",
                    };
                    bail!(
                        "{error}（{delivery}）\n已完成的步骤\n{}",
                        serde_json::to_string_pretty(&error.completed)?
                    );
                }
            }
        }
        "shell" => String::from_utf8_lossy(&session.shell(&arg).await?)
            .into_owned()
            .into(),
        "serial" => session.serial_shell(&arg).await?.into(),
        _ => bail!("未知诊断操作"),
    })
}
