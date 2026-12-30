//! Image blocks for the sectioned format. Compressed lists have a size vector
//! before the payload. Frames in a list have no alignment gaps.
use crate::profiles::Encoding;
use crate::{files, lvgl::quantize, picture::Picture};
use anyhow::{Result, ensure};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Choice {
    Fixed,
    Native,
    WithPalette,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Codec {
    format: u8,
    compression: u8,
    choice: Choice,
}

impl Codec {
    pub fn new(encoding: Encoding) -> Self {
        let (format, compression) = match encoding {
            Encoding::Bgra => (0, 0),
            Encoding::BgraRle => (0, 4),
            Encoding::Rgb565a8Raw => (6, 0),
            Encoding::Rgb565a8Rle => (6, 4),
            Encoding::I8Rle => (0x10, 4),
            Encoding::I8Raw => (0x10, 0),
        };
        Self {
            format,
            compression,
            choice: Choice::Fixed,
        }
    }

    /// Global tint changes the I8 RLE flag, not the pixel stream.
    pub fn recolor() -> Self {
        Self {
            compression: 5,
            ..Self::new(Encoding::I8Rle)
        }
    }

    // A single image block can declare only one codec. Keep both
    // candidates until all frames have been read, including repeated ones.
    pub fn adaptive(device_encoding: Encoding) -> Self {
        Self {
            choice: Choice::WithPalette,
            ..Self::new(device_encoding.native(true))
        }
    }

    // FPRJ standard layout keeps the native pixel type. Only change
    // compression on models whose default would store uncompressed BGRA.
    pub fn standard(encoding: Encoding) -> Self {
        if encoding == Encoding::Bgra {
            Self {
                choice: Choice::Native,
                ..Self::new(Encoding::BgraRle)
            }
        } else {
            Self::new(encoding)
        }
    }

    pub fn exact_palette(self, img: &Picture, truecolor_tile: bool) -> Result<Option<Vec<u8>>> {
        // RGB565 rounds before mixing, while I8 can blend from the
        // original 8-bit channels. Switching midway leaves a visible seam.
        if self.choice != Choice::WithPalette || (truecolor_tile && self.format == 6) {
            return Ok(None);
        }
        let mut colors = HashMap::new();
        let mut data = vec![0u8; 1024];
        data.reserve(img.rgba.len() / 4);
        for px in img.rgba.chunks_exact(4) {
            let next = colors.len();
            let index = match colors.entry(px) {
                std::collections::hash_map::Entry::Occupied(c) => *c.get(),
                std::collections::hash_map::Entry::Vacant(c) => {
                    let Ok(slot) = u8::try_from(next) else {
                        return Ok(None);
                    };
                    data[4 * next..4 * next + 4].copy_from_slice(&[px[2], px[1], px[0], px[3]]);
                    *c.insert(slot)
                }
            };
            data.push(index);
        }
        rle(&data, 1, true).map(Some)
    }

    pub fn choose<'a>(
        self,
        frames: impl Iterator<Item = (&'a [u8], Option<&'a [u8]>)>,
        size: (u16, u16),
        list: bool,
    ) -> Result<Vec<u8>> {
        let (native, palette): (Vec<_>, Vec<_>) = frames.unzip();
        if self.choice == Choice::Fixed {
            return self.block(size, &native, list);
        }
        let packed_len = |data: &[&[u8]]| {
            data.iter().map(|f| f.len()).sum::<usize>() + if list { 4 * data.len() } else { 0 }
        };
        let pixels = usize::from(size.0) * usize::from(size.1);
        let raw_len = pixels * 4 * native.len();
        let compressed = packed_len(&native);
        if self.choice == Choice::WithPalette
            && let Some(indexed) = palette.into_iter().collect::<Option<Vec<_>>>()
        {
            // On RGB565 targets the lossless palette takes precedence over size.
            if self.format == 6 || packed_len(&indexed) < compressed.min(raw_len) {
                return Self::new(Encoding::I8Rle).block(size, &indexed, list);
            }
        }
        // Keep only compressed candidates in the frame cache. If compression
        // increases the size, materialize the final raw block in one pass.
        if self.format == 0 && compressed > raw_len {
            ensure!(raw_len <= files::MAX_FACE, "图集尺寸过大");
            let mut out = Self::new(Encoding::Bgra).header(size, native.len(), list, raw_len)?;
            for frame in native {
                crate::rle::expand_frame(frame, 4, pixels, Some(&mut out))?;
            }
            return Ok(out);
        }
        self.block(size, &native, list)
    }

    fn header(self, size: (u16, u16), count: usize, list: bool, total: usize) -> Result<Vec<u8>> {
        let mut bytes = vec![0; 12];
        bytes[0] = self.format;
        if list {
            bytes[1] = count.try_into()?;
            bytes[2] = self.compression;
        } else {
            bytes[1] = self.compression;
        }
        bytes[4..6].copy_from_slice(&size.0.to_le_bytes());
        bytes[6..8].copy_from_slice(&size.1.to_le_bytes());
        bytes[8..12].copy_from_slice(&(total as u32).to_le_bytes());
        Ok(bytes)
    }

    fn block(self, size: (u16, u16), frames: &[&[u8]], list: bool) -> Result<Vec<u8>> {
        let total = frames
            .iter()
            .try_fold(0usize, |len, f| len.checked_add(f.len()))
            .ok_or_else(|| anyhow::anyhow!("图集长度溢出"))?;
        ensure!(total <= files::MAX_FACE, "图集尺寸过大");
        let mut bytes = self.header(size, frames.len(), list, total)?;
        if list && self.compression != 0 {
            for frame in frames {
                bytes.extend_from_slice(&(frame.len() as u32).to_le_bytes());
            }
        }
        for frame in frames {
            bytes.extend_from_slice(frame);
        }
        Ok(bytes)
    }

    /// An image-valued page background leaves the unused canvas black.
    /// A flat black pixel is exact even in native RGB565.
    pub fn black_background(self) -> Result<Vec<u8>> {
        let image = Picture {
            width: 2,
            height: 2,
            rgba: [0, 0, 0, 255].repeat(4),
        };
        let data = self.encode(&image)?;
        self.choose(std::iter::once((data.as_slice(), None)), (2, 2), false)
    }

    pub fn encode(self, img: &Picture) -> Result<Vec<u8>> {
        if self.format == 0x10 {
            let pixels = indexed(img)?;
            return if self.compression == 0 {
                Ok(pixels)
            } else {
                rle(&pixels, 1, true)
            };
        }
        let stride = if self.format == 6 { 3 } else { 4 };
        let mut raw = Vec::with_capacity(img.rgba.len() / 4 * stride);
        for px in img.rgba.chunks_exact(4) {
            let [r, g, b, a] = [px[0], px[1], px[2], px[3]];
            if self.format == 0 {
                raw.extend_from_slice(&[b, g, r, a]);
            } else {
                // Match the firmware's conversion of I8 palette entries.
                // Flooring the ramp darkens truecolor layers on n66.
                let channel = |v: u8, max: u16| (u16::from(v) * max + 127) / 255;
                let c = channel(r, 31) << 11 | channel(g, 63) << 5 | channel(b, 31);
                raw.extend_from_slice(&c.to_le_bytes());
                raw.push(a);
            }
        }
        if self.compression == 0 {
            return Ok(raw);
        }
        rle(&raw, stride, self.choice != Choice::Fixed)
    }
}

fn indexed(img: &Picture) -> Result<Vec<u8>> {
    let (palette, indices) = quantize::indexed(&img.rgba, 256)?;
    let mut raw = Vec::with_capacity(1024 + indices.len());
    for [r, g, b, a] in palette {
        raw.extend_from_slice(&[b, g, r, a]);
    }
    raw.resize(1024, 0);
    raw.extend_from_slice(&indices);
    Ok(raw)
}

fn rle(data: &[u8], stride: usize, group_literals: bool) -> Result<Vec<u8>> {
    let mut result = Vec::new();
    result.extend_from_slice(&0x5aa521e0u32.to_le_bytes());
    result.extend_from_slice(&(((data.len() as u32) << 4) | stride as u32).to_le_bytes());
    crate::rle::append(&mut result, data, stride, group_literals)?;
    Ok(result)
}
