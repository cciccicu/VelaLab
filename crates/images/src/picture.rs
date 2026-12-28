//! PNG is decoded in unassociated RGBA. The runtime encodings keep RGB even
//! when alpha is zero, so compositing or premultiplication here would lose data.
use super::files;
use anyhow::{Context, Result, ensure};
use png::{ColorType, Decoder, Transformations};
use std::{io::Cursor, path::Path};

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Picture {
    pub width: u16,
    pub height: u16,
    pub rgba: Vec<u8>,
}

impl Picture {
    pub fn load(path: &Path) -> Result<Self> {
        let bytes = files::read(path, files::MAX_PNG)?;
        Self::decode(&bytes).with_context(|| format!("解析 PNG {} 失败", path.display()))
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let mut reader = Self::png_reader(bytes)?;
        ensure!(
            reader.info().animation_control.is_none(),
            "静态控件不接受 APNG。请用 Shape=41 和 v:animation"
        );
        let picture = Self::next_png(&mut reader)?;
        reader.finish()?;
        Ok(picture)
    }

    pub fn png_reader(bytes: &[u8]) -> Result<png::Reader<Cursor<&[u8]>>> {
        let mut decoder = Decoder::new(Cursor::new(bytes));
        decoder.set_ignore_text_chunk(true);
        decoder.set_ignore_iccp_chunk(true);
        decoder.set_limits(png::Limits {
            bytes: 64 * 1024 * 1024,
        });
        // Expand PLTE, tRNS and sub-byte grayscale samples. Keep 16-bit
        // channels until we can rescale them as EasyFace does.
        decoder.set_transformations(Transformations::EXPAND);
        let reader = decoder.read_info()?;
        files::pixels(reader.info().width, reader.info().height)?;
        Ok(reader)
    }

    pub fn next_png(reader: &mut png::Reader<Cursor<&[u8]>>) -> Result<Self> {
        // The decoder needs room for the canvas but writes a packed subframe.
        let mut buf = vec![0; reader.output_buffer_size().context("PNG 像素缓冲区过大")?];
        let frame = reader.next_frame(&mut buf)?;
        buf.truncate(frame.buffer_size());
        let (w, h) = (frame.width, frame.height);
        let pixels = files::pixels(w, h)?;
        if frame.bit_depth == png::BitDepth::Sixteen {
            // Equivalent to round(sample * 255 / 65535); using the high byte
            // alone gives a different alpha and RGB for values such as 255.
            for i in 0..buf.len() / 2 {
                let v = u16::from_be_bytes([buf[2 * i], buf[2 * i + 1]]);
                buf[i] = ((u32::from(v) + 128) / 257) as u8;
            }
            buf.truncate(buf.len() / 2);
        }
        let rgba = match frame.color_type {
            ColorType::Rgba => buf,
            ColorType::Rgb => buf
                .chunks_exact(3)
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect(),
            ColorType::Grayscale => buf.iter().flat_map(|&v| [v, v, v, 255]).collect(),
            ColorType::GrayscaleAlpha => buf
                .chunks_exact(2)
                .flat_map(|p| [p[0], p[0], p[0], p[1]])
                .collect(),
            ColorType::Indexed => anyhow::bail!("PNG 调色板未展开"),
        };
        ensure!(rgba.len() == pixels * 4, "PNG 像素长度与尺寸不符");
        Ok(Self {
            width: w as u16,
            height: h as u16,
            rgba,
        })
    }
}

pub fn png_bytes(width: u16, height: u16, rgba: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![];
    let mut encoder = png::Encoder::new(&mut out, width.into(), height.into());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgba)?;
    writer.finish()?;
    Ok(out)
}
