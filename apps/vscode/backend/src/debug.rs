use anyhow::{Result, bail};
use emulator::{Device, OverviewOptions, Session, settings::SettingKey};
use serde_json::{Value, from_value, json, to_value};
use velalab_device_io::settings::{Key, Value as Setting};

// Overview and saved faults remain useful even after a shutdown.
pub async fn overview(device: &Device, params: &Value) -> Result<Value> {
    Ok(match params["section"].as_str() {
        Some("overview") => to_value(device.overview(OverviewOptions::default()).await?)?,
        Some("faults") => to_value(device.faults().await?)?,
        _ => bail!("未知设备报告"),
    })
}

pub async fn live(s: &Session, params: &Value) -> Result<Value> {
    Ok(match params["section"].as_str() {
        Some("system") => to_value(s.diagnostics().await?)?,
        Some("tasks") => to_value(s.tasks().await?)?,
        Some("storage") => to_value(
            s.storage(params["path"].as_str().unwrap_or("/data"))
                .await?,
        )?,
        Some("hardware") => to_value(s.raw_hardware().await?)?,
        Some("guest") => to_value(s.guest_info(probe_marker()).await?)?,
        _ => bail!("未知诊断项目"),
    })
}

fn probe_marker() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos()
}

pub async fn settings(s: &Session, params: &Value) -> Result<Value> {
    let key: SettingKey = from_value(params["key"].clone())?;
    let settings = s.settings();
    let (reading, commit) = match params.get("value") {
        Some(value) => {
            let requested = Key::from(key).setting(from_value(value.clone())?)?;
            settings.write_and_save(requested).await?
        }
        None => (settings.read(key).await?, None),
    };
    let mut reply = reading_value(reading);
    reply["commit"] = json!(commit);
    Ok(reply)
}

pub fn reading_value(reading: emulator::settings::SettingReading) -> Value {
    json!({
        "live": reading.live.map(|v| v.map(Setting::from)).map_err(|e| e.to_string()),
        "published": reading.published.map(|v| v.map(Setting::from)).map_err(|e| e.to_string()),
    })
}
