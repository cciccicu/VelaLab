//! Numeric controls in table 7. A GMF export may carry individual
//! records outside a folder of PNGs, without a binary directory.
//! Decode scalars once, and let each caller resolve local resource IDs.
use super::{i16_at, u16_at, u32_at};
use crate::geometry::{Align, ArcMarker, Geometry, LineMarker};
use anyhow::{Result, bail, ensure};
use serde::Serialize;

#[derive(Clone, Copy)]
pub(crate) enum Storage {
    Standard,
    Compact,
    Indexed,
    PaddedLua,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum Property {
    Digits {
        #[serde(serialize_with = "code")]
        source: [u8; 2],
        atlas: u32,
        digits: u8,
        decimals: u8,
        trailing_zero: bool,
        match_unit: bool,
        alignment: Align,
        point_spacing: i8,
        spacing: i8,
        interval_ms: u16,
        blanking: bool,
        angle: i16,
        attachment: Option<u32>,
    },
    Selection {
        #[serde(serialize_with = "code")]
        source: [u8; 2],
        interval_ms: u16,
        atlas: u32,
        values: Vec<i32>,
        angle_degrees: i16,
        missing_frame: Option<u8>,
    },
    Pointer {
        #[serde(serialize_with = "code")]
        source: [u8; 2],
        image: u32,
        interval_ms: u16,
        range: crate::scale::Scale,
        hide_outside: bool,
        pivot: [i16; 2],
        start_tenths: i16,
        sweep_tenths: i16,
    },
    Progress {
        #[serde(serialize_with = "code")]
        source: [u8; 2],
        match_unit: bool,
        interval_ms: u16,
        image: u32,
        geometry: Geometry<u32>,
        round: bool,
        range: crate::scale::Scale,
        background: Option<u32>,
        thickness: u16,
    },
}

fn code<S: serde::Serializer>(v: &[u8; 2], s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&format!("{:02X}{:02X}", v[0], v[1]))
}

impl Property {
    pub fn atlas(&self) -> Option<u32> {
        match self {
            Self::Digits { atlas, .. } | Self::Selection { atlas, .. } => Some(*atlas),
            _ => None,
        }
    }
    pub fn images(&self) -> impl Iterator<Item = u32> {
        match self {
            Self::Digits { attachment, .. } => [*attachment, None, None],
            Self::Selection { .. } => [None; 3],
            Self::Pointer { image, .. } => [Some(*image), None, None],
            Self::Progress {
                image,
                background,
                geometry,
                ..
            } => [Some(*image), *background, geometry.marker().copied()],
        }
        .into_iter()
        .flatten()
    }
}

pub(crate) fn decode(
    data: &[u8],
    storage: Storage,
    atlas_size: impl FnOnce(u32) -> Result<u8>,
) -> Result<Property> {
    let extended = matches!(storage, Storage::Indexed | Storage::PaddedLua);
    let compact = matches!(storage, Storage::Compact);
    ensure!(data.len() >= 16, "控件记录不完整");
    let source = [data[0], data[1]];
    let image = u32_at(data, 8);
    let kind = match data[3] {
        k @ (0x22 | 0x32) if matches!(storage, Storage::PaddedLua) => k & 0xf0,
        k => k,
    };
    let rule = u16_at(data, 4);
    let interval_ms = u16_at(data, 6);
    ensure!(
        match kind >> 4 {
            1 | 4 | 5 => matches!(rule, 0 | 2),
            3 => matches!(rule, 0 | 4),
            _ => rule == 0,
        } && (interval_ms == 0 || (16..=1000).contains(&interval_ms)
                // GMF minute hands can tick just once per minute.
                || (kind == 0x30 && interval_ms >= 16)),
        "控件显示规则或刷新间隔异常"
    );
    if !extended {
        ensure!(
            (kind >= 0x30 || data[2] >> 4 != 0 || data[12] == 0) && (kind < 0x20 || data[2] == 0),
            "控件保留位非零"
        );
    }
    let frames = if kind >> 4 <= 2 {
        ensure!(image >> 24 == 3, "图集引用 0x{image:08x} 的目标类型错误");
        atlas_size(image)?
    } else {
        0
    };
    Ok(match kind {
        0x10..=0x1e => {
            ensure!(
                data.len() == 20 && data[2] != 0,
                "数字控件记录长度或位数无效"
            );
            let alignment = match kind & 3 {
                0 => Align::End,
                1 => Align::Start,
                2 => Align::Center,
                _ => bail!("数字对齐位无效"),
            };
            // Precision lives in the high nibble even when the
            // firmware trims trailing zeros. Bit 3 only controls padding.
            let digits = data[2] & 15;
            let decimals = data[2] >> 4;
            let trailing_zero = kind & 8 != 0;
            if decimals == 0 {
                ensure!(!trailing_zero, "整数控件不能补小数末尾零");
            } else {
                // Some weather faces omit a separate decimal point
                // frame when using Fahrenheit without padding.
                ensure!(
                    decimals <= 2
                        && digits >= decimals + 2
                        && (frames == 12 || (extended && frames == 11 && !trailing_zero)),
                    "小数位数或图集不符"
                );
            }
            let suffix = u32_at(data, 16);

            Property::Digits {
                attachment: (suffix != 0).then_some(suffix),
                source,
                atlas: image,
                digits,
                decimals,
                trailing_zero,
                match_unit: rule == 2,
                alignment,
                point_spacing: data[12] as i8,
                spacing: data[13] as i8,
                interval_ms,
                blanking: kind & 4 == 0,
                angle: i16_at(data, 14),
            }
        }
        0x20 => {
            let angle_degrees = i16_at(data, 14);
            ensure!(
                frames > 0
                    && ((data.len() == 16 + 4 * usize::from(frames) && matches!(data[13], 2 | 6))
                        || ((extended || compact)
                            && data.len() == 16
                            && matches!(data[13], 0 | 4))),
                "图集帧数与映射项不符"
            );
            let values = data[16..]
                .chunks_exact(4)
                .map(|chunk| u32_at(chunk, 0) as i32)
                .collect();
            Property::Selection {
                source,
                interval_ms,
                atlas: image,
                values,
                angle_degrees,
                missing_frame: (data[13] & 4 != 0).then_some(frames - 1),
            }
        }
        0x30 => {
            ensure!(
                data.len() == 32
                    // The stock M67/N65 second hand uses the source clock
                    // without an explicit polling interval.
                    && (interval_ms != 0 || (extended && (rule == 4 || source == [0x18,0x11])))
                    && u32_at(data, 28) & !12 == 0,
                "指针记录无效"
            );
            Property::Pointer {
                source,
                image,
                interval_ms,
                range: crate::scale::Scale::read(&data[12..20], data[28])?,
                hide_outside: rule == 4,
                pivot: [i16_at(data, 20), i16_at(data, 22)],
                start_tenths: i16_at(data, 24),
                sweep_tenths: i16_at(data, 26),
            }
        }
        0x40 | 0x50 => {
            ensure!(matches!(data.len(), 40 | 52), "进度记录长度无效");
            let line = kind == 0x50;
            let marker = data[16] & 2 != 0;
            ensure!(marker == (data.len() == 52), "进度标记字段不一致");
            let range = crate::scale::Scale::read(&data[20..28], data[16])?;
            let radius = u16_at(data, 36);
            let thickness = u16_at(data, 38);
            ensure!(
                data[16] <= 15 && data[17..20] == [0; 3] && (!line || radius == 0),
                "进度记录保留位、端点类型或半径无效"
            );
            ensure!(
                (thickness > 0 || marker) && (line || radius > 0),
                "进度线宽或半径无效"
            );
            let background = u32_at(data, 12);

            if marker {
                ensure!(
                    data[if line { 48 } else { 46 }..].iter().all(|&b| b == 0),
                    "进度标记含有未知参数"
                );
            }
            let origin = (i16_at(data, 28), i16_at(data, 30));
            let tip = marker.then(|| u32_at(data, 40));
            let geometry = if line {
                Geometry::Line {
                    start: origin,
                    end: (i16_at(data, 32), i16_at(data, 34)),
                    marker: tip.map(|image| LineMarker {
                        image,
                        offset: (i16_at(data, 44), i16_at(data, 46)),
                    }),
                }
            } else {
                Geometry::Arc {
                    center: origin,
                    radius,
                    start_tenths: i16_at(data, 32),
                    sweep_tenths: i16_at(data, 34),
                    marker: tip.map(|image| ArcMarker {
                        image,
                        radius: u16_at(data, 44),
                    }),
                }
            };
            Property::Progress {
                source,
                match_unit: rule == 2,
                interval_ms,
                image,
                background: (background != 0).then_some(background),
                geometry,
                round: data[16] & 1 != 0,
                range,
                thickness,
            }
        }
        _ => bail!("未知控件编码 0x{kind:02x}"),
    })
}
