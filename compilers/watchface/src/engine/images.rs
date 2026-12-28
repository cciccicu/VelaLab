//! Image blocks for the sectioned format. Compressed lists have a size vector
//! before the payload. Frames in a list have no alignment gaps.
use crate::profiles::Encoding;
use crate::{files, lvgl::quantize, picture::Picture};
use anyhow::{Result, ensure};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Codec {
    format: u8,
    compression: u8,
    adaptive: bool,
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
            adaptive: false,
        }
    }

    // A single image block can declare only one codec. Keep both
    // candidates until all frames have been read, including repeated ones.
    pub fn adaptive(device_encoding: Encoding) -> Self {
        Self {
            adaptive: true,
            ..Self::new(device_encoding.native(true))
        }
    }

    pub fn exact_palette(self, img: &Picture) -> Option<Vec<u8>> {
        if !self.adaptive {
            return None;
        }
        let mut colors = HashMap::new();
        let mut data = vec![0u8; 1024];
        data.reserve(img.rgba.len() / 4);
        for px in img.rgba.chunks_exact(4) {
            let next = colors.len();
            let index = match colors.entry(px) {
                std::collections::hash_map::Entry::Occupied(c) => *c.get(),
                std::collections::hash_map::Entry::Vacant(c) => {
                    let slot = u8::try_from(next).ok()?;
                    data[4 * next..4 * next + 4].copy_from_slice(&[px[2], px[1], px[0], px[3]]);
                    *c.insert(slot)
                }
            };
            data.push(index);
        }
        Some(rle(&data, 1, true))
    }

    pub fn choose<'a>(
        self,
        frames: impl Iterator<Item = (&'a [u8], Option<&'a [u8]>)>,
        size: (u16, u16),
        list: bool,
    ) -> Result<Vec<u8>> {
        let (native, palette): (Vec<_>, Vec<_>) = frames.unzip();
        if self.adaptive
            && let Some(indexed) = palette.into_iter().collect::<Option<Vec<_>>>()
        {
            let len = |data: &[&[u8]]| data.iter().map(|f| f.len()).sum::<usize>();
            // I8 preserves eight-bit channels on devices where the only
            // available true-color storage is RGB565 + alpha.
            if self.format == 6 || len(&indexed) < len(&native) {
                return Self::new(Encoding::I8Rle).block(size, &indexed, list);
            }
        }
        self.block(size, &native, list)
    }

    fn block(self, size: (u16, u16), frames: &[&[u8]], list: bool) -> Result<Vec<u8>> {
        let mut bytes = vec![0; 12];
        bytes[0] = self.format;
        if list {
            bytes[1] = frames.len().try_into()?;
            bytes[2] = self.compression;
        } else {
            bytes[1] = self.compression;
        }
        bytes[4..6].copy_from_slice(&size.0.to_le_bytes());
        bytes[6..8].copy_from_slice(&size.1.to_le_bytes());
        let total = frames
            .iter()
            .try_fold(0usize, |len, f| len.checked_add(f.len()))
            .ok_or_else(|| anyhow::anyhow!("图集长度溢出"))?;
        ensure!(total <= files::MAX_FACE, "图集尺寸过大");
        bytes[8..12].copy_from_slice(&(total as u32).to_le_bytes());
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

    pub fn encode(self, img: &Picture) -> Result<Vec<u8>> {
        if self.format == 0x10 {
            let pixels = indexed(img);
            return Ok(if self.compression == 0 {
                pixels
            } else {
                rle(&pixels, 1, true)
            });
        }
        let stride = if self.format == 6 { 3 } else { 4 };
        let mut raw = Vec::with_capacity(img.rgba.len() / 4 * stride);
        for px in img.rgba.chunks_exact(4) {
            let [r, g, b, a] = [px[0], px[1], px[2], px[3]];
            if self.format == 0 {
                raw.extend_from_slice(&[b, g, r, a]);
            } else {
                // The EasyFace ramp changes at 9,17,25 etc. (scale, not truncation).
                let c = (u16::from(r) * 31 / 255) << 11
                    | (u16::from(g) * 63 / 255) << 5
                    | (u16::from(b) * 31 / 255);
                raw.extend_from_slice(&c.to_le_bytes());
                raw.push(a);
            }
        }
        if self.compression == 0 {
            return Ok(raw);
        }
        Ok(rle(&raw, stride, self.adaptive))
    }
}

pub(super) fn indexed(img: &Picture) -> Vec<u8> {
    let (palette, indices) = quantize::indexed(&img.rgba, 256);
    let mut raw = Vec::with_capacity(1024 + indices.len());
    for [r, g, b, a] in palette {
        raw.extend_from_slice(&[b, g, r, a]);
    }
    raw.resize(1024, 0);
    raw.extend_from_slice(&indices);
    raw
}

fn rle(data: &[u8], stride: usize, group_literals: bool) -> Vec<u8> {
    let mut result = Vec::new();
    result.extend_from_slice(&0x5aa521e0u32.to_le_bytes());
    result.extend_from_slice(&(((data.len() as u32) << 4) | stride as u32).to_le_bytes());
    crate::rle::append(&mut result, data, stride, group_literals);
    result
}
