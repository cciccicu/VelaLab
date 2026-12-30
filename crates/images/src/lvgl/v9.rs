//! LVGL 9 uses a twelve-byte header with a byte stride. Indexed palettes
//! precede the rows. RGB565A8 has a separate, half-stride alpha plane.
use super::{Compression, Format, Info};
use crate::{files, rle};
use anyhow::{Context, Result, bail, ensure};
use clap::ValueEnum;
use std::borrow::Cow;

pub(super) const MAGIC: u8 = 0x19;
const PREMULTIPLIED: u16 = 1;
const COMPRESSED: u16 = 8;
// The high byte belongs to the application (e.g. S5 compass artwork).
const USER_FLAGS: u16 = 0xff00;

fn row(format: Format, width: u16) -> usize {
    let bits = if format == Format::Rgb565A8 {
        16
    } else {
        format.bits()
    };
    (bits * usize::from(width)).div_ceil(8)
}

fn block(format: Format) -> usize {
    row(format, 1)
}

fn planes(format: Format) -> &'static [usize] {
    if format == Format::Rgb565A8 {
        &[1, 2]
    } else {
        &[1]
    }
}

pub(super) fn tighten<'a>(meta: &Info, raw: Cow<'a, [u8]>) -> Cow<'a, [u8]> {
    let width = row(meta.format, meta.width);
    let stride = usize::from(meta.stride);
    if meta.version != 9 || width == stride {
        return raw;
    }
    let (palette, mut tail) = raw.split_at(meta.palette_entries * 4);
    let mut packed = palette.to_vec();
    for divisor in planes(meta.format) {
        let (plane, rest) = tail.split_at(stride / divisor * usize::from(meta.height));
        for line in plane.chunks_exact(stride / divisor) {
            packed.extend_from_slice(&line[..width / divisor]);
        }
        tail = rest;
    }
    Cow::Owned(packed)
}

pub(super) fn payload(bytes: &[u8], expand: bool) -> Result<(Info, Cow<'_, [u8]>)> {
    ensure!(bytes.len() >= 12, "LVGL v9 图片头被截断");
    let word = |at| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let (flags, width, height, stride) = (word(2), word(4), word(6), word(8));
    files::pixels(width.into(), height.into())?;
    // Stock previews may carry LVGL's allocated + modifiable buffer flags.
    // Neither flag belongs in the serialized image we emit.
    let flags = match flags & 0xff {
        0x13 | 0x31 => (flags & USER_FLAGS) | PREMULTIPLIED,
        _ => flags,
    };
    ensure!(
        flags & !(PREMULTIPLIED | COMPRESSED | USER_FLAGS) == 0 && word(10) == 0,
        "LVGL v9 保留位或图像标志无效"
    );
    let format = Format::value_variants()
        .iter()
        .copied()
        .find(|f| (6..=21).contains(&bytes[1]) && f.code() == bytes[1])
        .with_context(|| format!("不支持 LVGL v9 颜色格式 {}", bytes[1]))?;
    let line = usize::from(stride);
    ensure!(
        line >= row(format, width) && (format != Format::Rgb565A8 || line % 2 == 0),
        "LVGL v9 行宽 {stride} 与 {width} 像素不符"
    );
    let length = planes(format).iter().map(|d| line / d).sum::<usize>();
    let expected = length
        .checked_mul(usize::from(height))
        .and_then(|n| n.checked_add(format.entries() * 4))
        .filter(|n| *n <= files::MAX_PNG)
        .context("LVGL v9 展开尺寸过大")?;
    let (compression, raw) = if flags & COMPRESSED == 0 {
        ensure!(
            bytes.len() == 12 + expected,
            "LVGL v9 原图长度应为 {}，实际为 {}",
            12 + expected,
            bytes.len()
        );
        (Compression::None, Cow::Borrowed(&bytes[12..]))
    } else {
        ensure!(bytes.len() >= 24, "LVGL v9 压缩头被截断");
        let size = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let input = &bytes[24..];
        ensure!(size(16) == input.len(), "LVGL v9 压缩长度不符");
        let n = size(20);
        let mut data = Vec::new();
        let codec = match size(12) {
            1 => {
                let step = block(format);
                // Some stock converters append one complete RLE unit.
                ensure!(
                    (n == expected || n == expected + step) && n.is_multiple_of(step),
                    "LVGL v9 RLE 展开长度不符"
                );
                rle::expand(input, step, n / step, expand.then_some(&mut data))
                    .context("LVGL v9 RLE 数据无效")?;
                data.truncate(expected);
                Compression::Rle
            }
            2 => {
                ensure!(n == expected, "LVGL v9 LZ4 展开长度不符");
                data.resize(expected, 0);
                let written = lz4_flex::block::decompress_into(input, &mut data)
                    .context("LVGL v9 LZ4 数据无效")?;
                ensure!(written == expected, "LVGL v9 LZ4 展开结果过短");
                Compression::Lz4
            }
            method => bail!("LVGL v9 不支持压缩方法 {method}"),
        };
        (codec, Cow::Owned(data))
    };
    Ok((
        Info {
            version: 9,
            format,
            width,
            height,
            stride,
            compression,
            premultiplied: flags & PREMULTIPLIED != 0,
            user_flags: flags & USER_FLAGS,
            bytes: bytes.len(),
            palette_entries: format.entries(),
        },
        raw,
    ))
}

pub(super) fn pack(
    format: Format,
    width: u16,
    height: u16,
    raw: &[u8],
    compression: Compression,
) -> Result<Vec<u8>> {
    ensure!(
        matches!(format.code(), 6..=21) || format == Format::Premultiplied,
        "LVGL v9 需要明确的像素格式，请用 argb8888、rgb565a8 或 i8 等格式"
    );
    let tight = row(format, width);
    let alignment = if block(format) == 3 { 12 } else { 16 };
    let stride = tight.next_multiple_of(alignment);
    ensure!(stride <= usize::from(u16::MAX), "LVGL v9 行宽过大");
    let (palette, mut tail) = raw.split_at(format.entries() * 4);
    let mut data = palette.to_vec();
    for divisor in planes(format) {
        let (plane, rest) = tail.split_at(tight / divisor * usize::from(height));
        for line in plane.chunks_exact(tight / divisor) {
            data.extend_from_slice(line);
            data.resize(data.len() + (stride - tight) / divisor, 0);
        }
        tail = rest;
    }
    let premultiplied = format == Format::Premultiplied;
    let format = if premultiplied {
        Format::Argb8888
    } else {
        format
    };
    let header = Info {
        version: 9,
        format,
        width,
        height,
        stride: stride as u16,
        palette_entries: format.entries(),
        compression,
        premultiplied,
        user_flags: 0,
        bytes: 0,
    };
    wrap(&header, &data, compression)
}

pub(super) fn wrap(meta: &Info, raw: &[u8], method: Compression) -> Result<Vec<u8>> {
    let mut flags = meta.user_flags | if meta.premultiplied { PREMULTIPLIED } else { 0 };
    if method != Compression::None {
        flags |= COMPRESSED;
    }
    let mut out = vec![MAGIC, meta.format.code()];
    for value in [flags, meta.width, meta.height, meta.stride, 0] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    if method == Compression::None {
        out.extend_from_slice(raw);
        return Ok(out);
    }
    out.resize(24, 0);
    if method == Compression::Rle {
        out[12] = 1;
        rle::append(&mut out, raw, block(meta.format), true)?;
    } else {
        out[12] = 2;
        out.extend_from_slice(&lz4_flex::block::compress(raw));
    }
    let n = (out.len() - 24) as u32;
    out[16..20].copy_from_slice(&n.to_le_bytes());
    out[20..24].copy_from_slice(&(raw.len() as u32).to_le_bytes());
    Ok(out)
}

/// Lossless, tightly packed SDK images use a palette in first-use order.
/// Display-oriented watchface assets keep their normal aligned stride.
pub fn compact_v9(path: &std::path::Path) -> Result<Vec<u8>> {
    let pic = super::Picture::decode(&files::read(path, files::MAX_PNG)?)?;
    let (_, pixels) = super::convert(&pic, Format::Argb8888)?;
    compact(pic.width, pic.height, &pixels)
}

fn compact(width: u16, height: u16, pixels: &[u8]) -> Result<Vec<u8>> {
    ensure!(
        width > 0 && height > 0 && pixels.len() == width as usize * height as usize * 4,
        "LVGL 图像尺寸与像素数不符"
    );
    let mut data = vec![0; 256 * 4];
    let mut indices = std::collections::HashMap::new();
    let mut format = Format::I8;
    for color in pixels.chunks_exact(4) {
        let next = indices.len();
        let index = *indices.entry(color).or_insert(next);
        if index == 256 {
            format = Format::Argb8888;
            break;
        }
        if index == next {
            data[index * 4..index * 4 + 4].copy_from_slice(color);
        }
        data.push(index as u8);
    }
    let info = Info {
        version: 9,
        width,
        height,
        format,
        stride: u16::try_from(row(format, width)).context("LVGL 行宽超限")?,
        palette_entries: format.entries(),
        compression: Compression::None,
        premultiplied: false,
        user_flags: 0,
        bytes: 0,
    };
    let raw = if format == Format::I8 {
        &data[..]
    } else {
        pixels
    };
    wrap(&info, raw, Compression::None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lossless_palette_and_argb_are_stable() -> Result<()> {
        let input = [4, 3, 2, 1, 4, 3, 2, 0, 4, 3, 2, 1];
        let data = compact(3, 1, &input)?;
        assert_eq!(&data[..12], &[0x19, 10, 0, 0, 3, 0, 1, 0, 3, 0, 0, 0]);
        assert_eq!(&data[12..20], &input[..8]);
        assert!(data[20..1036].iter().all(|&b| b == 0));
        assert_eq!(&data[1036..], &[0, 1, 0]);
        let full: Vec<_> = (0u32..257).flat_map(u32::to_le_bytes).collect();
        let indexed = compact(16, 16, &full[..1024])?;
        assert_eq!(&indexed[12..1036], &full[..1024]);
        assert_eq!(indexed.last(), Some(&255));
        let data = compact(257, 1, &full)?;
        assert_eq!(&data[..12], &[0x19, 16, 0, 0, 1, 1, 1, 0, 4, 4, 0, 0]);
        assert_eq!(&data[12..], &full);
        assert!(compact(257, 1, &full[1..]).is_err());
        assert!(compact(1, 0, &[]).is_err());
        Ok(())
    }
}
