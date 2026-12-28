// SPDX-License-Identifier: AGPL-3.0-only
//! Xiaomi binary headers and MWZ archives. See README.md for the wire format reference.
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{
    collections::HashSet,
    io::{self, Cursor, Read},
};

const ID_START: usize = 34;
const ID_LEN: usize = 24;
const HEADER_LEN: usize = ID_START + ID_LEN;

#[derive(Debug, Serialize)]
pub struct Face {
    pub id: String,
    pub version_code: Option<u32>,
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
    let field = data.get(ID_START..HEADER_LEN).context("表盘文件头被截断")?;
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
    Ok(Face {
        id: best.to_owned(),
        version_code: Some(u32::from_le_bytes(data[4..8].try_into()?)),
        mwz,
    })
}

fn xml_id(text: &str, description: bool) -> Option<String> {
    let between =
        |open: &str, close: &str| Some(text.split_once(open)?.1.split_once(close)?.0.trim());
    let id = if description {
        between("<_id>", "</_id>").or_else(|| between("<id>", "</id>"))
    } else {
        between(" id=\"", "\"")
    }?;
    valid_face_id(id).then(|| id.to_owned())
}

pub fn watchface(data: &[u8]) -> Result<Face> {
    if !data.starts_with(b"PK\x03\x04") {
        return binary(data, false);
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).context("MWZ 容器无效")?;
    let mut total = 0_u64;
    let mut names = HashSet::new();
    let (mut root_bin, mut any_bin) = (None, None);
    let (mut description, mut manifest) = (None, None);
    for index in 0..zip.len() {
        let file = zip.by_index(index)?;
        let size = file.size();
        total = total.saturating_add(size);
        ensure!(total <= 256 * 1024 * 1024, "MWZ 解压后超过 256 MiB");
        ensure!(
            file.enclosed_name().is_some() && names.insert(file.name().to_owned()),
            "MWZ 路径无效或重复 {}",
            file.name()
        );
        ensure!(file.name() != "manifest.json", "快应用不是 MWZ 表盘");
        let name = file.name().to_ascii_lowercase();
        if !file.is_dir() && name.ends_with(".bin") {
            any_bin.get_or_insert(index);
            if !name.contains('/') {
                root_bin.get_or_insert(index);
            }
        }
        // Drain each entry for size and CRC checks. Keep only the declared IDs.
        let is_description = name.ends_with("description.xml");
        let mut reader = file.take(size + 1);
        let bytes = if (is_description && description.is_none())
            || (name.ends_with("manifest.xml") && manifest.is_none())
        {
            let mut xml = Vec::new();
            let count = reader.read_to_end(&mut xml)?;
            if let Ok(text) = std::str::from_utf8(&xml) {
                let slot = if is_description {
                    &mut description
                } else {
                    &mut manifest
                };
                *slot = xml_id(text, is_description);
            }
            count as u64
        } else {
            io::copy(&mut reader, &mut io::sink())?
        };
        ensure!(bytes == size, "MWZ 条目大小不符");
    }
    let index = root_bin.or(any_bin).context("MWZ 缺少表盘 bin 文件")?;
    let mut header = [0; HEADER_LEN];
    zip.by_index(index)?
        .read_exact(&mut header)
        .context("MWZ 内部表盘文件头被截断")?;
    let face = binary(&header, true)?;
    if let Some(id) = description.or(manifest) {
        ensure!(
            id == face.id,
            "MWZ 声明的 ID {id} 与内部表盘 ID {} 不符",
            face.id
        );
    }
    Ok(face)
}
