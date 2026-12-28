//! Text widgets use RGB in the field occupied by a picture ID elsewhere.
//! Read the byte lengths before splitting UTF-8 from the source array.
use super::{Detail, i16_at, u16_at, u32_at};
use crate::typography::{Area, Overflow, Radial};
use anyhow::{Context, Result, ensure};

pub(super) fn read(data: &[u8]) -> Result<Detail> {
    ensure!(data.len() >= 48, "系统文字头被截断");
    let end = 48 + usize::from(data[44]);
    ensure!(
        data[44] != 0 && data.len() == end + 2 * usize::from(data[45]),
        "系统文字长度与数据源数量不符"
    );
    ensure!(
        data[..8] == [0; 8]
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
    Ok(Detail::SystemText {
        color: format!("{:06x}", u32_at(data, 8) & 0x00ff_ffff),
        alpha: 255 - data[11],
        size: data[12],
        font_id: data[13] & 63,
        weight_code: ((u16_at(data, 13) >> 6) & 15) as u8,
        overflow: Overflow::read((data[16] >> 3) & 7)?,
        spacing: (u16_at(data, 14) >> 2) as i8,
        alignment: ["left", "center", "right"][(data[16] & 3) as usize],
        area,
        format: format.into(),
        sources: data[end..]
            .chunks_exact(2)
            .map(|v| format!("{:02X}{:02X}", v[0], v[1]))
            .collect(),
    })
}
