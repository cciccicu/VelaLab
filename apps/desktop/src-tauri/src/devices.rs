use crate::{device, host, session};
use emulator::{
    Button, ConfigUpdate, DebugService, DevelopmentSetup, MODELS, Platform, SetupChange,
    StartOptions,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;

#[tauri::command]
pub async fn catalogue() -> Result<Value, String> {
    let mut issues = Vec::new();
    let mut items = Vec::new();
    for result in host().devices().map_err(crate::message)? {
        match result {
            Ok(info) => items.push(json!(info)),
            Err(e) => issues.push(format!("{} · {}", e.instance, e.error)),
        }
    }
    let mut models: Vec<_> = MODELS
        .iter()
        .map(|m| {
            json!({
                "id":m.board, "name":m.name, "variant":m.variant(), "experimental":m.experimental, "buttons":m.buttons,
                "crown":m.crown, "xring":m.platform==Platform::Xring,
                "radius":m.corner_radius, "screen":m.screen,
                "quickAppNotes":m.quick_app_notes(),
                "canopusVersions":m.canopus_support().versions,
                "localFirmwareOnly":m.requires_local_firmware(),
                "versions":m.versions.iter().map(|v|v.version).collect::<Vec<_>>()
            })
        })
        .collect();
    if official::SUPPORTED_HOST
        && let Err(error) = crate::sdk::append(&mut items, &mut models, &mut issues).await
    {
        issues.push(crate::message(error));
    }
    let mut args = std::env::args().skip(1);
    let initial = args
        .any(|arg| arg == "--instance")
        .then(|| args.next().unwrap_or_default());
    Ok(json!({
        "items": items, "models": models, "issues": issues, "initial": initial,
        "officialSupported": official::SUPPORTED_HOST,
    }))
}

#[derive(Deserialize)]
pub struct Settings {
    display_name: String,
    service: DebugService,
    language: Option<String>,
}

impl Settings {
    fn update(self) -> ConfigUpdate {
        ConfigUpdate {
            display_name: Some(self.display_name),
            debug_service: Some(self.service),
            development_setup: match (self.service, self.language) {
                (DebugService::Removed, _) => SetupChange::Clear,
                (DebugService::Disabled, _) => SetupChange::Keep,
                (_, Some(language)) => SetupChange::Set(DevelopmentSetup { language }),
                (_, None) => SetupChange::Clear,
            },
        }
    }
}

#[tauri::command]
pub async fn create_device(
    instance: String,
    model: String,
    version: String,
    ota: Option<String>,
    settings: Settings,
    progress: tauri::ipc::Channel<emulator::CreateProgress>,
) -> Result<(), String> {
    host()
        .create_with_progress(
            &model,
            Some(&version),
            &instance,
            ota.as_deref().map(Path::new),
            settings.update(),
            move |event| {
                let _ = progress.send(event);
            },
        )
        .await
        .map_err(crate::message)?;
    Ok(())
}

#[tauri::command]
pub async fn configure(
    instance: String,
    settings: Option<Settings>,
) -> Result<emulator::DeviceConfig, String> {
    let d = device(&instance)?;
    match settings {
        Some(c) => d.update_config(c.update()),
        None => d.config(),
    }
    .map_err(crate::message)
}

#[tauri::command]
pub async fn power(
    instance: String,
    action: String,
    battery_level: Option<u8>,
) -> Result<(), String> {
    if official::is_official(&instance) {
        return crate::sdk::power(&instance, &action)
            .await
            .map_err(crate::message);
    }
    let d = device(&instance)?;
    change_power(d, &action, battery_level)
        .await
        .map_err(crate::message)
}

async fn change_power(
    d: emulator::Device,
    action: &str,
    battery_level: Option<u8>,
) -> anyhow::Result<()> {
    let options = StartOptions {
        wait: false,
        wait_timeout: None,
        debug: true,
    };
    match action {
        "start" | "restart" => {
            let started = if action == "start" {
                d.start(options).await?
            } else {
                d.restart(false, options).await?
            };
            if let Some(level) = battery_level {
                // Write at QEMU readiness, before waiting for the GUI or the companion.
                let s = d.session()?;
                anyhow::ensure!(
                    Some(s.id()) == started.status.session.as_deref(),
                    "设备运行会话已改变"
                );
                s.set_hardware(emulator::HardwareInput::BatteryLevel(level))
                    .await?;
            }
            Ok(())
        }
        "stop" | "force" => d.stop(action == "force").await.map(|_| ()),
        "delete" => d.delete(),
        _ => anyhow::bail!("未知设备操作"),
    }
}

#[tauri::command]
pub async fn operate(
    window: tauri::Window,
    token: String,
    action: String,
    raw: bool,
    screenshot_dir: Option<String>,
    duration_ms: Option<u32>,
) -> Result<String, String> {
    if action == "capture" {
        let (name, png) = if let Some(s) = crate::live::sdk_session(&token) {
            (
                s.device.name.clone(),
                s.screenshot().await.map_err(crate::message)?,
            )
        } else {
            let s = session(&token)?.with_raw_screen(raw);
            (
                s.device().instance().to_owned(),
                s.frame()
                    .await
                    .map_err(crate::message)?
                    .png()
                    .map_err(crate::message)?,
            )
        };
        let name = format!(
            "{}-{}.png",
            name,
            chrono::Local::now().format("%Y%m%d-%H%M%S-%3f")
        );
        let path = match screenshot_dir {
            Some(dir) => Path::new(&dir).join(name),
            None => {
                let file = rfd::AsyncFileDialog::new()
                    .set_parent(&window)
                    .add_filter("PNG 图片", &["png"])
                    .set_file_name(name)
                    .save_file()
                    .await;
                let Some(file) = file else {
                    return Ok(String::new());
                };
                file.path().to_owned()
            }
        };
        std::fs::write(&path, png)
            .map_err(|e| format!("保存截图到 {} 失败 · {e}", path.display()))?;
        return Ok(path.display().to_string());
    }
    if let Some(s) = crate::live::sdk_session(&token) {
        match action.as_str() {
            "pause" | "resume" => s.set_paused(action == "pause").await.map(|_| ()),
            "home" => s
                .press(official::Key::HOME, duration_ms.unwrap_or(120))
                .await
                .map(|_| ()),
            _ => return Err("官方镜像不支持此操作".to_owned()),
        }
        .map_err(crate::message)?;
        return Ok(String::new());
    }
    let s = session(&token)?.with_raw_screen(raw);
    match action.as_str() {
        "pause" => {
            s.pause().await.map_err(crate::message)?;
        }
        "resume" => {
            s.resume().await.map_err(crate::message)?;
        }
        "wake" => {
            s.wake().await.map_err(crate::message)?;
        }
        "screen_off" => s.screen_off().await.map_err(crate::message)?,
        "keep_awake_on" | "keep_awake_off" => s
            .keep_awake(action == "keep_awake_on")
            .await
            .map_err(crate::message)?,
        "home" | "down" | "sport" => {
            let key = match action.as_str() {
                "home" => Button::Home,
                "down" => Button::Down,
                _ => Button::Sport,
            };
            s.button(key, duration_ms.unwrap_or(100))
                .await
                .map_err(crate::message)?;
        }
        _ => return Err("未知操作".into()),
    }
    Ok(String::new())
}

#[tauri::command]
pub async fn pick_folder(window: tauri::Window, title: Option<String>) -> Option<String> {
    let mut dialog = rfd::AsyncFileDialog::new().set_parent(&window);
    if let Some(title) = title {
        dialog = dialog.set_title(title);
    }
    dialog
        .pick_folder()
        .await
        .map(|file| file.path().display().to_string())
}

#[tauri::command]
pub async fn pick_file(
    window: tauri::Window,
    save: bool,
    name: Option<String>,
    resources: Option<Vec<String>>,
) -> Result<Option<String>, String> {
    let selected = tauri::async_runtime::spawn_blocking(move || {
        let dialog = rfd::FileDialog::new().set_parent(&window);
        if save {
            dialog.set_file_name(name.unwrap_or_default()).save_file()
        } else if let Some(extensions) = resources {
            dialog.add_filter("可安装资源", &extensions).pick_file()
        } else {
            dialog.pick_file()
        }
    })
    .await
    .map_err(crate::message)?;
    Ok(selected.map(|path| path.display().to_string()))
}
