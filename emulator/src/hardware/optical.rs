//! Optical ADC inputs. Wear detection and health metrics remain firmware decisions.
use super::io::Operation;
use crate::{ErrorCode, Session};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub enum OpticalChip {
    Gh3020,
}

pub struct Optical<'a>(&'a Session);

impl Session {
    pub fn optical(&self) -> Optical<'_> {
        Optical(self)
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Channel {
    pub slot: u8,
    pub rx: u8,
    pub divider: u32,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct OpticalStatus {
    #[serde(default)]
    pub boot_generation: u64,
    pub chip: OpticalChip,
    pub enabled: bool,
    pub slots: u8,
    pub channels: Vec<Channel>,
    pub threshold: u32,
    pub pending: u32,
    pub words: u32,
    pub queued_bytes: u32,
    pub capacity_words: u32,
    pub discarded_bytes: u64,
    pub submitted: u64,
    pub read_bytes: u64,
    pub overruns: u64,
    #[serde(rename = "signal_rate")]
    pub signal_rate_hz: u32,
    pub signal_samples: u32,
}

impl Optical<'_> {
    pub async fn status(&self) -> Result<OpticalStatus> {
        let (generation, mut status) = self
            .0
            .peripheral::<OpticalStatus>(Operation::Optical)
            .await?;
        status.boot_generation = generation;
        Ok(status)
    }

    /// Submit tagged 32-bit conversion words for the current slot layout.
    pub async fn enqueue_samples(&self, words: &[u32]) -> Result<()> {
        ensure!(
            (1..=512).contains(&words.len()),
            ErrorCode::InvalidArgument.with_message("光学原始输入需要 1–512 个转换字")
        );
        self.0
            .update_peripheral(Operation::Samples(words.to_vec()))
            .await
    }

    /// Repeat unsigned 24-bit ADC counts. Hardware supplies slot and receiver tags.
    pub async fn set_signal(&self, rate_hz: u32, samples: &[u32]) -> Result<()> {
        ensure!(
            (1..=32000).contains(&rate_hz),
            ErrorCode::InvalidArgument.with_message("光学信号采样率需为 1–32000 Hz")
        );
        ensure!(
            (1..=4096).contains(&samples.len()) && samples.iter().all(|&s| s < 1 << 24),
            ErrorCode::InvalidArgument.with_message("光学循环输入需要 1–4096 个无符号 24 位采样值")
        );
        self.0
            .update_peripheral(Operation::Signal {
                rate: rate_hz,
                samples: samples.to_vec(),
            })
            .await
    }

    /// Stop the repeating source. Existing FIFO data remains readable.
    pub async fn clear_signal(&self) -> Result<()> {
        self.0.update_peripheral(Operation::ClearSignal).await
    }
}
