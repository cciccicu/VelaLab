//! Integer samples shared by paths, gauges and progress bars. Rasterize
//! each pose once, then split it at whole pixel boundaries. Each tile
//! retains its initial state and only changes at its own thresholds.
use super::{FrameMap, ImageRef, Kind, Page, Picture, Shade, files};
use crate::{engine::model::Binding, scale::Scale, sources::unknown_weather};
use anyhow::{Result, ensure};
use std::collections::HashSet;

pub(in crate::engine) struct Sampling {
    pub step: u32,
    pub grid: (u16, u16),
}

type Layer = ((u16, u16), (u16, u16), Kind);

struct Tile {
    offset: (u16, u16),
    size: (u16, u16),
    values: Vec<i32>,
    frames: Vec<ImageRef>,
}

pub(in crate::engine) struct Tiles {
    source: Binding,
    parts: Vec<Tile>,
}

impl Tiles {
    pub fn into_atlas(self) -> Result<Kind> {
        let [part]: [Tile; 1] = self
            .parts
            .try_into()
            .map_err(|_| anyhow::anyhow!("此控件只能生成一个图集"))?;
        part.atlas(self.source)
    }

    pub fn into_layers(self) -> impl Iterator<Item = Result<Layer>> {
        self.parts
            .into_iter()
            .map(move |part| Ok((part.offset, part.size, part.atlas(self.source)?)))
    }
}

impl Tile {
    fn new((w, h): (u16, u16), (cols, rows): (u16, u16), i: u16) -> Self {
        let span = |length: u16, pos: u16, count: u16| {
            let edge = |n| (u32::from(length) * u32::from(n) / u32::from(count)) as u16;
            let start = edge(pos);
            (start, edge(pos + 1) - start)
        };
        let (x, width) = span(w, i % cols, cols);
        let (y, height) = span(h, i / cols, rows);
        Self {
            offset: (x, y),
            size: (width, height),
            values: Vec::new(),
            frames: Vec::new(),
        }
    }

    fn crop(&self, pic: &Picture) -> Picture {
        let (width, height) = self.size;
        let stride = usize::from(pic.width) * 4;
        let len = usize::from(width) * 4;
        let offset = usize::from(self.offset.0) * 4;
        let mut rgba = Vec::with_capacity(len * usize::from(height));
        for row in pic
            .rgba
            .chunks_exact(stride)
            .skip(self.offset.1.into())
            .take(height.into())
        {
            rgba.extend_from_slice(&row[offset..offset + len]);
        }
        Picture {
            width,
            height,
            rgba,
        }
    }

    fn atlas(mut self, source: Binding) -> Result<Kind> {
        Ok(Kind::Atlas {
            mapping: FrameMap::build(&mut self.frames, self.values, None)?,
            files: self.frames,
            source,
            rotation: None,
        })
    }
}

impl Sampling {
    pub fn new(step: u32) -> Self {
        Self { step, grid: (1, 1) }
    }

    pub fn paint(
        self,
        page: &mut Page,
        size: (u16, u16),
        scale: Scale,
        source: Binding,
        shade: Shade,
        mut draw: impl FnMut(f64) -> Picture,
    ) -> Result<Tiles> {
        let (cols, rows) = self.grid;
        ensure!(
            (1..=8).contains(&(u32::from(cols) * u32::from(rows)))
                && cols <= size.0
                && rows <= size.1,
            "slices 需要 1..8 块，每列至少 1 像素宽，每行至少 1 像素高"
        );
        let count = cols * rows;
        let (min, max) = scale.fixed()?;
        let values = scale.samples(self.step, count)?;
        let pixels = files::pixels(size.0.into(), size.1.into())?;
        ensure!(
            pixels * values.len() * 4 <= files::MAX_FACE / 2,
            "预绘图集超过 128 MiB，请增大 step 或缩小布局框"
        );
        let mut parts: Vec<_> = (0..count).map(|i| Tile::new(size, self.grid, i)).collect();
        let unknown = unknown_weather(source.code);
        let mut truecolor = false;
        let mut colors = HashSet::new();
        for value in values {
            let frame = draw(f64::from(value.abs_diff(min)) / f64::from(max.abs_diff(min)));
            if let [part] = &mut parts[..] {
                part.frames.push(page.intern(frame, shade)?);
                part.values.push(value);
                continue;
            }
            if pixels > 256 && !truecolor && shade == Shade::Original {
                colors.clear();
                truecolor = frame
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|&p| colors.insert(p) && colors.len() > 256);
            }
            // Availability checks still need to see explicit weather codes.
            let reserved =
                value == i32::MAX || unknown.as_ref().is_some_and(|r| r.contains(&value));
            for (index, part) in parts.iter_mut().enumerate() {
                let file = page.intern(part.crop(&frame), shade)?;
                if reserved || part.frames.last() != Some(&file) {
                    ensure!(
                        part.frames.len() < 255,
                        "第 {} 块的图集超过 255 帧，请增大 step 或调整 slices",
                        index + 1
                    );
                    part.frames.push(file);
                    part.values.push(value);
                }
            }
        }
        if truecolor {
            for file in parts.iter_mut().flat_map(|p| &mut p.frames) {
                if let ImageRef::Generated(_, shade) = file {
                    *shade = Shade::TrueColor;
                }
            }
        }
        Ok(Tiles { source, parts })
    }
}
