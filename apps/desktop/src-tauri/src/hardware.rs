use crate::{message, session};
use emulator::hardware::{
    DisplayStatus, HapticStatus, Peripherals, audio::AudioStatus, optical::OpticalStatus,
};
use emulator::{HardwareInput, HardwareReading};
use serde::{Deserialize, Serialize};
use velalab_device_io::audio::{self, Port};

#[tauri::command]
pub async fn hardware_read(token: String) -> Result<Vec<HardwareReading>, String> {
    session(&token)?.hardware().await.map_err(message)
}

#[tauri::command]
pub async fn hardware_write(token: String, input: HardwareInput) -> Result<(), String> {
    session(&token)?.set_hardware(input).await.map_err(message)
}

#[tauri::command]
pub async fn crown_raw(token: String, counts: i16) -> Result<(), String> {
    session(&token)?
        .raw_xring_crown(counts)
        .await
        .map_err(message)
}

#[tauri::command]
pub async fn hardware_peripherals(token: String) -> Result<Peripherals, String> {
    session(&token)?.peripherals().await.map_err(message)
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum PeripheralStatus {
    Display(DisplayStatus),
    Haptic(HapticStatus),
    Optical(OpticalStatus),
    Audio(AudioStatus),
}

#[tauri::command]
pub async fn hardware_status(token: String, source: String) -> Result<PeripheralStatus, String> {
    let s = session(&token)?;
    match source.as_str() {
        "display" => s.display_status().await.map(PeripheralStatus::Display),
        "haptic" => s.haptic_status().await.map(PeripheralStatus::Haptic),
        "optical" => s.optical().status().await.map(PeripheralStatus::Optical),
        "audio" => s.audio().status().await.map(PeripheralStatus::Audio),
        _ => return Err("未知外设".into()),
    }
    .map_err(message)
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum OpticalInput {
    Signal { rate: u32, samples: Vec<u32> },
    Enqueue { words: Vec<u32> },
    Clear,
}

#[tauri::command]
pub async fn hardware_optical(token: String, input: OpticalInput) -> Result<(), String> {
    let s = session(&token)?;
    let optical = s.optical();
    match input {
        OpticalInput::Signal { rate, samples } => optical.set_signal(rate, &samples).await,
        OpticalInput::Enqueue { words } => optical.enqueue_samples(&words).await,
        OpticalInput::Clear => optical.clear_signal().await,
    }
    .map_err(message)
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum AudioAction {
    Feed,
    Clear,
    Capture { port: Port, enabled: bool },
    Export { port: Port },
}

#[tauri::command]
pub async fn hardware_audio(
    window: tauri::Window,
    token: String,
    input: AudioAction,
) -> Result<String, String> {
    let wav_dialog = || {
        rfd::AsyncFileDialog::new()
            .set_parent(&window)
            .add_filter("整数 PCM 音频", &["wav"])
    };
    match input {
        AudioAction::Feed => {
            let Some(file) = wav_dialog().set_title("选择麦克风输入").pick_file().await
            else {
                return Ok(String::new());
            };
            let (format, pcm) =
                tauri::async_runtime::spawn_blocking(move || audio::load(file.path(), None))
                    .await
                    .map_err(message)?
                    .map_err(message)?;
            // Recheck the binding after the file dialog and decoding.
            session(&token)?
                .audio()
                .feed_microphone(format, &pcm)
                .await
                .map_err(message)?;
            Ok(format!(
                "麦克风已入队 · {} Hz · {} 声道 · {} 位 · {} 字节",
                format.sample_rate_hz,
                format.channels,
                format.bits,
                pcm.len()
            ))
        }
        AudioAction::Clear => {
            session(&token)?
                .audio()
                .clear_microphone()
                .await
                .map_err(message)?;
            Ok("已清空待录入的音频，已开始传输的帧将继续传完".into())
        }
        AudioAction::Capture { port, enabled } => {
            session(&token)?
                .audio()
                .set_capture(port.into(), enabled)
                .await
                .map_err(message)?;
            Ok(if enabled {
                "已开启捕获"
            } else {
                "已停止捕获，保留当前窗口"
            }
            .into())
        }
        AudioAction::Export { port } => {
            // Keep the exact window selected by the user while the dialog is open.
            let block = session(&token)?
                .audio()
                .playback_since(port.into(), None)
                .await
                .map_err(message)?;
            let format = block
                .format
                .filter(|_| !block.pcm.is_empty())
                .ok_or("当前捕获窗口没有可导出的音频帧")?;
            let name = format!(
                "{}-{}.wav",
                match port {
                    Port::InternalDac => "dac",
                    Port::SpeakerI2s => "speaker",
                },
                chrono::Local::now().format("%Y%m%d-%H%M%S")
            );
            let Some(file) = wav_dialog()
                .set_title("另存为 WAV 文件")
                .set_file_name(name)
                .save_file()
                .await
            else {
                return Ok(String::new());
            };
            let mut path = file.path().to_owned();
            if path.extension().is_none() {
                path.set_extension("wav");
                if path.try_exists().map_err(message)? {
                    return Err("同名 WAV 文件已存在，请在另存为窗口选中它并确认替换".into());
                }
            }
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"))
            {
                return Err("请使用 .wav 扩展名".into());
            }
            let receipt = format!(
                "已保存 {} 帧 · {} Hz · {} 声道 · {} 位 · {}",
                block.next.frame - block.first.frame,
                format.sample_rate_hz,
                format.channels,
                format.bits,
                path.display()
            );
            tauri::async_runtime::spawn_blocking(move || {
                let file = crate::files::SaveTarget::new(path)?;
                audio::export(&file.path(), Some(format), &block.pcm)?;
                file.finish()
            })
            .await
            .map_err(message)?
            .map_err(message)?;
            Ok(receipt)
        }
    }
}
