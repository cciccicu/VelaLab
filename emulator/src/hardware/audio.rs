//! Interleaved little-endian PCM. The device selects the actual stream format.
use super::io::Operation;
use crate::{ErrorCode, Session};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};

pub struct Audio<'a>(&'a Session);

impl Session {
    pub fn audio(&self) -> Audio<'_> {
        Audio(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub enum PlaybackPort {
    InternalDac,
    SpeakerI2s,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct PcmFormat {
    #[serde(rename = "rate")]
    pub sample_rate_hz: u32,
    pub channels: u8,
    /// 16-bit samples use two bytes, 24- and 32-bit samples use four.
    pub bits: u8,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Stream {
    #[serde(flatten)]
    pub format: Option<PcmFormat>,
    pub active: bool,
    pub starts: u64,
    pub stops: u64,
    pub samples: u64,
    pub frames: u64,
    pub stream_frames: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct InputQueue {
    #[serde(flatten)]
    pub format: Option<PcmFormat>,
    pub frames: u64,
    pub free_bytes: u32,
    pub mismatch: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Microphone {
    #[serde(flatten)]
    pub stream: Stream,
    pub queue: InputQueue,
    pub submitted: u64,
    pub consumed: u64,
    pub discarded: u64,
    pub silence: u64,
    pub in_flight: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Output {
    #[serde(flatten)]
    pub stream: Stream,
    pub capture: bool,
    pub epoch: u64,
    pub first: u64,
    pub next: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct AudioStatus {
    #[serde(default)]
    pub boot_generation: u64,
    pub microphone: Microphone,
    #[serde(rename = "playback")]
    pub internal_dac: Output,
    pub speaker: Option<Output>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct AudioCursor {
    session: String,
    port: PlaybackPort,
    boot_generation: u64,
    epoch: u64,
    pub frame: u64,
}

#[derive(Debug, Serialize)]
pub struct Playback {
    pub format: Option<PcmFormat>,
    pub pcm: Vec<u8>,
    pub first: AudioCursor,
    pub next: AudioCursor,
    pub lost_frames: u64,
}

#[derive(Deserialize)]
struct Window {
    #[serde(flatten)]
    format: Option<PcmFormat>,
    frame_bytes: Option<u32>,
    pcm: String,
    epoch: u64,
    first: u64,
    next: u64,
}

impl Audio<'_> {
    pub async fn status(&self) -> Result<AudioStatus> {
        let (generation, mut status) = self.0.peripheral::<AudioStatus>(Operation::Audio).await?;
        status.boot_generation = generation;
        Ok(status)
    }

    /// The entire buffer must fit. Acceptance does not imply consumption.
    pub async fn feed_microphone(&self, format: PcmFormat, pcm: &[u8]) -> Result<()> {
        ensure!(
            (8000..=384000).contains(&format.sample_rate_hz)
                && (1..=8).contains(&format.channels)
                && matches!(format.bits, 16 | 24 | 32),
            ErrorCode::InvalidArgument
                .with_message("麦克风 PCM 需 8000–384000 Hz、1–8 声道，位深为 16、24 或 32")
        );
        let frame = usize::from(format.channels) * if format.bits == 16 { 2 } else { 4 };
        ensure!(
            (1..=256 * 1024).contains(&pcm.len()) && pcm.len().is_multiple_of(frame),
            ErrorCode::InvalidArgument.with_message(format!(
                "请输入完整的 PCM 帧，每帧 {frame} 字节，单次最多 256 KiB"
            ))
        );
        self.0
            .update_peripheral(Operation::Microphone {
                format,
                pcm: STANDARD.encode(pcm),
            })
            .await
    }

    /// A frame already partially transferred to the device finishes normally.
    pub async fn clear_microphone(&self) -> Result<()> {
        self.0.update_peripheral(Operation::ClearMicrophone).await
    }

    /// Enabling starts a fresh capture. Disabling retains its final window.
    pub async fn set_capture(&self, port: PlaybackPort, enabled: bool) -> Result<()> {
        self.0
            .update_peripheral(Operation::Capture(port, enabled))
            .await
    }

    /// Non-consuming read. None returns the retained window. A stale cursor
    /// from this window reports lost frames. Other windows require a new read.
    pub async fn playback_since(
        &self,
        port: PlaybackPort,
        cursor: Option<&AudioCursor>,
    ) -> Result<Playback> {
        let session = self.0.id();
        if let Some(c) = cursor {
            ensure!(
                c.session == session && c.port == port,
                ErrorCode::SessionChanged.with_message("音频游标属于其他运行或输出端口")
            );
        }
        let (boot_generation, w) = self
            .0
            .peripheral::<Window>(Operation::Playback(port))
            .await?;
        if let Some(c) = cursor {
            ensure!(
                c.boot_generation == boot_generation && c.epoch == w.epoch,
                ErrorCode::SessionChanged.with_message("设备已复位或音频捕获窗口已改变")
            );
            ensure!(
                c.frame <= w.next,
                ErrorCode::InvalidArgument.with_message("音频游标超过最新帧")
            );
        }
        let position = |frame| AudioCursor {
            session: session.to_owned(),
            port,
            boot_generation,
            epoch: w.epoch,
            frame,
        };
        let requested = cursor.map_or(w.first, |c| c.frame);
        let start = requested.max(w.first);
        let data = STANDARD.decode(w.pcm).context("PCM 输出编码无效")?;
        let width = u64::from(w.frame_bytes.unwrap_or(0));
        ensure!(
            w.first <= w.next
                && (w.first == w.next || width != 0 && w.format.is_some())
                && (w.next - w.first).checked_mul(width) == Some(data.len() as u64),
            "PCM 输出窗口长度无效"
        );
        let skip = ((start - w.first) * width) as usize;
        let pcm = if skip == 0 {
            data
        } else {
            data[skip..].to_vec()
        };
        Ok(Playback {
            format: w.format,
            pcm,
            first: position(start),
            next: position(w.next),
            lost_frames: w.first.saturating_sub(requested),
        })
    }
}
