// SPDX-License-Identifier: AGPL-3.0-only
//! Xiaomi binary headers and MWZ archives. Shared by installation and detailed inspection.
use anyhow::{Context, Result, ensure};
use serde::Serialize;
pub mod files;
pub mod package;
pub mod xml;

pub fn validate_id(s: &str) -> Result<()> {
    ensure!(
        (1..=12).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit()),
        "表盘 ID 必须是 1 至 12 位十进制数字"
    );
    Ok(())
}

const ID_START: usize = 34;
const ID_LEN: usize = 24;
const HEADER_LEN: usize = ID_START + ID_LEN;

/// The stock Watch S5 AOD pads its decimal ID with ASCII zeroes after the NUL.
fn decimal_id(slot: &[u8]) -> Result<&str> {
    let end = slot.iter().position(|&b| b == 0).unwrap_or(slot.len());
    let id = std::str::from_utf8(&slot[..end]).context("表盘 ID 不是有效的 UTF-8")?;
    validate_id(id)?;
    ensure!(
        slot[end..].iter().all(|&b| b == 0 || b == b'0'),
        "表盘 ID 填充无效"
    );
    Ok(id)
}

/// Detailed runtime decoding also needs the rest of the reserved field.
pub fn header_id(data: &[u8]) -> Result<&str> {
    let field = data.get(40..104).context("表盘文件头被截断")?;
    ensure!(field[12..].iter().all(|&b| b == 0), "表盘 ID 填充无效");
    decimal_id(&field[..12])
}

#[derive(Debug, Serialize)]
pub struct Face {
    pub id: String,
    pub version_code: u32,
    pub mwz: bool,
}

fn id_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')
}

pub fn valid_face_id(id: &str) -> bool {
    id.len() <= ID_LEN && id.bytes().all(id_byte) && id.bytes().any(|b| b.is_ascii_alphanumeric())
}

fn binary(data: &[u8], mwz: bool) -> Result<Face> {
    ensure!(
        data.starts_with(&[0x5a, 0xa5, 0x34, 0x12]),
        "缺少小米表盘文件头"
    );
    let field = data
        .get(ID_START..ID_START + ID_LEN)
        .context("表盘文件头被截断")?;
    let slot = &data[40..52];
    let id = if data[36..40] == [0; 4]
        && data[52] == 0
        && slot.iter().all(|b| *b == 0 || b.is_ascii_digit())
    {
        decimal_id(slot)?
    } else {
        vendor_id(field)?
    };
    Ok(Face {
        id: id.to_owned(),
        version_code: u32::from_le_bytes(data[4..8].try_into()?),
        mwz,
    })
}

// Other vendor formats allow a longer alphanumeric ID in the preview field.
fn vendor_id(field: &[u8]) -> Result<&str> {
    // Some headers contain the tail of the preview address before the ID.
    // For equal lengths prefer the last run. Short IDs require NUL boundaries.
    let mut best = "";
    let mut start = 0;
    for run in field.split(|&b| !id_byte(b)) {
        let end = start + run.len();
        if run.len() >= best.len()
            && run.iter().any(u8::is_ascii_alphanumeric)
            && (run.len() >= 3
                || ((start == 0 || field[start - 1] == 0)
                    && (end == field.len() || field[end] == 0)))
        {
            best = std::str::from_utf8(run)?;
        }
        start = end + 1;
    }
    ensure!(!best.is_empty(), "表盘 ID 无效");
    Ok(best)
}

pub fn watchface(data: &[u8]) -> Result<Face> {
    if !data.starts_with(b"PK\x03\x04") {
        return binary(data, false);
    }
    let (header, package) = package::read_header(data)?;
    let face = binary(&header, true)?;
    package.check_id(&face.id)?;
    Ok(face)
}
