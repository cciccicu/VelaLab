//! Text widgets use RGB in the field occupied by a picture ID elsewhere.
//! Read the byte lengths before splitting UTF-8 from the source array.
use super::{i16_at, u16_at, u32_at};
use crate::typography::{Area, Overflow, Radial};
use anyhow::{Context, Result, ensure};

use crate::geometry::Align;
use serde::{Serialize, Serializer};

#[derive(Debug, Serialize)]
pub(crate) struct Label {
    #[serde(serialize_with = "rgb")]
    pub color: [u8; 3],
    pub size: u8,
    pub alpha: u8,
    pub font_id: u8,
    pub interval_ms: u16,
    pub overflow: Overflow,
    pub weight_code: u8,
    pub spacing: i8,
    pub alignment: Align,
    #[serde(flatten)]
    pub area: Area,
    pub format: String,
    #[serde(serialize_with = "codes")]
    pub sources: Vec<[u8; 2]>,
}

fn rgb<S: Serializer>([r, g, b]: &[u8; 3], s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&format!("{r:02x}{g:02x}{b:02x}"))
}
fn codes<S: Serializer>(sources: &[[u8; 2]], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(sources.iter().map(|[a, b]| format!("{a:02X}{b:02X}")))
}

pub(crate) fn read(data: &[u8]) -> Result<Label> {
    ensure!(data.len() >= 48, "系统文字头被截断");
    let end = 48 + usize::from(data[44]);
    ensure!(
        data[44] != 0 && data.len() == end + 2 * usize::from(data[45]),
        "系统文字长度与数据源数量不符"
    );
    let interval_ms = u16_at(data, 6);
    crate::typography::check_label_interval(interval_ms)?;
    ensure!(
        data[..6] == [0; 6]
            && data[12] > 0
            && data[15] < 4
            && data[16] < 128
            && data[16] & 7 <= 2
            && data[17..20] == [0; 3]
            && data[28..44] == [0; 16]
            && data[46..48] == [0; 2],
        "系统文字标志或保留位异常"
    );
    let area = if data[16] & 0x40 == 0 {
        let bits = u32_at(data, 20);
        let angle_tenths = i16_at(data, 24);
        ensure!(
            bits & 0xf0000000 == 0
                && u16_at(data, 26) == 0
                && (-3600..=3600).contains(&angle_tenths),
            "系统文字尺寸字段异常"
        );
        let width = ((bits >> 8) & 1023) as u16;
        let height = (bits >> 18) as u16;
        ensure!(width != 0 && height != 0, "系统文字宽高为零");
        Area::Bounds {
            width,
            height,
            angle_tenths,
            line_gap: bits as u8,
        }
    } else {
        let radius = u16_at(data, 20) & 1023;
        let vertical_align = Radial::read(u16_at(data, 20) >> 10)?;
        let sweep_tenths = i16_at(data, 26);
        ensure!(
            radius != 0 && u16_at(data, 22) == 0 && sweep_tenths != 0,
            "弧形文字半径或角度无效"
        );
        Area::Arc {
            radius,
            vertical_align,
            start_tenths: i16_at(data, 24),
            sweep_tenths,
        }
    };
    let format = std::str::from_utf8(&data[48..end]).context("系统文字不是有效 UTF-8")?;
    ensure!(!format.contains('\0'), "系统文字中有 NUL");
    Ok(Label {
        color: [data[10], data[9], data[8]],
        alpha: 255 - data[11],
        size: data[12],
        interval_ms,
        font_id: data[13] & 63,
        weight_code: ((u16_at(data, 13) >> 6) & 15) as u8,
        overflow: Overflow::read((data[16] >> 3) & 7)?,
        spacing: (u16_at(data, 14) >> 2) as i8,
        alignment: [Align::Start, Align::Center, Align::End][(data[16] & 3) as usize],
        area,
        format: format.into(),
        sources: data[end..].chunks_exact(2).map(|v| [v[0], v[1]]).collect(),
    })
}
