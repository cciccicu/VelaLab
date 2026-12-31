//! Each view requests only its own data, for the session selected by the client.
use anyhow::{Result, bail};
use emulator::{Session, install::InstallStatus};
use serde::Deserialize;
use serde_json::{Value, from_value, json, to_value};
use velalab_project::ProjectKind;

#[derive(Deserialize)]
struct Resource {
    kind: ProjectKind,
    resource: String,
}

pub async fn handle(session: &Session, method: &str, params: Value) -> Result<Value> {
    Ok(match method {
        "device/inspect/widgets" => {
            let after = params["after"].as_str();
            // The extension cancels this long poll on pause, view hide or session change.
            to_value(
                session
                    .wait_for_widgets(params["text"].as_str(), after)
                    .await?,
            )?
        }
        "device/inspect/apps" => to_value(session.quickapps(None).await?)?,
        "device/inspect/faces" => to_value(session.watchfaces().await?)?,
        "device/inspect/modules" => to_value(session.canopus_modules().await?)?,
        "device/inspect/stop" => {
            let package: String = from_value(params["resource"].clone())?;
            to_value(session.stop_app(&package).await?)?
        }
        "device/inspect/uninstall" => {
            let Resource { kind, resource } = from_value(params)?;
            match kind {
                ProjectKind::QuickApp => session.uninstall_app(&resource).await?,
                ProjectKind::Watchface => session.uninstall_watchface(&resource).await?,
                ProjectKind::Canopus => {
                    let reply = session.remove_module(&resource).await?;
                    return Ok(json!({
                        "status": InstallStatus::from_ack(reply.confirmed),
                        "rebootRequired": reply.reboot_required,
                        "details": reply
                    }));
                }
            }
            json!({"status": "confirmed", "rebootRequired": null})
        }
        _ => bail!("未知设备检查请求 {method}"),
    })
}
