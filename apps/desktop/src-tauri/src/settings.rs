use crate::{device, message, session};
use emulator::{
    HourCycle,
    guest::GuestPreferences,
    settings::{Catalog, Commit, SettingKey, SettingReading},
};
use serde::Serialize;
use velalab_device_io::settings::{Key, Value};

#[tauri::command]
pub async fn settings_catalog(instance: String) -> Result<Catalog, String> {
    device(&instance)?.settings_catalog().map_err(message)
}

#[derive(Serialize)]
pub struct Reading {
    live: Result<Option<Value>, String>,
    published: Result<Option<Value>, String>,
}

impl From<SettingReading> for Reading {
    fn from(r: SettingReading) -> Self {
        Self {
            live: r.live.map(|v| v.map(Value::from)).map_err(message),
            published: r.published.map(|v| v.map(Value::from)).map_err(message),
        }
    }
}

#[tauri::command]
pub async fn read_setting(token: String, key: SettingKey) -> Result<Reading, String> {
    session(&token)?
        .settings()
        .read(key)
        .await
        .map(Reading::from)
        .map_err(message)
}

#[derive(Serialize)]
pub struct Saved {
    reading: Reading,
    commit: Option<Commit>,
}

#[derive(Serialize)]
pub struct WriteError {
    message: String,
    last: Option<Reading>,
}

impl From<String> for WriteError {
    fn from(message: String) -> Self {
        Self {
            message,
            last: None,
        }
    }
}

#[tauri::command]
pub async fn write_setting(
    token: String,
    key: SettingKey,
    value: Value,
) -> Result<Saved, WriteError> {
    let requested = Key::from(key).setting(value).map_err(message)?;
    let (reading, commit) = session(&token)?
        .settings()
        .write_and_save(requested)
        .await
        .map_err(|e| WriteError {
            message: message(&e),
            last: e
                .downcast_ref::<emulator::settings::PublicationError>()
                .map(|e| Reading::from(e.last.clone())),
        })?;
    Ok(Saved {
        reading: reading.into(),
        commit,
    })
}

#[derive(Serialize)]
pub struct SystemInfo {
    preferences: Result<GuestPreferences, String>,
    cycle: Result<Option<u8>, String>,
}

#[tauri::command]
pub async fn system_info(token: String) -> Result<SystemInfo, String> {
    let s = session(&token)?;
    Ok(SystemInfo {
        preferences: s
            .diagnostics()
            .await
            .map(|d| d.preferences)
            .map_err(message),
        cycle: s
            .hour_cycle()
            .await
            .map(|c| c.map(u8::from))
            .map_err(message),
    })
}

#[tauri::command]
pub async fn device_time(
    token: String,
    value: Option<String>,
    cycle: Option<u8>,
) -> Result<String, String> {
    let time = match value {
        Some(text) => emulator::parse_time(&text).map_err(message)?,
        None => chrono::Local::now().fixed_offset(),
    };
    let cycle = cycle
        .map(HourCycle::try_from)
        .transpose()
        .map_err(message)?;
    session(&token)?
        .set_time(time, cycle)
        .await
        .map_err(message)
}
