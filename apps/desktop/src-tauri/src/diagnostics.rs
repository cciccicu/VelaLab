use crate::{device, message, session};
use anyhow::{Context, Result, bail};
use emulator::{Device, InputAction, InputDelivery, OverviewOptions, Session};
use serde_json::to_string_pretty as pretty;

#[tauri::command]
pub async fn diagnostic(
    instance: String,
    token: String,
    kind: String,
    arg: String,
    raw: bool,
) -> Result<String, String> {
    let d = device(&instance)?;
    let s = if token.is_empty() {
        None
    } else {
        Some(session(&token)?.with_raw_screen(raw))
    };
    query(d, s, &kind, arg).await.map_err(message)
}

async fn query(
    device: Device,
    session: Option<Session>,
    index: &str,
    arg: String,
) -> Result<String> {
    // Host observations also work after shutdown. Never acquire a replacement
    // session for an operation issued against the window's current binding.
    match index {
        "overview" => {
            return Ok(pretty(
                &device
                    .overview(OverviewOptions {
                        registers: true,
                        ..Default::default()
                    })
                    .await?,
            )?);
        }
        "faults" => return Ok(pretty(&device.faults().await?)?),
        "logs" => {
            let logs = device.logs(200)?;
            return Ok(format!(
                "{}  {}\n{}\n\nQEMU\n{}\n\n伴侣\n{}\n\nUART\n{}",
                if logs.running {
                    "当前运行"
                } else {
                    "上次运行 · 已结束"
                },
                logs.session,
                logs.path.display(),
                logs.qemu,
                logs.companion,
                logs.uart
            ));
        }
        _ => {}
    }
    let session = session.context("请先连接正在运行的设备")?;
    Ok(match index {
        "system" => pretty(&session.diagnostics().await?)?,
        "tasks" => pretty(&session.tasks().await?)?,
        "storage" => {
            let path = if arg.is_empty() { "/data" } else { &arg };
            pretty(&session.storage(path).await?)?
        }
        "script" => session.gdb_script()?,
        "guest" => pretty(
            &session
                .guest_info(chrono::Utc::now().timestamp_subsec_nanos())
                .await?,
        )?,
        "hardware" => pretty(&session.raw_hardware().await?)?,
        "actions" => {
            let actions: Vec<InputAction> =
                serde_json::from_str(&arg).context("无法解析动作数组")?;
            match session.interact(&actions).await {
                Ok(steps) => pretty(&steps)?,
                Err(error) => {
                    let delivery = match error.delivery {
                        InputDelivery::NotSent => "未发送",
                        InputDelivery::Unknown => "发送结果未知",
                    };
                    bail!(
                        "{error}（{delivery}）\n已完成的步骤\n{}",
                        pretty(&error.completed)?
                    );
                }
            }
        }
        "shell" => String::from_utf8_lossy(&session.shell(&arg).await?).into_owned(),
        "serial" => session.serial_shell(&arg).await?,
        _ => bail!("未知诊断操作"),
    })
}
