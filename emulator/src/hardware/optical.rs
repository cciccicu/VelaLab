//! Optical ADC inputs. Wear detection and health metrics remain firmware decisions.
use super::io::Operation;
use crate::Session;
use anyhow::Result;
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
        self.0
            .update_peripheral(Operation::Samples(words.to_vec()))
            .await
    }

    /// Repeat unsigned 24-bit ADC counts. Hardware supplies slot and receiver tags.
    pub async fn set_signal(&self, rate_hz: u32, samples: &[u32]) -> Result<()> {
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
