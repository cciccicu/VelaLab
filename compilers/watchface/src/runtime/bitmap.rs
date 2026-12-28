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
    let stride = match format {
        0 => 4,
        0x10 => 1,
        6 => 3,
        other => bail!("暂不支持图像像素格式 0x{other:02x}"),
    };
    ensure!(
        matches!((format, mode), (0 | 6 | 0x10, 0 | 4) | (0x10, 5)),
        "未知像素格式和压缩方式组合 {format}/{mode}"
    );
    let size = u32_at(data, 8) as usize;
    let start = if list && mode != 0 {
        12 + count * 4
    } else {
        12
    };
    // S3 Lua atlases include the length vector in 'size' and round the
    // record up to four bytes. Their individual frame lengths stay exact.
    let size = if matches!(block, Block::AlignedAtlas) {
        let end = 12 + size;
        ensure!(
            end.next_multiple_of(4) == data.len() && data[end..].iter().all(|&b| b == 0),
            "图集尾部对齐或填充无效"
        );
        data = &data[..end];
        end.checked_sub(start).context("图集长度表被截断")?
    } else {
        size
    };
    ensure!(
        data.len() == start + size,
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

pub(super) fn to_rgba(raw: &[u8], format: u8, pixels: usize) -> Vec<u8> {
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
    for px in raw.chunks_exact(3) {
        let c = u16_at(px, 0);
        let r = (((c >> 11) * 255 + 15) / 31) as u8;
        let g = ((((c >> 5) & 63) * 255 + 31) / 63) as u8;
        let b = (((c & 31) * 255 + 15) / 31) as u8;
        let a = px[2];
        rgba.extend_from_slice(&[r, g, b, a]);
    }
    rgba
}
