//! Shared names and geometry for native labels. The on-disk values
//! describe the overflow behavior of a text box or the baseline of an arc.
use anyhow::{Result, bail};
use serde::Serialize;

/// Vela editors store the requested period even for labels. Firmware may
/// update them on data notifications regardless of this value.
pub(crate) fn check_label_interval(ms: u16) -> Result<()> {
    anyhow::ensure!(
        ms == 0 || (16..=1000).contains(&ms),
        "系统文字 parameter 应为 0 或 16..1000 毫秒"
    );
    Ok(())
}

#[derive(Debug, Clone, Copy, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub(crate) enum Overflow {
    Wrap,
    #[default]
    Dots,
    Scroll,
    ScrollCircular,
    Clip,
}

impl Overflow {
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "wrap" => Ok(Self::Wrap),
            "dots" => Ok(Self::Dots),
            "scroll" => Ok(Self::Scroll),
            "scroll_circular" => Ok(Self::ScrollCircular),
            "clip" => Ok(Self::Clip),
            other => bail!(
                "未知的长文字处理方式 {other:?}，应为 wrap、dots、scroll、scroll_circular 或 clip"
            ),
        }
    }
    pub fn read(code: u8) -> Result<Self> {
        match code {
            0 => Ok(Self::Wrap),
            1 => Ok(Self::Dots),
            2 => Ok(Self::Scroll),
            3 => Ok(Self::ScrollCircular),
            4 => Ok(Self::Clip),
            _ => bail!("系统文字溢出模式无效"),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub(crate) enum Radial {
    #[default]
    Top,
    Center,
    Bottom,
}

impl Radial {
    pub fn parse(value: Option<&str>) -> Result<Self> {
        match value {
            None | Some("top") => Ok(Self::Top),
            Some("center") => Ok(Self::Center),
            Some("bottom") => Ok(Self::Bottom),
            Some(other) => bail!("弧形文字的径向对齐 {other:?} 应为 top、center 或 bottom"),
        }
    }
    pub fn read(code: u16) -> Result<Self> {
        match code {
            0 => Ok(Self::Top),
            1 => Ok(Self::Center),
            2 => Ok(Self::Bottom),
            _ => bail!("弧形文字的径向对齐无效"),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Area {
    Bounds {
        width: u16,
        height: u16,
        angle_tenths: i16,
        line_gap: u8,
    },
    Arc {
        radius: u16,
        start_tenths: i16,
        sweep_tenths: i16,
        vertical_align: Radial,
    },
}
