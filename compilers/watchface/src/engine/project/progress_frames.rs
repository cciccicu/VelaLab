//! Explicit integer samples for screen formats without a progress record.
//! Coordinates are local to the widget. The brush is constant or a PNG the
//! size of the canvas. Four subpixel samples preserve anti-aliased edges.
use super::{Kind, Page};
use crate::engine::{assets::Images, files, picture::Picture};
use anyhow::{Context, Result, ensure};

type Point = (f64, f64);

enum Span {
    Line {
        end: Point,
        length_squared: f64,
    },
    Arc {
        radius: f64,
        start: f64,
        sweep: f64,
        first: Point,
        last: Point,
    },
}

struct Stroke {
    half: f64,
    round: bool,
    span: Span,
}

fn squared((x, y): Point) -> f64 {
    x * x + y * y
}

impl Stroke {
    fn covers(&self, p: Point) -> bool {
        let r2 = self.half * self.half;
        match self.span {
            Span::Line {
                end: (a, b),
                length_squared,
            } => {
                let t = (p.0 * a + p.1 * b) / length_squared;
                if !self.round && !(0.0..=1.0).contains(&t) {
                    return false;
                }
                let t = t.clamp(0., 1.);
                squared((p.0 - a * t, p.1 - b * t)) <= r2
            }
            Span::Arc {
                radius,
                start,
                sweep,
                first,
                last,
            } => {
                let d = squared(p);
                if d > (radius + self.half).powi(2) || d < (radius - self.half).max(0.).powi(2) {
                    return false;
                }
                let theta = p.0.atan2(-p.1).to_degrees();
                let angle = ((theta - start) * sweep.signum()).rem_euclid(360.);
                angle <= sweep.abs()
                    || self.round
                        && [first, last]
                            .iter()
                            .any(|&(x, y)| squared((p.0 - x, p.1 - y)) <= r2)
            }
        }
    }

    fn coverage(&self, (x, y): Point) -> u32 {
        let mut samples = 0;
        for dx in [0.25, 0.75] {
            for dy in [0.25, 0.75] {
                samples += u32::from(self.covers((x + dx, y + dy)));
            }
        }
        samples
    }
}

fn sample(picture: &Picture, index: usize) -> [u8; 4] {
    let i = if picture.rgba.len() == 4 {
        0
    } else {
        index * 4
    };
    picture.rgba[i..i + 4].try_into().unwrap()
}

fn composite(top: [u8; 4], bottom: [u8; 4], samples: u32) -> [u8; 4] {
    let a = u32::from(top[3]) * samples;
    if a == 0 {
        return bottom;
    }
    let b = u32::from(bottom[3]) * (1020 - a);
    let alpha = a * 255 + b;
    let mut color = [0u8; 4];
    for i in 0..3 {
        color[i] =
            ((u32::from(top[i]) * a * 255 + u32::from(bottom[i]) * b + alpha / 2) / alpha) as u8;
    }
    color[3] = ((alpha + 510) / 1020) as u8;
    color
}

pub(super) fn atlas(size: (u16, u16), progress: Kind, page: &mut Page, step: u32) -> Result<Kind> {
    let Kind::Progress {
        scale,
        source,
        marker,
        line,
        foreground,
        background,
        origin,
        from,
        extent,
        radius,
        thickness,
        round,
        ..
    } = progress
    else {
        unreachable!()
    };
    ensure!(marker.is_none(), "v:marker 仅适用于原生进度控件");
    let (min, max) = scale.fixed()?;
    let span = f64::from(max) - f64::from(min);
    let values = scale.samples(step)?;
    let (width, height) = size;
    ensure!(width > 0 && height > 0, "生成进度图集需要 Width 和 Height");
    let pixels = files::pixels(width.into(), height.into())?;
    ensure!(
        values.len() * pixels * 4 <= files::MAX_FACE / 2,
        "进度图集超过 128 MiB"
    );
    let images = Images::new(&page.dir)?;
    let brush = |path: &str| -> Result<Picture> {
        let img = images.picture(path)?;
        ensure!(
            (img.width, img.height) == (1, 1) || (img.width, img.height) == size,
            "进度素材 {path:?} 应为 1×1 或 {width}×{height}"
        );
        Ok(img)
    };
    let fg = brush(&foreground).context("Foreground_ImageName")?;
    let bg = background
        .as_deref()
        .map(brush)
        .transpose()
        .context("Background_ImageName")?;
    let (ox, oy) = (f64::from(origin.0), f64::from(origin.1));
    let radius = f64::from(radius);
    let half = f64::from(thickness) * 0.5;
    let (dx, dy) = (f64::from(from) - ox, f64::from(extent) - oy);
    ensure!(!line || dx != 0. || dy != 0., "进度线起点与终点重合");
    let mut names = vec![];
    for &value in &values {
        let factor = (f64::from(value) - f64::from(min)) / span;
        let geometry = if line {
            let end = (dx * factor, dy * factor);
            Span::Line {
                end,
                length_squared: squared(end),
            }
        } else {
            let start = f64::from(from) / 10.;
            let sweep = f64::from(extent) / 10. * factor;
            let endpoint = |angle: f64| {
                let (s, c) = angle.to_radians().sin_cos();
                (radius * s, -radius * c)
            };
            Span::Arc {
                start,
                sweep,
                radius,
                first: endpoint(start),
                last: endpoint(start + sweep),
            }
        };
        let stroke = Stroke {
            half,
            round,
            span: geometry,
        };
        let mut rgba = Vec::with_capacity(pixels * 4);
        for i in 0..pixels {
            let x = (i % usize::from(width)) as f64 - ox;
            let y = (i / usize::from(width)) as f64 - oy;
            let coverage = if value == min {
                0
            } else {
                stroke.coverage((x, y))
            };
            let base = bg.as_ref().map_or([0; 4], |img| sample(img, i));
            rgba.extend_from_slice(&composite(sample(&fg, i), base, coverage));
        }
        names.push(page.add_picture(Picture {
            width,
            height,
            rgba,
        })?);
    }
    Ok(Kind::Atlas {
        files: names,
        source,
        values,
        explicit_keys: true,
        rotation: None,
    })
}
