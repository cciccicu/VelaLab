use crate::{DeviceAction, Server};
use anyhow::{Result, ensure};
use emulator::{
    ErrorCode,
    hardware::audio::{AudioCursor, Microphone, Output, PcmFormat},
};
use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};
use velalab_device_io::audio::{self, Port};

#[derive(Serialize, JsonSchema)]
pub(super) struct Status {
    boot_generation: u64,
    microphone: Microphone,
    internal_dac: Output,
    speaker_i2s: Option<Output>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Raw {
    rate: u32,
    channels: u8,
    bits: u8,
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Audio {
    Status {},
    /// WAV 自带格式。原始 PCM 必须传 format，rate 为 Hz。
    Feed {
        local: PathBuf,
        format: Option<Raw>,
    },
    /// 清空麦克风输入队列。
    Clear {},
    /// 每次启用都会清除该端口上次捕获的数据。关闭后仍可导出。
    Capture {
        port: Port,
        enabled: bool,
    },
    /// 保存到新文件。.wav 导出 WAV，其他后缀导出原始 PCM。续读时原样传回同一窗口的 next。
    Export {
        port: Port,
        local: PathBuf,
        cursor: Option<AudioCursor>,
    },
}

fn absolute(path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute(),
        ErrorCode::InvalidArgument.with_message("local 应为 MCP 服务端的绝对路径")
    );
    Ok(())
}

#[tool_router(router = audio_tools, vis = "pub(super)")]
impl Server {
    /// 查看音频状态、向麦克风投送文件、捕获和导出播放数据。local 为服务端绝对路径。feed 仅入队，clear 清空待录音数据。开启 capture 会替换该端口上次捕获。
    #[tool(annotations(destructive_hint = true))]
    async fn device_audio(&self, Parameters(p): Parameters<DeviceAction<Audio>>) -> CallToolResult {
        self.on_session(&p.instance, |session| async move {
            let audio = session.audio();
            Ok(match p.action {
                Audio::Status {} => {
                    let status = audio.status().await?;
                    json!({"audio":Status {
                        boot_generation:status.boot_generation,
                        microphone:status.microphone,
                        internal_dac:status.internal_dac,
                        speaker_i2s:status.speaker,
                    }})
                }
                Audio::Feed { local, format } => {
                    absolute(&local)?;
                    let raw = format.map(|f| PcmFormat {
                        sample_rate_hz: f.rate,
                        channels: f.channels,
                        bits: f.bits,
                    });
                    let (fmt, pcm) =
                        tokio::task::spawn_blocking(move || audio::load(&local, raw)).await??;
                    audio.feed_microphone(fmt, &pcm).await?;
                    json!({"queued_bytes":pcm.len(),"format":fmt})
                }
                Audio::Clear {} => {
                    audio.clear_microphone().await?;
                    json!({"cleared":true})
                }
                Audio::Capture { port, enabled } => {
                    audio.set_capture(port.into(), enabled).await?;
                    json!({"port":port, "capture":enabled})
                }
                Audio::Export {
                    port,
                    local,
                    cursor,
                } => {
                    absolute(&local)?;
                    let data = audio.playback_since(port.into(), cursor.as_ref()).await?;
                    tokio::task::spawn_blocking(move || {
                        audio::export(&local, data.format, &data.pcm)?;
                        Ok::<_, anyhow::Error>(
                            json!({"port":port,"local":local,"pcm_bytes":data.pcm.len(),"format":data.format,
                            "first":data.first,"next":data.next,"lost_frames":data.lost_frames}),
                        )
                    })
                    .await??
                }
            })
        })
        .await
    }
}
