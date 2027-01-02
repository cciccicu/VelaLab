use crate::{device, host, message, reload_host};
use serde_json::Value;
use std::path::PathBuf;
use velalab_device_io::offline::DataRequest;

async fn disk<T: Send + 'static>(
    job: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(job)
        .await
        .map_err(message)?
        .map_err(message)
}

#[tauri::command]
pub async fn clone_device(
    instance: String,
    destination: String,
    name: String,
) -> Result<(), String> {
    let source = device(&instance)?;
    disk(move || {
        source.offline()?.clone_to(&destination, Some(name))?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn reset_device(
    instance: String,
    ota: Option<std::path::PathBuf>,
) -> Result<Option<String>, String> {
    let source = device(&instance)?;
    disk(move || {
        Ok(source
            .offline()?
            .factory_reset(ota.as_deref())?
            .cleanup_error
            .map(message))
    })
    .await
}

#[tauri::command]
pub async fn firmware_cache() -> Result<Value, String> {
    disk(|| Ok(serde_json::to_value(host().firmware_cache()?)?)).await
}

#[tauri::command]
pub async fn remove_firmware(board: String, version: String) -> Result<Value, String> {
    disk(move || {
        Ok(serde_json::to_value(
            host().remove_cached_firmware(&board, &version)?,
        )?)
    })
    .await
}

#[tauri::command]
pub async fn offline_files(
    instance: String,
    path: String,
    request: DataRequest,
) -> Result<Value, String> {
    let source = device(&instance)?;
    disk(move || request.run(&source, &path)).await
}

#[tauri::command]
pub async fn data_dir_status() -> Result<Value, String> {
    disk(|| Ok(serde_json::to_value(velalab_paths::home_status()?)?)).await
}

#[tauri::command]
pub async fn check_update(force: bool) -> Result<Value, String> {
    let status = emulator::update::check(force).await.map_err(message)?;
    serde_json::to_value(status).map_err(message)
}

#[tauri::command]
pub async fn move_data_dir(
    destination: Option<String>,
    migrate: bool,
) -> Result<Value, String> {
    if migrate {
        let mut running: Vec<String> = disk(|| {
            Ok(host()
                .devices()?
                .into_iter()
                .filter_map(|item| item.ok())
                .filter(|info| info.pid.is_some())
                .map(|info| info.instance)
                .collect())
        })
        .await?;
        if official::SUPPORTED_HOST {
            let official_running: Vec<String> = official::list()
                .await
                .map_err(message)?
                .into_iter()
                .filter_map(|entry| entry.result.ok())
                .filter(|(_, status)| status.pid.is_some())
                .map(|(device, _)| device.instance())
                .collect();
            running.extend(official_running);
        }
        if !running.is_empty() {
            return Err(format!(
                "请先停止运行中的模拟器实例再迁移数据目录：{}",
                running.join(", ")
            ));
        }
    }

    // Stop active UI status polling / handles before renaming or removing files.
    crate::live::close_and_wait().await;

    disk(move || {
        let target = match destination {
            Some(path) => PathBuf::from(path),
            None => velalab_paths::default_home()?,
        };
        let report = velalab_paths::move_home(&target, migrate)?;
        reload_host()?;
        Ok(serde_json::to_value(report)?)
    })
    .await
}
