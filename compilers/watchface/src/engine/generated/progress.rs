//! Explicit integer samples for screen formats without a progress record.
//! Coordinates are local to the widget. The brush is constant or a PNG the
//! size of the canvas. Four subpixel samples preserve anti-aliased edges.
use super::{Page, Sampling, Shade, Tiles, composite};
use crate::engine::model::{Geometry, Progress};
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

fn as_point((x, y): (i16, i16)) -> Point {
    (f64::from(x), f64::from(y))
}

fn polar(radius: f64, degrees: f64) -> Point {
    let (sin, cos) = degrees.to_radians().sin_cos();
    (radius * sin, -radius * cos)
}

struct Sample {
    origin: Point,
    span: Span,
    marker: Option<(Point, f64)>,
}

impl Geometry {
    fn sample(&self, factor: f64) -> Sample {
        match self {
            Self::Line { start, end, marker } => {
                let origin = as_point(*start);
                let (ex, ey) = as_point(*end);
                let end = ((ex - origin.0) * factor, (ey - origin.1) * factor);
                Sample {
                    origin,
                    span: Span::Line {
                        end,
                        length_squared: squared(end),
                    },
                    marker: marker.as_ref().map(|m| {
                        let (dx, dy) = as_point(m.offset);
                        ((origin.0 + end.0 + dx, origin.1 + end.1 + dy), 0.)
                    }),
                }
            }
            Self::Arc {
                center,
                radius,
                start_tenths,
                sweep_tenths,
                marker,
            } => {
                let origin = as_point(*center);
                let start = f64::from(*start_tenths) / 10.;
                let sweep = f64::from(*sweep_tenths) * factor / 10.;
                let radius = f64::from(*radius);
                Sample {
                    origin,
                    span: Span::Arc {
                        radius,
                        start,
                        sweep,
                        first: polar(radius, start),
                        last: polar(radius, start + sweep),
                    },
                    marker: marker.as_ref().map(|m| {
                        let angle = start + sweep;
                        let (x, y) = polar(f64::from(m.radius), angle);
                        ((origin.0 + x, origin.1 + y), angle)
                    }),
                }
            }
        }
    }
}

impl Progress {
    /// Firmware draws the whole background bitmap. A solid track
    /// therefore needs a mask of the full stroke, without its marker.
    pub fn track(&self, (width, height): (u16, u16), color: [u8; 4]) -> Result<Picture> {
        let pixels = files::pixels(width.into(), height.into())?;
        let sample = self.geometry.sample(1.);
        let stroke = Stroke {
            half: f64::from(self.thickness) * 0.5,
            round: self.round,
            span: sample.span,
        };
        let mut rgba = Vec::with_capacity(pixels * 4);
        for y in 0..height {
            for x in 0..width {
                let point = (
                    f64::from(x) - sample.origin.0,
                    f64::from(y) - sample.origin.1,
                );
                rgba.extend_from_slice(&composite(color, [0; 4], stroke.coverage(point)));
            }
        }
        Ok(Picture {
            width,
            height,
            rgba,
        })
    }
}

pub(in crate::engine) fn atlas(
    size: (u16, u16),
    progress: Progress,
    page: &mut Page,
    sampling: Sampling,
) -> Result<Tiles> {
    let Progress {
        scale,
        source,
        geometry,
        foreground,
        background,
        thickness,
        round,
    } = progress;
    let (width, height) = size;
    ensure!(width > 0 && height > 0, "生成进度图集需要 Width 和 Height");
    let pixels = files::pixels(width.into(), height.into())?;
    let images = Images::for_page(page, None);
    let brush = |path: &super::ImageRef| -> Result<Picture> {
        let img = images.picture(path)?;
        ensure!(
            (img.width, img.height) == (1, 1) || (img.width, img.height) == size,
            "进度素材 {path:?} 应为 1×1 或 {width}×{height}"
        );
        Ok(img)
    };
    let fg = brush(&foreground).context("Foreground_ImageName")?;
    let bg = background
        .as_ref()
        .map(brush)
        .transpose()
        .context("Background_ImageName")?;
    let marker = geometry
        .marker()
        .map(|name| images.picture(name))
        .transpose()
        .context("进度端点图")?;
    let half = f64::from(thickness) * 0.5;
    sampling.paint(page, size, scale, source, Shade::Original, |factor| {
        let Sample {
            origin: (ox, oy),
            span,
            marker: position,
        } = geometry.sample(factor);
        let stroke = Stroke { half, round, span };
        let mut rgba = Vec::with_capacity(pixels * 4);
        for i in 0..pixels {
            let x = (i % usize::from(width)) as f64 - ox;
            let y = (i / usize::from(width)) as f64 - oy;
            let coverage = if factor == 0. {
                0
            } else {
                stroke.coverage((x, y))
            };
            let base = bg.as_ref().map_or([0; 4], |img| sample(img, i));
            rgba.extend_from_slice(&composite(sample(&fg, i), base, coverage));
        }
        let mut frame = Picture {
            width,
            height,
            rgba,
        };
        if let Some((sprite, (pos, angle))) = marker.as_ref().zip(position) {
            // Both marker types are centered. Arc markers also rotate about
            // the dial (verified with an asymmetric tip on o66).
            let pivot = (f64::from(sprite.width / 2), f64::from(sprite.height / 2));
            super::rotate_onto(&mut frame, sprite, pos, pivot, angle, true);
        }
        frame
    })
}
