//! Reader for image blocks. Validate even the frames that will not be extracted.
//! Never allocate according to the compressed stream's declared output size.
use super::{Extractor, files, u16_at, u32_at};
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Graphic {
    pub width: u16,
    pub height: u16,
    pub format: u8,
    pub compression: u8,
    pub frames: Vec<FrameInfo>,
}

#[derive(Clone, Debug, Serialize)]
pub struct FrameInfo {
    pub path: String,
    pub bytes: usize,
}

pub(super) enum Block {
    Image,
    Atlas,
    AlignedAtlas,
}

pub(super) fn read(
    mut data: &[u8],
    path: &str,
    block: Block,
    emit: &mut Option<&mut Extractor<'_>>,
) -> Result<Graphic> {
    ensure!(data.len() >= 12, "图像头被截断");
    let list = !matches!(block, Block::Image);
    let format = data[0];
    let count = if list { data[1] as usize } else { 1 };
    let mode = data[if list { 2 } else { 1 }];
    ensure!(count > 0, "图集帧数为零");
    ensure!(data[3] == 0 && (list || data[2] == 0), "图像头保留字段无效");
    let width = u16_at(data, 4);
    let height = u16_at(data, 6);
    let pixels = files::pixels(width.into(), height.into())?;
    let stride = match (format, mode) {
        (0, 0 | 4) => 4,
        (3, 0 | 4) => 2, // opaque little-endian RGB565
        (6, 0 | 4) => 3, // RGB565 with interleaved alpha
        (0x10, 0 | 4 | 5) => 1,
        _ => bail!("未知像素格式和压缩方式组合 {format}/{mode}"),
    };
    let size = u32_at(data, 8) as usize;
    let start = if list && mode != 0 {
        12 + count * 4
    } else {
        12
    };
    // Some packers count the frame length vector in the payload. Only
    // the S3 Lua layout also rounds the record to four bytes. The sum
    // of all individual frame lengths must still end exactly at the tail.
    let end = 12 + size;
    if matches!(block, Block::AlignedAtlas) {
        ensure!(
            end.next_multiple_of(4) == data.len() && data[end..].iter().all(|&b| b == 0),
            "图集尾部对齐或填充无效"
        );
        data = &data[..end];
    }
    ensure!(
        data.len() >= start && (data.len() == start + size || data.len() == end),
        "图像块长度 {} 与头部声明 {} 不符",
        data.len(),
        start + size
    );
    let palette = if format == 0x10 { 1024 } else { 0 };
    let mut offset = start;
    let mut frames = Vec::with_capacity(count);
    for i in 0..count {
        let len = if mode == 0 {
            pixels * stride + palette
        } else if list {
            u32_at(data, 12 + i * 4) as usize
        } else {
            size
        };
        let frame = data
            .get(offset..offset + len)
            .with_context(|| format!("第 {} 帧越界", i + 1))?;
        let name = if list {
            format!("{path}/{i:03}")
        } else {
            path.to_owned()
        };
        let mut expanded = vec![];
        if mode != 0 {
            crate::rle::expand_frame(
                frame,
                stride,
                pixels + palette,
                emit.is_some().then_some(&mut expanded),
            )
            .with_context(|| format!("第 {} 帧 RLE", i + 1))?;
        }
        let target = format!("{name}.png");
        if let Some(write) = emit.as_mut() {
            let raw = if mode == 0 {
                frame
            } else {
                expanded.as_slice()
            };
            let rgba = to_rgba(raw, format, pixels);
            write(&target, Some((width, height)), &rgba)?;
        }
        frames.push(FrameInfo {
            path: target,
            bytes: len,
        });
        offset += len;
    }
    ensure!(offset == data.len(), "图集帧长度之和与负载大小不符");
    Ok(Graphic {
        width,
        height,
        format,
        compression: mode,
        frames,
    })
}

fn to_rgba(raw: &[u8], format: u8, pixels: usize) -> Vec<u8> {
    if format == 0x10 {
        let (bgra, indices) = raw.split_at(1024);
        return indices
            .iter()
            .flat_map(|&i| {
                let p = 4 * i as usize;
                [bgra[p + 2], bgra[p + 1], bgra[p], bgra[p + 3]]
            })
            .collect();
    }
    if format == 0 {
        return raw
            .chunks_exact(4)
            .flat_map(|p| [p[2], p[1], p[0], p[3]])
            .collect();
    }
    let mut rgba = Vec::with_capacity(4 * pixels);
    for px in raw.chunks_exact(if format == 3 { 2 } else { 3 }) {
        let c = u16_at(px, 0);
        let r = (((c >> 11) * 255 + 15) / 31) as u8;
        let g = ((((c >> 5) & 63) * 255 + 31) / 63) as u8;
        let b = (((c & 31) * 255 + 15) / 31) as u8;
        let a = px.get(2).copied().unwrap_or(255);
        rgba.extend_from_slice(&[r, g, b, a]);
    }
    rgba
}
