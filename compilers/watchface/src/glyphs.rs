//! Authoring-time glyph rasterization and EasyFace bitmap list generation.
use crate::{files, picture::png_bytes, raster_font};
use anyhow::{Context, Result};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Serialize)]
pub struct GlyphSheet {
    pub output: PathBuf,
    pub chars: String,
    pub width: u16,
    pub height: u16,
    pub baseline: i32,
    pub bitmap_list: String,
}

pub fn render_glyphs(
    font: &Path,
    output: &Path,
    size: u16,
    chars: &str,
    color: &str,
) -> Result<GlyphSheet> {
    let face = raster_font::open(font, size)?;
    let (glyphs, baseline) = raster_font::sheet(&face, size, color, chars)?;
    let width = glyphs[0].width;
    let height = glyphs[0].height;
    // Emit a BitmapList that can be pasted directly into an EasyFace
    // project when the destination is e.g. <project>/images/clock.
    let absolute = std::path::absolute(output)?;
    let prefix = absolute
        .ancestors()
        .find(|dir| {
            dir.file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("images"))
        })
        .and_then(|dir| absolute.strip_prefix(dir).ok())
        .unwrap_or(Path::new(""));
    files::new_directory(output, |stage| {
        let mut names = Vec::new();
        for (index, image) in glyphs.iter().enumerate() {
            let name = format!("{index:03}.png");
            fs::write(stage.join(&name), png_bytes(width, height, &image.rgba)?)?;
            let relative = prefix.join(&name);
            let item = relative
                .to_str()
                .context("字形目录名不是 UTF-8")?
                .replace('\\', "/");
            files::relative_name(&item)?;
            names.push(item);
        }
        Ok(GlyphSheet {
            output: output.to_owned(),
            chars: chars.to_owned(),
            width,
            height,
            baseline,
            bitmap_list: names.join("|"),
        })
    })
}
