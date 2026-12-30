use anyhow::{Context, Result, bail, ensure};
use emulator::{Session, parse_time};
use serde::Deserialize;
use serde_json::{Value, from_value, json};
use std::path::PathBuf;
use tokio::task::spawn_blocking;
use velalab_device_io::audio::{self, Port};

#[derive(Deserialize)]
struct Signal {
    rate: u32,
    samples: Vec<u32>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
enum Audio {
    Feed { path: PathBuf },
    Clear,
    Capture { port: Port, enabled: bool },
    Export { port: Port, path: PathBuf },
}

async fn audio_action(session: &Session, action: Audio) -> Result<()> {
    let device = session.audio();
    match action {
        Audio::Feed { path } => {
            let (format, pcm) = spawn_blocking(move || audio::load(&path, None)).await??;
            device.feed_microphone(format, &pcm).await
        }
        Audio::Clear => device.clear_microphone().await,
        Audio::Capture { port, enabled } => device.set_capture(port.into(), enabled).await,
        Audio::Export { port, path } => {
            ensure!(
                path.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("wav")),
                "请使用 .wav 扩展名"
            );
            let block = device.playback_since(port.into(), None).await?;
            spawn_blocking(move || audio::export(&path, block.format, &block.pcm)).await?
        }
    }
}

async fn readings(session: &Session) -> Result<Value> {
    let mut result = json!({ "readings": session.hardware().await? });
    // A failed peripheral probe does not invalidate independent sensor readings.
    let mut issues = vec![];
    match session.peripherals().await {
        Err(e) => issues.push(format!("外设不可用 · {e:#}")),
        Ok(devices) => {
            if devices.optical.is_some() {
                match session.optical().status().await {
                    Ok(s) => {
                        result["optical"] = json!({
                            "enabled": s.enabled, "rate": s.signal_rate_hz, "count": s.signal_samples,
                        })
                    }
                    Err(e) => issues.push(format!("光学采样不可用 · {e:#}")),
                }
            }
            if devices.audio {
                match session.audio().status().await {
                    Ok(s) => result["audio"] = json!(s),
                    Err(e) => issues.push(format!("音频不可用 · {e:#}")),
                }
            }
        }
    }
    result["issues"] = json!(issues);
    Ok(result)
}

pub async fn handle(session: &Session, method: &str, mut params: Value) -> Result<Value> {
    match method {
        "device/hardware/read" => return readings(session).await,
        "device/hardware/audio" => {
            audio_action(session, from_value(params["input"].take())?).await?
        }
        "device/hardware/set" => {
            session
                .set_hardware(from_value(params["input"].take())?)
                .await?
        }
        "device/hardware/optical" => {
            let signal: Option<Signal> = from_value(params["signal"].take())?;
            let optical = session.optical();
            match signal {
                Some(s) => optical.set_signal(s.rate, &s.samples).await?,
                None => optical.clear_signal().await?,
            }
        }
        "device/hardware/time" => {
            let time = parse_time(params["time"].as_str().context("请指定校时时间")?)?;
            return Ok(json!(session.set_time(time, None).await?));
        }
        _ => bail!("未知硬件操作 {method}"),
    }
    Ok(Value::Null)
}
