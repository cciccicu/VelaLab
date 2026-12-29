//! Decorated rects are ordinary images. Keep border and fill inside the
//! authored box, so layout, hit testing and native rotation need no adjustment.
use super::{
    length::{Length, Viewport},
    style::{Paint, Style},
};
use crate::{
    engine::model::{ImageRef, Page, Shade},
    files,
    picture::Picture,
};
use anyhow::{Context, Result, ensure};

#[derive(Clone)]
pub(super) struct Border {
    width: Length,
    ink: Paint,
}

impl Border {
    pub fn parse(s: &str, viewport: Viewport) -> Result<Self> {
        let (head, color) = s
            .rsplit_once(char::is_whitespace)
            .context("border 需要宽度、solid 和颜色")?;
        let (width, kind) = head
            .trim_end()
            .rsplit_once(char::is_whitespace)
            .context("border 需要宽度和 solid")?;
        ensure!(kind == "solid", "border 仅支持 solid");
        Ok(Self {
            width: viewport.length(width)?,
            ink: Paint::parse(color)?,
        })
    }
}

// Horizontal sampling is exact for each of eight vertical subpixel rows.
// Work out the left edge once per row, then reflect it for the right edge.
struct Edge([f64; 8]);

impl Edge {
    fn at(y: u16, height: u16, radii: (f64, f64), inset: f64) -> Self {
        let rx = (radii.0 - inset).max(0.);
        let ry = (radii.1 - inset).max(0.);
        let row = f64::from(y.min(height - 1 - y)) - inset;
        if row >= ry {
            return Self([inset; 8]);
        }
        // The central pixel of an odd-sized box straddles the mirror axis.
        // Sample its first half twice rather than running past the midpoint.
        let span = if y == height - 1 - y { 0.5 } else { 1. };
        Self(std::array::from_fn(|i| {
            let d = row + span * (i as f64 + 0.5) / 8.;
            if d < 0. {
                return f64::INFINITY;
            }
            if d >= ry {
                return inset;
            }
            let dy = 1. - d / ry;
            inset + rx * (1. - (1. - dy * dy).sqrt())
        }))
    }

    fn coverage(&self, x: f64, span: f64) -> f64 {
        if x >= self.0[0] {
            return 1.;
        }
        if x + span <= self.0[7] {
            return 0.;
        }
        self.0
            .iter()
            .map(|start| ((x + span - start) / span).clamp(0., 1.))
            .sum::<f64>()
            / 8.
    }
}

fn corners(length: &Length, w: f64, h: f64) -> Result<(f64, f64)> {
    let (x, y) = (length.of(w), length.of(h));
    ensure!(
        x.is_finite() && y.is_finite() && x >= 0. && y >= 0.,
        "border-radius 应为非负长度"
    );
    if x == 0. || y == 0. {
        return Ok((0., 0.));
    }
    // Percentage radii are elliptical. When corners meet, reduce both
    // radii by the same factor so an oversized pixel radius makes a pill.
    let scale = (w / 2. / x).min(h / 2. / y).min(1.);
    Ok((x * scale, y * scale))
}

impl Style {
    pub fn rectangle(&self, page: &mut Page, (width, height): (u16, u16)) -> Result<ImageRef> {
        let (w, h) = (f64::from(width), f64::from(height));
        let radii = corners(&self.radius, w, h)?;
        let fill = self.background;
        let gradient = self.gradient.as_ref();
        let border = self.border.as_ref();
        ensure!(
            gradient.is_none() || fill.is_none(),
            "rect 的 background-image 和 background-color 只能选一个"
        );
        ensure!(
            fill.is_some() || border.is_some() || gradient.is_some(),
            "rect 需要 background-color、background-image 或 border"
        );
        if let Some(color) = fill
            && border.is_none()
            && radii == (0., 0.)
        {
            return page.solid_box(width, height, &color.ink(), self.alpha);
        }
        if let Some(colors) = gradient
            && border.is_none()
            && radii == (0., 0.)
            && self.alpha == 255
        {
            return page.add_picture(colors.picture((width, height))?);
        }
        let sample = gradient.map(|g| g.sampler((width, height)));
        let mut thickness = 0.;
        let mut stroke = [0; 4];
        if let Some(border) = border {
            thickness = border.width.of(w.min(h));
            ensure!(
                thickness > 0. && thickness.is_finite() && thickness <= w.min(h) / 2.,
                "border 宽度应为正数，不能超过短边的一半"
            );
            ensure!(
                fill.is_none_or(|color| color.shade() == border.ink.shade())
                    && (gradient.is_none() || border.ink.shade() == Shade::Original),
                "同一矩形的边框和填充不能混合 palette 与固定色，请分成两层"
            );
            stroke = border.ink.rgba(255);
        }
        let shade = fill
            .or_else(|| border.map(|b| b.ink))
            .map_or(Shade::Original, Paint::shade);
        let solid = fill.map(|p| p.rgba(255));
        let pixels = files::pixels(width.into(), height.into())?;
        let mut rgba = Vec::with_capacity(pixels * 4);
        for y in 0..height {
            let outer = Edge::at(y, height, radii, 0.);
            let inner = border.map(|_| Edge::at(y, height, radii, thickness));
            for x in 0..width {
                let d = f64::from(x.min(width - 1 - x));
                let span = if x == width - 1 - x { 0.5 } else { 1. };
                let area = outer.coverage(d, span);
                let center = inner
                    .as_ref()
                    .map_or(area, |line| line.coverage(d, span))
                    .min(area);
                // One opacity for the entire box. The two disjoint samples
                // meet on the inner contour and must not leave an alpha seam.
                let rim = area - center;
                let face = solid.or_else(|| sample.as_ref().map(|at| at(x, y)));
                let alpha = if face.is_some() { area } else { rim };
                if alpha == 0. {
                    rgba.extend_from_slice(&[0; 4]);
                    continue;
                }
                let mut pixel = stroke;
                if let Some(color) = face {
                    for i in 0..3 {
                        pixel[i] = ((f64::from(color[i]) * center + f64::from(stroke[i]) * rim)
                            / alpha)
                            .round() as u8;
                    }
                }
                pixel[3] = (alpha * f64::from(self.alpha)).round() as u8;
                rgba.extend_from_slice(&pixel);
            }
        }
        page.intern(
            Picture {
                width,
                height,
                rgba,
            },
            shade,
        )
    }
}
