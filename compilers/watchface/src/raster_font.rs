//! Shared offline rasterizer for the glyphs CLI and project digit lists.
use super::{files, picture::Picture};
use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use anyhow::{Context, Result, ensure};
use std::path::Path;

pub fn rgba(color: &str) -> Result<[u8; 4]> {
    let color = color.strip_prefix('#').unwrap_or(color);
    ensure!(
        matches!(color.len(), 6 | 8) && color.bytes().all(|c| c.is_ascii_hexdigit()),
        "颜色应为 RRGGBB 或 RRGGBBAA"
    );
    let rgba = u32::from_str_radix(color, 16)?;
    Ok(if color.len() == 6 {
        ((rgba << 8) | 255).to_be_bytes()
    } else {
        rgba.to_be_bytes()
    })
}

pub fn open(font_path: &Path, size: u16) -> Result<FontVec> {
    ensure!((1..=1024).contains(&size), "字号应为 1..1024 像素");
    load(font_path)
}

pub(crate) fn load(font_path: &Path) -> Result<FontVec> {
    let bytes = files::read(font_path, 64 * 1024 * 1024)?;
    FontVec::try_from_vec(bytes).with_context(|| format!("字体无效 {}", font_path.display()))
}

pub fn sheet(font: &FontVec, size: u16, color: &str, chars: &str) -> Result<(Vec<Picture>, i32)> {
    let face = font.as_scaled(PxScale::from(f32::from(size)));
    let [r, g, b, a] = rgba(color)?;
    ensure!(
        (1..=255).contains(&chars.chars().count()),
        "需要 1 至 255 个字符"
    );
    let mut top = 0;
    let mut bottom = 0;
    let mut width = 0;
    let mut outlines = Vec::new();
    for ch in chars.chars() {
        let glyph = face.scaled_glyph(ch);
        ensure!(glyph.id.0 != 0, "字体缺少字符 {ch:?}");
        let outline = font
            .outline_glyph(glyph)
            .with_context(|| format!("字符 {ch:?} 无有效轮廓"))?;
        let bounds = outline.px_bounds();
        ensure!(
            bounds.min.y.is_finite()
                && bounds.max.y.is_finite()
                && bounds.width() > 0.0
                && bounds.width() <= 4096.0
                && bounds.min.y >= -4096.0
                && bounds.max.y <= 4096.0,
            "字符 {ch:?} 边界无效"
        );
        top = top.min(bounds.min.y as i32);
        bottom = bottom.max(bounds.max.y as i32);
        width = width.max(bounds.width() as usize);
        outlines.push(outline);
    }
    let height = (bottom - top) as usize;
    let pixels = files::pixels(width as u32, height as u32)?;

    ensure!(
        pixels * 4 * outlines.len() <= files::MAX_FACE,
        "字形图集总尺寸超过限制"
    );
    let mut glyphs = Vec::new();
    for glyph in outlines {
        let mut buffer = vec![0u8; pixels * 4];
        let bounds = glyph.px_bounds();
        let left = (width - bounds.width() as usize) / 2;
        let start_y = (bounds.min.y as i32 - top) as usize;
        glyph.draw(|x, y, coverage| {
            let i = ((start_y + y as usize) * width + left + x as usize) * 4;
            if let Some(px) = buffer.get_mut(i..i + 4) {
                px.copy_from_slice(&[r, g, b, (coverage * f32::from(a)).round() as u8]);
            }
        });

        glyphs.push(Picture {
            width: width as u16,
            height: height as u16,
            rgba: buffer,
        });
    }
    Ok((glyphs, -top))
}
