use crate::{device, message, session};
use emulator::{LogSource, Logs, guest::GuestLogCursor};
use serde_json::{Value, json};

#[tauri::command]
pub async fn read_log(
    instance: String,
    token: String,
    source: LogSource,
    cursor: Option<GuestLogCursor>,
) -> Result<Value, String> {
    let batch = if token.is_empty() {
        device(&instance)?.read_log(source, 500, false, None).await
    } else {
        session(&token)?
            .read_log(source, 500, false, cursor.as_ref())
            .await
    }
    .map_err(message)?;
    let mut reply = serde_json::to_value(&batch).map_err(message)?;
    for (index, entry) in batch.entries.iter().enumerate() {
        reply["entries"][index]["error"] = json!(entry.is_error());
    }
    Ok(reply)
}

#[tauri::command]
pub async fn host_logs(instance: String) -> Result<Logs, String> {
    device(&instance)?.logs(500).map_err(message)
}

#[tauri::command]
pub async fn export_log(window: tauri::Window, text: String) -> Result<Option<String>, String> {
    let file = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .add_filter("日志文件", &["log", "txt"])
        .set_file_name("velalab.log")
        .save_file()
        .await;
    let Some(file) = file else { return Ok(None) };
    std::fs::write(file.path(), text).map_err(message)?;
    Ok(Some(file.path().display().to_string()))
}
