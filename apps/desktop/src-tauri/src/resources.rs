use emulator::{
    Session,
    install::{Failure, ResourceKind},
};
use serde::Deserialize;
use serde_json::{Value, to_value};
use std::path::PathBuf;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Artifact {
    App,
    Face,
    Module,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ResourceRequest {
    Apps {
        id: Option<String>,
    },
    Registered,
    Launch {
        id: String,
        page: Option<String>,
    },
    Restart {
        id: String,
        page: Option<String>,
    },
    Stop {
        id: String,
    },
    Events,
    Uninstall {
        id: String,
    },
    Data {
        id: String,
    },
    Export {
        id: String,
        path: PathBuf,
    },
    Import {
        id: String,
        path: PathBuf,
    },
    Clear {
        id: String,
    },
    Faces,
    Preview {
        id: String,
    },
    SetFace {
        id: String,
    },
    RemoveFace {
        id: String,
    },
    Modules,
    Status,
    Environment,
    Supervisor,
    Enable {
        id: String,
        enabled: bool,
    },
    Activate {
        id: String,
    },
    SwitchGeneration {
        id: String,
    },
    Cancel {
        id: String,
    },
    RemoveModule {
        id: String,
    },
    Install {
        progress: tauri::ipc::JavaScriptChannelId,
        kind: Artifact,
        path: PathBuf,
        compare: bool,
    },
}

#[tauri::command]
pub async fn resource_action(
    webview: tauri::Webview,
    token: String,
    request: ResourceRequest,
) -> Result<Value, String> {
    let session = crate::session(&token)?;
    request.run(&session, webview).await.map_err(|error| {
        let mut message = format!("{error:#}");
        if let Some(failure) = error.downcast_ref::<Failure>()
            && let Some(receipt) = &failure.receipt
        {
            message.push_str(&format!("\n设备回执 {receipt:?}"));
        }
        message
    })
}

impl ResourceRequest {
    async fn run(self, s: &Session, webview: tauri::Webview) -> anyhow::Result<Value> {
        use ResourceRequest::*;
        Ok(match self {
            Apps { id } => to_value(s.quickapps(id.as_deref()).await?)?,
            Registered => to_value(s.registered_apps().await?)?,
            Launch { id, page } => to_value(s.launch_app(&id, page.as_deref()).await?)?,
            Restart { id, page } => to_value(s.restart_app(&id, page.as_deref()).await?)?,
            Stop { id } => to_value(s.stop_app(&id).await?)?,
            Events => to_value(s.enable_app_events().await?)?,
            Uninstall { id } => to_value(s.uninstall_app(&id).await?)?,
            Data { id } => to_value(s.app_data(&id).await?)?,
            Export { id, path } => {
                let file = crate::files::SaveTarget::new(path)?;
                let transfer = s.export_app_data(&id, &file.path()).await?;
                file.finish()?;
                to_value(transfer)?
            }
            Import { id, path } => to_value(s.import_app_data(&id, &path).await?)?,
            Clear { id } => to_value(s.clear_app_data(&id).await?)?,
            Faces => to_value(s.watchfaces().await?)?,
            Preview { id } => Value::String(crate::preview::load(s, &id).await?),
            SetFace { id } => to_value(s.set_watchface(&id).await?)?,
            RemoveFace { id } => to_value(s.uninstall_watchface(&id).await?)?,
            Modules => to_value(s.canopus_modules().await?)?,
            Status => to_value(s.canopus_status().await?)?,
            Environment => to_value(s.canopus_environment().await?)?,
            Supervisor => to_value(s.canopus_info().await?)?,
            Enable { id, enabled } => to_value(s.set_module_enabled(&id, enabled).await?)?,
            Activate { id } => to_value(s.activate_module(&id).await?)?,
            SwitchGeneration { id } => to_value(s.switch_module_generation(&id).await?)?,
            Cancel { id } => to_value(s.cancel_pending_module(&id).await?)?,
            RemoveModule { id } => to_value(s.remove_module(&id).await?)?,
            Install {
                progress,
                kind,
                path,
                compare,
            } => {
                let kind = match kind {
                    Artifact::App => ResourceKind::QuickApp,
                    Artifact::Face => ResourceKind::Watchface,
                    Artifact::Module => ResourceKind::Canopus,
                };
                let progress = progress.channel_on(webview);
                to_value(
                    s.install_resource_with_progress(kind, &path, compare, move |n| {
                        let _ = progress.send(n);
                    })
                    .await?,
                )?
            }
        })
    }
}
