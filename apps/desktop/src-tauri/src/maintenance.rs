use crate::{HOST, device, message};
use serde_json::Value;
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
    disk(|| Ok(serde_json::to_value(HOST.get().unwrap().firmware_cache()?)?)).await
}

#[tauri::command]
pub async fn remove_firmware(board: String, version: String) -> Result<Value, String> {
    disk(move || {
        Ok(serde_json::to_value(
            HOST.get()
                .unwrap()
                .remove_cached_firmware(&board, &version)?,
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
