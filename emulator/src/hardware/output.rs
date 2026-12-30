//! Read-only hardware observations. No wake, connection or guest service is needed.
use super::io::Operation;
use crate::Session;
use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct HapticStatus {
    pub boot_generation: u64,
    pub active: bool,
    pub effects: u64,
    pub completed: u64,
    pub stopped: u64,
    pub errors: u64,
    pub last: Option<HapticEffect>,
    pub last_error: Option<HapticError>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct HapticEffect {
    pub wave: u8,
    pub gain: u8,
    pub start_us: u64,
    /// None for an indefinitely repeating effect.
    pub duration_us: Option<u64>,
    pub elapsed_us: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct HapticError {
    #[serde(rename(deserialize = "haptic_last_error"))]
    pub reason: String,
    #[serde(rename(deserialize = "haptic_rejected_wave"))]
    pub wave: u8,
    #[serde(rename(deserialize = "haptic_error_us"))]
    pub time_us: u64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct DisplayStatus {
    pub boot_generation: u64,
    pub virtual_us: u64,
    pub visible: bool,
    /// Panel idle mode, independent of the active application or watch face.
    pub idle: bool,
    pub reset_low: bool,
    /// Raw controller code. Not a percentage.
    pub brightness: Option<u16>,
    pub brightness_bits: Option<u8>,
    pub composed: u64,
    pub transfer: PanelTransfer,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub enum PanelTransfer {
    Lcdc(LcdcStatus),
    Dpu(DpuStatus),
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct LcdcStatus {
    pub sleeping: bool,
    pub display_on: bool,
    pub te_enabled: bool,
    pub frame_busy: bool,
    pub control_display: Option<u8>,
    pub panel_resets: u64,
    pub te_pulses: u64,
    pub starts: u64,
    pub done: u64,
    pub busy_rejections: u64,
    pub pixels: u64,
    pub last_change_us: u64,
    pub last_start_us: Option<u64>,
    pub last_done_us: Option<u64>,
    pub last_compose_us: Option<u64>,
    #[serde(flatten)]
    pub last_region: Option<Region>,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct DpuStatus {
    pub panel_power: bool,
    pub panel_valid_frame: bool,
    pub panel_hbm_mode: u8,
    pub panel_hbm_level: u8,
    pub frame_submits: u64,
    pub frame_errors: u64,
    pub dsi_packets: u64,
}

impl Session {
    pub async fn haptic_status(&self) -> Result<HapticStatus> {
        #[derive(Deserialize)]
        struct Status {
            haptic_active: bool,
            haptic_effects: u64,
            haptic_completed: u64,
            haptic_stopped: u64,
            haptic_errors: u64,
            haptic_wave: u8,
            haptic_gain: u8,
            haptic_start_us: u64,
            haptic_duration_us: i64,
            haptic_elapsed_us: u64,
            #[serde(flatten)]
            last_error: Option<HapticError>,
        }
        let (boot_generation, s) = self.peripheral::<Status>(Operation::Haptic).await?;
        Ok(HapticStatus {
            boot_generation,
            active: s.haptic_active,
            effects: s.haptic_effects,
            completed: s.haptic_completed,
            stopped: s.haptic_stopped,
            errors: s.haptic_errors,
            last: (s.haptic_effects != 0).then_some(HapticEffect {
                wave: s.haptic_wave,
                gain: s.haptic_gain,
                start_us: s.haptic_start_us,
                duration_us: s.haptic_duration_us.try_into().ok(),
                elapsed_us: s.haptic_elapsed_us,
            }),
            last_error: s.last_error,
        })
    }

    pub async fn display_status(&self) -> Result<DisplayStatus> {
        if self.model().is_xring() {
            #[derive(Deserialize)]
            struct Status {
                virtual_ms: u64,
                panel_visible: bool,
                panel_idle: bool,
                panel_reset_n: bool,
                panel_brightness: u16,
                frames: u64,
                #[serde(flatten)]
                transfer: DpuStatus,
            }
            let (boot_generation, s) = self.peripheral::<Status>(Operation::Display).await?;
            Ok(DisplayStatus {
                boot_generation,
                virtual_us: s.virtual_ms * 1000,
                visible: s.panel_visible,
                idle: s.panel_idle,
                reset_low: !s.panel_reset_n,
                brightness: Some(s.panel_brightness),
                brightness_bits: None,
                composed: s.frames,
                transfer: PanelTransfer::Dpu(s.transfer),
            })
        } else {
            #[derive(Deserialize)]
            struct Status {
                virtual_us: u64,
                visible: bool,
                idle: bool,
                reset_low: bool,
                brightness: Option<u16>,
                brightness_bits: Option<u8>,
                composed: u64,
                #[serde(flatten)]
                transfer: LcdcStatus,
            }
            let (boot_generation, s) = self.peripheral::<Status>(Operation::Display).await?;
            Ok(DisplayStatus {
                boot_generation,
                virtual_us: s.virtual_us,
                visible: s.visible,
                idle: s.idle,
                reset_low: s.reset_low,
                brightness: s.brightness,
                brightness_bits: s.brightness_bits,
                composed: s.composed,
                transfer: PanelTransfer::Lcdc(s.transfer),
            })
        }
    }
}
