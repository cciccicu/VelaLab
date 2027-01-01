//! Shared measuring and compositing for sheet glyphs, words and curved fields.
use super::{Area, Typesetting};
use crate::{files, picture::Picture};
use ab_glyph::{Font, Glyph, OutlinedGlyph, PxScale, ScaleFont, point};
use anyhow::{Context, Result, ensure};

pub(super) fn shape<F: Font>(
    face: &impl ScaleFont<F>,
    text: &str,
    spacing: i8,
) -> Result<(f32, Vec<(char, Glyph)>)> {
    let mut pen = 0f32;
    let mut previous = None;
    let mut run = Vec::new();
    for ch in text.chars() {
        let mut glyph = face.scaled_glyph(ch);
        let id = glyph.id;
        ensure!(id.0 != 0, "字体缺少字符 {ch:?}");
        if let Some(prev) = previous {
            pen += face.kern(prev, id) + f32::from(spacing);
            ensure!(pen >= 0., "Spacing 导致文字反向排列");
        }
        glyph.position = point(pen, 0.);
        previous = Some(id);
        pen += face.h_advance(id);
        ensure!(
            pen.is_finite() && pen.abs() <= 65535.,
            "文字过宽或字体度量无效"
        );
        if !ch.is_whitespace() {
            run.push((ch, glyph));
        }
    }

    Ok((pen, run))
}

pub(super) fn paint(
    (width, height): (u16, u16),
    (x0, baseline): (i32, i32),
    color: [u8; 4],
    glyphs: Vec<OutlinedGlyph>,
) -> Result<Picture> {
    let (w, h) = (i32::from(width), i32::from(height));
    let pixels = files::pixels(width.into(), height.into())?;
    let mut rgba = vec![0; pixels * 4];
    for g in glyphs {
        let bounds = g.px_bounds();
        let left = x0 + bounds.min.x as i32;
        let start = baseline + bounds.min.y as i32;
        ensure!(
            left >= 0
                && start >= 0
                && x0 + bounds.max.x as i32 <= w
                && baseline + bounds.max.y as i32 <= h,
            "文字轮廓超出画布"
        );
        g.draw(|x, y, c| {
            let index =
                ((start as usize + y as usize) * w as usize + left as usize + x as usize) * 4;
            let pixel = &mut rgba[index..index + 4];
            let alpha = (c * f32::from(color[3])).round() as u8;
            if alpha != 0 {
                pixel[..3].copy_from_slice(&color[..3]);
                let old = u16::from(pixel[3]);
                pixel[3] = alpha + ((old * (255 - u16::from(alpha)) + 127) / 255) as u8;
            }
        });
    }

    Ok(Picture {
        width,
        height,
        rgba,
    })
}

struct Line {
    glyphs: Vec<OutlinedGlyph>,
    left: i32,
    width: i32,
}

pub(super) struct Sheet {
    pub frames: Vec<Picture>,
    /// Layout width and bitmap origin relative to the requested box.
    pub width: u16,
    pub offset: (i16, i16),
}

// Measure all states together, giving them the same baseline and canvas.
// Use actual glyph bearings as well as advance widths, including spaces.
pub(super) fn render(
    font: &impl Font,
    size: u16,
    color: [u8; 4],
    labels: &[String],
    style: Typesetting,
    uniform: impl IntoIterator<Item = std::ops::Range<usize>>,
) -> Result<Sheet> {
    let Typesetting {
        area,
        align,
        angle,
        spacing,
    } = style;
    let face = font.as_scaled(PxScale::from(f32::from(size)));
    let (width, height) = area.dimensions(size)?;
    let (mut top, mut bottom) = (0, 0);
    let mut lines = Vec::with_capacity(labels.len());
    for text in labels {
        let (pen, run) = shape(&face, text, spacing)?;
        let (mut left, mut right) = (0, 0);
        let arc = area.baseline(size, pen, (face.ascent() + face.descent()) * 0.5, align)?;
        if let Some(a) = &arc {
            right = (2. * a.center) as i32;
            bottom = bottom.max(right);
        }
        let mut glyphs = Vec::with_capacity(run.len());
        for (ch, glyph) in run {
            let g = if let Some(a) = &arc {
                a.glyph(font, glyph, face.scale_factor())?
            } else if angle != 0 {
                super::curve::straight(font, glyph, face.scale_factor(), pen, angle)?
            } else {
                font.outline_glyph(glyph)
                    .with_context(|| format!("字符 {ch:?} 没有可用轮廓"))?
            };
            let r = g.px_bounds();
            ensure!(
                [r.min.x, r.max.x, r.min.y, r.max.y]
                    .iter()
                    .all(|v| v.is_finite() && v.abs() <= 65535.),
                "字符 {ch:?} 边界无效"
            );
            left = left.min(r.min.x as i32);
            right = right.max(r.max.x as i32);
            top = top.min(r.min.y as i32);
            bottom = bottom.max(r.max.y as i32);
            glyphs.push(g);
        }
        if arc.is_none() && angle == 0 {
            right = right.max(pen.ceil() as i32);
        }
        let width = right - left;
        lines.push(Line {
            glyphs,
            left,
            width,
        });
    }
    // Overflow moves the bitmap, not the layout box. Arc frames share
    // a fixed centre even if just one glyph extends past the circle.
    let ink = bottom - top;
    let h = i32::from(height).max(ink);
    let (layout_width, dx, dy) = if matches!(area, Area::Arc { .. }) {
        let left = lines.iter().map(|l| l.left).min().unwrap_or(0);
        let right = lines.iter().map(|l| l.left + l.width).max().unwrap_or(0);
        for line in &mut lines {
            line.left = left;
            line.width = right - left;
        }
        (width, left, top)
    } else {
        let longest = lines.iter().map(|l| l.width).max().unwrap_or(0);
        let width = if width == 0 {
            u16::try_from(longest).context("文字宽度溢出")?
        } else {
            width
        };
        let dx = align.offset((i32::from(width) - longest).min(0));
        let dy = if height == 0 {
            0
        } else {
            (i32::from(height) - h) / 2
        };
        (width, dx, dy)
    };
    // Every group shares a native atlas width. Keep separate groups
    // independent, so WWW never widens the digits in an adjacent clock.
    let mut widths: Vec<_> = lines.iter().map(|line| line.width).collect();
    for group in uniform {
        let cells = &mut widths[group];
        let longest = cells.iter().copied().max().unwrap_or(0);
        cells.fill(longest.max(i32::from(width)));
    }
    let height = h.try_into().context("文字高度溢出")?;
    let mut allocated = 0;
    let baseline = (h - ink) / 2 - top;
    let mut result = vec![];
    for (line, w) in lines.into_iter().zip(widths) {
        let width = w.try_into().context("文字宽度溢出")?;
        let pixels = files::pixels(u32::from(width), u32::from(height))?;
        allocated += pixels * 4;
        ensure!(
            allocated <= files::MAX_FACE / 2,
            "生成的文字图集超过 128 MiB"
        );
        let x0 = align.offset(w - line.width) - line.left;
        result.push(paint((width, height), (x0, baseline), color, line.glyphs)?);
    }
    Ok(Sheet {
        width: layout_width,
        frames: result,
        offset: (
            dx.try_into().context("文字 X 溢出")?,
            dy.try_into().context("文字 Y 溢出")?,
        ),
    })
}
