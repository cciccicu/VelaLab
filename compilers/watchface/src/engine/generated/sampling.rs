//! Integer samples shared by paths, gauges and progress bars. Each pose
//! is split at whole pixel boundaries after rasterization. Each tile
//! retains its initial state and only changes at its own thresholds.
use super::{FrameMap, Kind, Page, Picture, Shade, files};
use crate::{engine::model::Binding, scale::Scale, sources::unknown_weather};
use anyhow::{Result, ensure};
use std::collections::HashSet;

mod bounds;
mod plan;
pub(in crate::engine) use bounds::trim_transparent;
use bounds::{Bounds, Window, crop, split};

#[derive(Clone, Copy)]
pub(in crate::engine) enum Grid {
    Fixed(u16, u16),
    Auto { missing: bool },
}

fn edge(length: u16, pos: u16, count: u16) -> u16 {
    (u32::from(length) * u32::from(pos) / u32::from(count)) as u16
}

pub(in crate::engine) struct Sampling {
    pub step: u32,
    pub grid: Grid,
    pub trim: bool,
}

type Layer = ((u16, u16), (u16, u16), Kind);

// Store just the visible region of each pose until the last value is known.
// The native format requires a common rectangle for all frames of one tile.
#[derive(PartialEq)]
struct Snapshot {
    origin: (u16, u16),
    picture: Picture,
}

struct Tile {
    offset: (u16, u16),
    size: (u16, u16),
    values: Vec<i32>,
    frames: Vec<Option<Snapshot>>,
}

pub(in crate::engine) struct Tiles(Vec<Layer>);

impl Tiles {
    pub fn into_atlas(self) -> Result<Kind> {
        let [(_, _, atlas)]: [Layer; 1] = self
            .0
            .try_into()
            .map_err(|_| anyhow::anyhow!("此控件只能生成一个图集"))?;
        Ok(atlas)
    }

    pub fn into_layers(self) -> impl Iterator<Item = Layer> {
        self.0.into_iter()
    }
}

impl Tile {
    fn new((offset, size): Window) -> Self {
        Self {
            offset,
            size,
            values: Vec::new(),
            frames: Vec::new(),
        }
    }

    fn snapshot(&self, pic: &Picture, trim: bool) -> Option<Snapshot> {
        let window = (self.offset, self.size);
        let ((x, y), size) = if trim {
            let mut ink = Bounds::default();
            ink.scan(pic, window);
            ink.window()?
        } else {
            window
        };
        Some(Snapshot {
            origin: (x - self.offset.0, y - self.offset.1),
            picture: crop(pic, ((x, y), size)),
        })
    }

    fn bounds(&self) -> Option<Window> {
        let mut ink = Bounds::default();
        for snapshot in self.frames.iter().flatten() {
            let (x, y) = snapshot.origin;
            ink.include(
                (x, y),
                (x + snapshot.picture.width, y + snapshot.picture.height),
            );
        }
        ink.window()
    }

    fn expand(frame: Option<Snapshot>, (x, y): (u16, u16), (width, height): (u16, u16)) -> Picture {
        let frame = match frame {
            Some(s) if s.picture.width == width && s.picture.height == height => return s.picture,
            other => other,
        };
        let stride = usize::from(width) * 4;
        let mut rgba = vec![0; stride * usize::from(height)];
        if let Some(frame) = frame {
            let left = usize::from(frame.origin.0 - x) * 4;
            let top = usize::from(frame.origin.1 - y);
            for (i, row) in frame
                .picture
                .rgba
                .chunks_exact(usize::from(frame.picture.width) * 4)
                .enumerate()
            {
                let offset = (top + i) * stride + left;
                rgba[offset..offset + row.len()].copy_from_slice(row);
            }
        }
        Picture {
            width,
            height,
            rgba,
        }
    }

    fn layer(
        self,
        page: &mut Page,
        source: Binding,
        shade: Shade,
        (delta, size): Window,
    ) -> Result<Layer> {
        let offset = (self.offset.0 + delta.0, self.offset.1 + delta.1);
        let mut files = Vec::with_capacity(self.frames.len());
        for frame in self.frames {
            let pic = Self::expand(frame, delta, size);
            files.push(page.intern(pic, shade)?);
        }
        let kind = Kind::Atlas {
            mapping: FrameMap::build(&mut files, self.values, None)?,
            files,
            source,
            rotation: None,
        };
        Ok((offset, size, kind))
    }
}

impl Sampling {
    pub fn new(step: u32) -> Self {
        Self {
            step,
            grid: Grid::Fixed(1, 1),
            trim: false,
        }
    }

    pub fn paint(
        self,
        page: &mut Page,
        size: (u16, u16),
        scale: Scale,
        source: Binding,
        shade: Shade,
        draw: impl FnMut(f64) -> Picture,
    ) -> Result<Tiles> {
        let step = self.step;
        self.paint_series(
            page,
            size,
            source,
            shade,
            |count| {
                let (min, max) = scale.fixed()?;
                let span = f64::from(max.abs_diff(min));
                Ok(scale
                    .samples(step, count)?
                    .into_iter()
                    .map(|v| (v, f64::from(v.abs_diff(min)) / span))
                    .collect())
            },
            draw,
        )
    }

    // The thresholds are in native reading units. The drawing can consume
    // a fraction of a curve or an exact integer number of lit divisions.
    pub fn paint_series<T: Copy>(
        self,
        page: &mut Page,
        size: (u16, u16),
        source: Binding,
        shade: Shade,
        samples: impl FnOnce(u16) -> Result<Vec<(i32, T)>>,
        mut draw: impl FnMut(T) -> Picture,
    ) -> Result<Tiles> {
        let limit = match self.grid {
            Grid::Fixed(cols, rows) => {
                ensure!(
                    (1..=8).contains(&(u32::from(cols) * u32::from(rows)))
                        && cols <= size.0
                        && rows <= size.1,
                    "slices 需要 auto 或 1..8 块，每列至少 1 像素宽，每行至少 1 像素高"
                );
                cols * rows
            }
            Grid::Auto { .. } => 8,
        };
        let values = samples(limit)?;
        let pixels = files::pixels(size.0.into(), size.1.into())?;
        // Bound raster work separately from storage. Sparse movement over
        // a full-screen SVG can fit even with hundreds of sampled poses.
        let mut remaining = files::MAX_FACE / 2;
        let work = if self.trim || limit > 1 {
            remaining * 8
        } else {
            remaining
        };
        ensure!(
            !values.is_empty() && pixels <= work / 4 / values.len(),
            "预绘计算量过大，请减少采样值或缩小布局框"
        );
        let unknown = unknown_weather(source.code);
        // Availability checks still need to see explicit weather codes.
        let reserved =
            |value| value == i32::MAX || unknown.as_ref().is_some_and(|r| r.contains(&value));
        let grid = match self.grid {
            Grid::Fixed(cols, rows) => (cols, rows),
            Grid::Auto { missing } => {
                // Missing adds one frame. Unknown weather may also need a
                // hidden interval and the first regular state after it.
                let extra = if !missing {
                    0
                } else if unknown.is_some() {
                    3
                } else {
                    1
                };
                let poses = values.iter().map(|&(v, pose)| (reserved(v), draw(pose)));
                plan::choose(size, poses, extra)?
            }
        };
        let auto = matches!(self.grid, Grid::Auto { .. });
        let trim = self.trim || auto;
        let count = grid.0 * grid.1;
        let mut parts: Vec<_> = (0..count)
            .map(|i| Tile::new(split(size, grid, i)))
            .collect();
        let mut truecolor = false;
        let mut colors = HashSet::new();
        for (value, pose) in values {
            let frame = draw(pose);
            if (count > 1 || trim) && pixels > 256 && !truecolor && shade == Shade::Original {
                colors.clear();
                let mut previous = None;
                truecolor = frame.rgba.as_chunks::<4>().0.iter().any(|&p| {
                    previous.replace(p) != Some(p) && colors.insert(p) && colors.len() > 256
                });
            }
            if !trim && let [part] = &mut parts[..] {
                part.frames.push(Some(Snapshot {
                    origin: (0, 0),
                    picture: frame,
                }));
                part.values.push(value);
                continue;
            }
            for (index, part) in parts.iter_mut().enumerate() {
                let tile = part.snapshot(&frame, trim);
                if (count == 1 && !auto) || reserved(value) || part.frames.last() != Some(&tile) {
                    ensure!(
                        part.frames.len() < 255,
                        "第 {} 块的图集超过 255 帧，请增大 step 或调整 slices",
                        index + 1
                    );
                    if let Some(s) = &tile {
                        ensure!(
                            s.picture.rgba.len() <= remaining,
                            "预绘图集超过 128 MiB，请减少采样值、缩小布局框或调整 slices"
                        );
                        remaining -= s.picture.rgba.len();
                    }
                    part.frames.push(tile);
                    part.values.push(value);
                }
            }
        }
        let shade = if truecolor { Shade::TrueColor } else { shade };
        let mut layers = Vec::new();
        for (index, part) in parts.into_iter().enumerate() {
            let window = if trim {
                match part.bounds() {
                    Some(window) => window,
                    // Skip empty slices. Even a fully transparent control
                    // keeps one subscription and its original thresholds.
                    None if layers.is_empty() && index + 1 == usize::from(count) => {
                        ((0, 0), (1, 1))
                    }
                    None => continue,
                }
            } else {
                ((0, 0), part.size)
            };
            layers.push(part.layer(page, source, shade, window)?);
        }
        Ok(Tiles(layers))
    }
}
