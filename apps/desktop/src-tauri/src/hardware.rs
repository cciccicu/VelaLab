use crate::{message, session};
use emulator::{HardwareInput, HardwareReading};

#[tauri::command]
pub async fn hardware_read(token: String) -> Result<Vec<HardwareReading>, String> {
    session(&token)?.hardware().await.map_err(message)
}

#[tauri::command]
pub async fn hardware_write(token: String, input: HardwareInput) -> Result<(), String> {
    session(&token)?.set_hardware(input).await.map_err(message)
}

#[tauri::command]
pub async fn device_time(token: String, value: Option<String>) -> Result<String, String> {
    let time = match value {
        Some(text) => emulator::parse_time(&text).map_err(message)?,
        None => chrono::Local::now().fixed_offset(),
    };
    session(&token)?.set_time(time, None).await.map_err(message)
}

#[tauri::command]
pub async fn crown_raw(token: String, counts: i16) -> Result<(), String> {
    session(&token)?
        .raw_xring_crown(counts)
        .await
        .map_err(message)
}
