//! Host WAV files use packed 24-bit PCM. Device PCM uses 32-bit slots for 24-bit samples.
use anyhow::{Context, Result, ensure};
use emulator::{
    ErrorCode,
    hardware::audio::{PcmFormat, PlaybackPort},
};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use serde::Deserialize;
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
};

#[derive(Clone, Copy, clap::ValueEnum, Deserialize, serde::Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Port {
    InternalDac,
    SpeakerI2s,
}

impl From<Port> for PlaybackPort {
    fn from(port: Port) -> Self {
        match port {
            Port::InternalDac => Self::InternalDac,
            Port::SpeakerI2s => Self::SpeakerI2s,
        }
    }
}

fn wav(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"))
}

pub fn load(path: &Path, raw: Option<PcmFormat>) -> Result<(PcmFormat, Vec<u8>)> {
    if !wav(path) {
        let format = raw.ok_or_else(|| {
            ErrorCode::InvalidArgument.with_message("原始 PCM 需指定采样率、声道数和位深")
        })?;
        return Ok((format, std::fs::read(path)?));
    }
    ensure!(
        raw.is_none(),
        ErrorCode::InvalidArgument.with_message("WAV 文件已包含采样格式，请省略原始 PCM 参数")
    );
    let mut reader =
        WavReader::open(path).with_context(|| format!("读取 WAV 文件 {}", path.display()))?;
    let spec = reader.spec();
    ensure!(
        spec.sample_format == SampleFormat::Int && matches!(spec.bits_per_sample, 16 | 24 | 32),
        ErrorCode::InvalidArgument.with_message("只接受 16、24 或 32 位整数 PCM WAV")
    );
    let format = PcmFormat {
        sample_rate_hz: spec.sample_rate,
        channels: spec.channels.try_into()?,
        bits: spec.bits_per_sample as u8,
    };
    let width = if format.bits == 16 { 2 } else { 4 };
    let mut pcm = Vec::new();
    for sample in reader.samples::<i32>() {
        pcm.extend_from_slice(&sample?.to_le_bytes()[..width]);
    }
    Ok((format, pcm))
}

pub fn export(path: &Path, format: Option<PcmFormat>, pcm: &[u8]) -> Result<()> {
    let format = format
        .filter(|_| !pcm.is_empty())
        .context("当前捕获窗口没有可导出的音频帧")?;
    let file =
        File::create_new(path).with_context(|| format!("新建音频文件 {}", path.display()))?;
    if !wav(path) {
        return Ok((&file).write_all(pcm)?);
    }
    let spec = WavSpec {
        sample_rate: format.sample_rate_hz,
        channels: format.channels.into(),
        bits_per_sample: format.bits.into(),
        sample_format: SampleFormat::Int,
    };
    let mut out = WavWriter::new(BufWriter::new(file), spec)?;
    if format.bits == 16 {
        for pair in pcm.chunks_exact(2) {
            out.write_sample(i16::from_le_bytes([pair[0], pair[1]]))?;
        }
    } else {
        for bytes in pcm.chunks_exact(4) {
            let sample = i32::from_le_bytes(bytes.try_into()?);
            out.write_sample(if format.bits == 24 {
                (sample << 8) >> 8
            } else {
                sample
            })?;
        }
    }
    Ok(out.finalize()?)
}
