//! LVGL v8 and v9 share color and palette conversion. Container-specific
//! logic covers header, stride, compression and native color depth.
mod convert;
mod octree;
pub mod quantize;
mod v9;
pub use v9::compact_v9;

pub use convert::{
    EncodedImage, decode_file, encode_directory, encode_file, inspect_file, transcode_file,
};

use crate::{files, picture::Picture};
use anyhow::{Context, Result, bail, ensure};
use clap::ValueEnum;
use serde::Serialize;
use std::{borrow::Cow, collections::HashSet, io::Cursor, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ValueEnum)]
#[clap(rename_all = "lower")]
#[serde(rename_all = "UPPERCASE")]
pub enum Format {
    Auto,
    #[value(name = "true-color16")]
    #[serde(rename = "TRUE_COLOR16")]
    TrueColor16,
    #[value(name = "true-color32")]
    #[serde(rename = "TRUE_COLOR32")]
    TrueColor32,
    #[value(name = "true-color-alpha16")]
    #[serde(rename = "TRUE_COLOR_ALPHA16")]
    TrueColorAlpha16,
    #[value(name = "true-color-alpha32")]
    #[serde(rename = "TRUE_COLOR_ALPHA32")]
    TrueColorAlpha32,
    L8,
    I1,
    I2,
    I4,
    I8,
    A1,
    A2,
    A4,
    A8,
    Rgb888,
    Argb8888,
    Xrgb8888,
    Rgb565,
    Argb8565,
    Rgb565A8,
    Al88,
    #[value(name = "argb8888-premultiplied")]
    #[serde(rename = "ARGB8888_PREMULTIPLIED")]
    Premultiplied,
    #[value(name = "rgb565-swapped")]
    #[serde(rename = "RGB565_SWAPPED")]
    Swapped,
}

/// Compression is read from the container, independent of its extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Compression {
    None,
    Rle,
    Lz4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    V8,
    V8Rle,
    V9(Compression),
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub format: Format,
    pub container: Container,
    pub helper_palette: bool,
}

impl Options {
    pub fn suffix(self) -> &'static str {
        match self.container {
            Container::V8Rle | Container::V9(Compression::Rle) => "rle",
            _ => "bin",
        }
    }

    pub fn encode(self, path: &Path) -> Result<Vec<u8>> {
        if self.container == Container::V8Rle {
            ensure!(
                self.format == Format::I8,
                "LVGL v8 的 RLE 压缩仅支持 I8 格式"
            );
        }
        let bytes = files::read(path, files::MAX_PNG)?;
        let pic = Picture::decode(&bytes)?;
        let (format, raw) = pixels(&bytes, &pic, self.format, self.helper_palette)?;
        if let Container::V9(compression) = self.container {
            return v9::pack(format, pic.width, pic.height, &raw, compression);
        }
        let mut out = header(format, pic.width, pic.height)?;
        if self.container == Container::V8Rle {
            compress_i8(&mut out, &raw);
        } else {
            out.extend_from_slice(&raw);
        }
        Ok(out)
    }
}

#[derive(Debug, Serialize)]
pub struct Summary {
    pub version: u8,
    pub width: u16,
    pub height: u16,
    pub format: Format,
    pub compression: Compression,
    pub bytes: usize,
}

impl Info {
    pub fn summary(&self) -> Summary {
        Summary {
            version: self.version,
            width: self.width,
            height: self.height,
            format: self.format,
            compression: self.compression,
            bytes: self.bytes,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Info {
    pub version: u8,
    pub stride: u16,
    pub compression: Compression,
    pub premultiplied: bool,
    pub user_flags: u16,
    pub format: Format,
    pub width: u16,
    pub height: u16,
    pub bytes: usize,
    palette_entries: usize,
}

impl Format {
    // LVGL's native formats use the same header value on builds with
    // different LV_COLOR_DEPTH. The payload length disambiguates them.
    fn code(self) -> u8 {
        use Format::*;
        match self {
            TrueColor16 | TrueColor32 => 4,
            Auto => 0,
            TrueColorAlpha16 | TrueColorAlpha32 => 5,
            L8 => 6,
            I1 => 7,
            I2 => 8,
            I4 => 9,
            I8 => 10,
            A1 => 11,
            A2 => 12,
            A4 => 13,
            A8 => 14,
            Rgb888 => 15,
            Argb8888 => 16,
            Xrgb8888 => 17,
            Rgb565 => 18,
            Argb8565 => 19,
            Rgb565A8 => 20,
            Al88 => 21,
            Premultiplied => 26,
            Swapped => 27,
        }
    }

    pub fn native_depth(self) -> Option<u8> {
        match self {
            Self::TrueColor16 | Self::TrueColorAlpha16 => Some(16),
            Self::TrueColor32 | Self::TrueColorAlpha32 => Some(32),
            _ => None,
        }
    }

    fn indexed(self) -> bool {
        matches!(self, Self::I1 | Self::I2 | Self::I4 | Self::I8)
    }
    fn bits(self) -> usize {
        use Format::*;
        match self {
            I1 | A1 => 1,
            I2 | A2 => 2,
            I4 | A4 => 4,
            I8 | A8 | L8 => 8,
            TrueColor16 | Rgb565 | Swapped | Al88 => 16,
            TrueColorAlpha16 | Argb8565 | Rgb565A8 | Rgb888 => 24,
            TrueColor32 | TrueColorAlpha32 | Argb8888 | Xrgb8888 | Premultiplied => 32,
            Auto => 0,
        }
    }
    fn entries(self) -> usize {
        if self.indexed() { 1 << self.bits() } else { 0 }
    }
    fn small(count: usize) -> Self {
        match count {
            0..=2 => Self::I1,
            3..=4 => Self::I2,
            5..=16 => Self::I4,
            _ => Self::I8,
        }
    }
}

pub fn info(bytes: &[u8]) -> Result<Info> {
    Ok(payload(bytes, false)?.0)
}

fn payload(bytes: &[u8], expand: bool) -> Result<(Info, Cow<'_, [u8]>)> {
    if bytes.first() == Some(&v9::MAGIC) {
        return v9::payload(bytes, expand);
    }
    ensure!(bytes.len() >= 4, "LVGL v8 图片头被截断");
    let word = u32::from_le_bytes(bytes[..4].try_into()?);
    ensure!(word & 0x3e0 == 0, "LVGL v8 保留位非零");
    let cf = (word & 31) as u8;
    let width = ((word >> 10) & 2047) as u16;
    let height = (word >> 21) as u16;
    ensure!(width > 0 && height > 0, "LVGL 图片尺寸不能为零");
    let size = |f: Format| {
        4 + f.entries() * 4 + (usize::from(width) * f.bits()).div_ceil(8) * usize::from(height)
    };
    let format = Format::value_variants()
        .iter()
        .copied()
        .find(|&f| {
            f != Format::Auto
                && f.code() == cf
                && (f.native_depth().is_none() || size(f) == bytes.len())
        })
        .with_context(|| format!("LVGL 颜色格式 {cf} 不支持或图片长度与色深不符"))?;
    let palette_entries = format.entries();
    let expected = size(format);
    let rle = format == Format::I8
        && bytes[4..].starts_with(&0x5aa521e0u32.to_le_bytes())
        && (bytes.len() != expected
            || bytes[8..].starts_with(&((((expected - 4) as u32) << 4) | 1).to_le_bytes()));
    let body = if rle {
        let mut raw = Vec::new();
        crate::rle::expand_frame(&bytes[4..], 1, expected - 4, expand.then_some(&mut raw))
            .context("LVGL I8 RLE 负载无效")?;
        Cow::Owned(raw)
    } else {
        ensure!(
            expected == bytes.len(),
            "LVGL 图片长度应为 {expected} 字节，实际为 {}",
            bytes.len()
        );
        Cow::Borrowed(&bytes[4..])
    };
    Ok((
        Info {
            format,
            width,
            height,
            bytes: bytes.len(),
            palette_entries,
            version: 8,
            compression: if rle {
                Compression::Rle
            } else {
                Compression::None
            },
            stride: (usize::from(width) * format.bits()).div_ceil(8) as u16,
            premultiplied: format == Format::Premultiplied,
            user_flags: 0,
        },
        body,
    ))
}

fn header(f: Format, w: u16, h: u16) -> Result<Vec<u8>> {
    ensure!(
        (1..=2047).contains(&w) && (1..=2047).contains(&h),
        "LVGL v8 仅支持 1 至 2047 像素的宽高，输入为 {w}×{h}"
    );
    let word = u32::from(f.code()) | (u32::from(w) << 10) | (u32::from(h) << 21);
    Ok(word.to_le_bytes().to_vec())
}

fn packed(out: &mut Vec<u8>, samples: &[u8], width: usize, bits: usize) {
    if bits == 8 {
        out.extend_from_slice(samples);
        return;
    }
    for row in samples.chunks_exact(width) {
        for group in row.chunks(8 / bits) {
            let mut v = 0u8;
            for (i, &c) in group.iter().enumerate() {
                v |= c << (8 - (i + 1) * bits);
            }
            out.push(v);
        }
    }
}

fn unpacked(bytes: &[u8], w: usize, bits: usize, index: usize) -> u8 {
    let x = index % w;
    let row = (w * bits).div_ceil(8);
    let pos = (index / w) * row + x * bits / 8;
    let mask = (255u16 >> (8 - bits)) as u8;
    (bytes[pos] >> (8 - bits - x * bits % 8)) & mask
}

fn palette_data(f: Format, pic: &Picture, mut palette: Vec<[u8; 4]>, values: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    palette.resize(f.entries(), [255, 255, 255, 0]);
    for [r, g, b, a] in palette {
        out.extend_from_slice(&[b, g, r, a]);
    }
    packed(&mut out, values, pic.width as usize, f.bits());
    out
}

// Preserve the source palette (including duplicate colors and tRNS indices)
// when it fits the chosen bit depth. Expansion to RGBA alone loses these indices.
fn original(
    bytes: &[u8],
    pic: &Picture,
    want: Format,
    helper_palette: bool,
) -> Result<Option<(Format, Vec<u8>)>> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    let mut reader = decoder.read_info()?;
    if reader.info().color_type != png::ColorType::Indexed {
        return Ok(None);
    }
    let palette = reader
        .info()
        .palette
        .as_deref()
        .context("索引 PNG 缺少调色板")?;
    let alpha = reader.info().trns.as_deref().unwrap_or_default();
    let colors = palette
        .chunks_exact(3)
        .enumerate()
        .map(|(i, p)| [p[0], p[1], p[2], alpha.get(i).copied().unwrap_or(255)])
        .collect::<Vec<_>>();
    let f = if want == Format::Auto {
        Format::small(colors.len())
    } else {
        want
    };
    if colors.len() > f.entries()
        || (helper_palette && want != Format::Auto && colors.len() != f.entries())
    {
        return Ok(None);
    }
    let mut raw = vec![0; reader.output_buffer_size().context("PNG 索引数据过大")?];
    let frame = reader.next_frame(&mut raw)?;
    let bits = frame.bit_depth as usize;
    let values = (0..pic.rgba.len() / 4)
        .map(|i| unpacked(&raw, pic.width as usize, bits, i))
        .collect::<Vec<_>>();
    ensure!(
        values.iter().all(|&v| (v as usize) < colors.len()),
        "PNG 索引超出调色板"
    );
    Ok(Some((f, palette_data(f, pic, colors, &values))))
}

fn pixels(
    data: &[u8],
    pic: &Picture,
    want: Format,
    helper_palette: bool,
) -> Result<(Format, Vec<u8>)> {
    if want != Format::Auto && !want.indexed() {
        ensure!(!helper_palette, "--helper-palette 只用于索引色格式");
        return convert(pic, want);
    }
    if crate::picture::is_png(data)
        && let Some(result) = original(data, pic, want, helper_palette)?
    {
        return Ok(result);
    }
    if helper_palette && pic.rgba.chunks_exact(4).any(|p| p[3] != 255) {
        let f = if want == Format::Auto {
            Format::I8
        } else {
            want
        };
        let (colors, indices) = octree::indexed(&pic.rgba, f.entries());
        return Ok((f, palette_data(f, pic, colors, &indices)));
    }
    convert(pic, want)
}

fn convert(pic: &Picture, want: Format) -> Result<(Format, Vec<u8>)> {
    use Format::*;
    let w = pic.width;
    let f = if want == Auto {
        let mut colors = HashSet::new();
        for p in pic.rgba.chunks_exact(4) {
            colors.insert(p);
            if colors.len() > 16 {
                break;
            }
        }
        Format::small(colors.len())
    } else {
        want
    };
    let mut out = Vec::new();
    if f.indexed() {
        let (palette, indices) = quantize::indexed(&pic.rgba, f.entries())?;
        return Ok((f, palette_data(f, pic, palette, &indices)));
    }
    if matches!(f, A1 | A2 | A4 | A8) {
        let values = pic
            .rgba
            .iter()
            .skip(3)
            .step_by(4)
            .map(|a| a >> (8 - f.bits()))
            .collect::<Vec<_>>();
        packed(&mut out, &values, w as usize, f.bits());
        return Ok((f, out));
    }
    for p in pic.rgba.chunks_exact(4) {
        let a = p[3];
        let channels = [p[0], p[1], p[2]];
        let [r, g, b] = match f {
            // Composite over black, preserving opaque channels exactly.
            TrueColor16 | TrueColor32 | Rgb565 | Swapped | Rgb888 | Xrgb8888 | L8 => {
                channels.map(|c| ((u16::from(c) * u16::from(a) + 127) / 255) as u8)
            }
            Premultiplied => channels.map(|c| (u16::from(c) * u16::from(a) / 255) as u8),
            _ => channels,
        };
        match f {
            TrueColorAlpha32 | Argb8888 | Premultiplied => out.extend_from_slice(&[b, g, r, a]),
            TrueColor32 | Xrgb8888 => out.extend_from_slice(&[b, g, r, 255]),
            Rgb888 => out.extend_from_slice(&[b, g, r]),
            Al88 | L8 => {
                out.push(luma(r, g, b));
                if f == Al88 {
                    out.push(a);
                }
            }
            TrueColor16 | TrueColorAlpha16 | Rgb565 | Swapped | Rgb565A8 | Argb8565 => {
                let color =
                    (u16::from(r >> 3) << 11) | (u16::from(g >> 2) << 5) | u16::from(b >> 3);
                let bytes = if f == Swapped {
                    color.to_be_bytes()
                } else {
                    color.to_le_bytes()
                };
                out.extend_from_slice(&bytes);
                if matches!(f, Argb8565 | TrueColorAlpha16) {
                    out.push(a);
                }
            }
            _ => bail!("不支持的 LVGL 目标格式"),
        }
    }
    if f == Rgb565A8 {
        out.extend(pic.rgba.iter().skip(3).step_by(4));
    }
    Ok((f, out))
}

fn luma(r: u8, g: u8, b: u8) -> u8 {
    let linear = |v: u8| {
        let x = f64::from(v) / 255.;
        if x < 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    let y = 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
    let result = if y <= 0.0031308 {
        12.92 * y
    } else {
        1.055 * y.powf(1. / 2.4) - 0.055
    };
    (result * 255.).round() as u8
}

fn decode(input: &[u8]) -> Result<(Info, Picture)> {
    use Format::*;
    let (meta, raw) = payload(input, true)?;
    let f = meta.format;
    let w = meta.width as usize;
    let count = w * meta.height as usize;
    let raw = v9::tighten(&meta, raw);
    let (table, body) = raw.split_at(meta.palette_entries * 4);
    let mut rgba = Vec::with_capacity(count * 4);
    for i in 0..count {
        let p = match f {
            I1 | I2 | I4 | I8 => {
                let index = unpacked(body, w, f.bits(), i) as usize * 4;
                [
                    table[index + 2],
                    table[index + 1],
                    table[index],
                    table[index + 3],
                ]
            }
            A1 | A2 | A4 | A8 => {
                let alpha = unpacked(body, w, f.bits(), i) as u16 * 255 / ((1 << f.bits()) - 1);
                [255, 255, 255, alpha as u8]
            }
            L8 => [body[i], body[i], body[i], 255],
            Al88 => [body[2 * i], body[2 * i], body[2 * i], body[2 * i + 1]],
            Rgb888 => [body[3 * i + 2], body[3 * i + 1], body[3 * i], 255],
            TrueColor32 | TrueColorAlpha32 | Argb8888 | Xrgb8888 | Premultiplied => {
                let v = &body[i * 4..];
                let a = if matches!(f, Xrgb8888 | TrueColor32) {
                    255
                } else {
                    v[3]
                };
                [v[2], v[1], v[0], a]
            }
            TrueColor16 | TrueColorAlpha16 | Rgb565 | Swapped | Rgb565A8 | Argb8565 => {
                let pos = i * if matches!(f, Argb8565 | TrueColorAlpha16) {
                    3
                } else {
                    2
                };
                let pair = [body[pos], body[pos + 1]];
                let v = if f == Swapped {
                    u16::from_be_bytes(pair)
                } else {
                    u16::from_le_bytes(pair)
                };
                let a = match f {
                    Argb8565 | TrueColorAlpha16 => body[pos + 2],
                    Rgb565A8 => body[count * 2 + i],
                    _ => 255,
                };
                [
                    ((v >> 11) * 255 / 31) as u8,
                    (((v >> 5) & 63) * 255 / 63) as u8,
                    ((v & 31) * 255 / 31) as u8,
                    a,
                ]
            }
            Auto => bail!("LVGL 头未指定实际颜色格式"),
        };
        let [r, g, b, a] = p;
        if meta.premultiplied && a != 0 {
            rgba.extend([r, g, b].map(|v| (u16::from(v) * 255 / u16::from(a)).min(255) as u8));
            rgba.push(a);
        } else {
            rgba.extend_from_slice(&p);
        }
    }
    let pic = Picture {
        width: meta.width,
        height: meta.height,
        rgba,
    };
    Ok((meta, pic))
}

/// Convert an existing I8 payload without ever resolving the palette to RGB.
/// Duplicate colors, tRNS alpha, unused slots and frame indices stay intact.
pub(crate) fn transcode(bytes: &[u8], compressed: bool) -> Result<Vec<u8>> {
    let (meta, raw) = payload(bytes, true)?;
    let target = if compressed {
        Compression::Rle
    } else {
        Compression::None
    };
    ensure!(meta.compression != target, "输入已是目标压缩格式");
    if meta.version == 9 {
        return v9::wrap(&meta, &raw, target);
    }
    ensure!(meta.format == Format::I8, ".rle 转换需要 LVGL v8 I8 图片");
    let mut out = bytes[..4].to_vec();
    if !compressed {
        out.extend_from_slice(&raw);
        return Ok(out);
    }
    compress_i8(&mut out, &raw);
    Ok(out)
}

fn compress_i8(out: &mut Vec<u8>, raw: &[u8]) {
    out.extend_from_slice(&0x5aa521e0u32.to_le_bytes());
    out.extend_from_slice(&(((raw.len() as u32) << 4) | 1).to_le_bytes());
    // 134 independent Lua resources use 10-byte runs at packet boundaries.
    // A run detected inside a literal leaves its first byte in that literal.
    let run = |at: usize| {
        raw[at..]
            .iter()
            .take(127)
            .take_while(|&&x| x == raw[at])
            .count()
    };
    let mut at = 0;
    while at < raw.len() {
        let mut n = run(at);
        if n >= 10 {
            out.extend_from_slice(&[n as u8, raw[at]]);
        } else {
            while at + n < raw.len() && n < 127 {
                let next = run(at + n);
                if next >= 12 {
                    n += 1;
                    break;
                }
                n += next.min(127 - n);
            }
            out.push(0x80 | n as u8);
            out.extend_from_slice(&raw[at..at + n]);
        }
        at += n;
    }
}
