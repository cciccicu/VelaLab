//! Pixel rectangles shared by the grid planner, moving tiles and static SVG layers.
use super::{Picture, edge};

type Pair = (u16, u16);
/// Top-left corner and dimensions, measured in the source image.
pub(in crate::engine) type Window = (Pair, Pair);

pub(super) fn split((w, h): Pair, (cols, rows): Pair, i: u16) -> Window {
    let span = |length, pos, count| {
        let start = edge(length, pos, count);
        (start, edge(length, pos + 1, count) - start)
    };
    let (x, width) = span(w, i % cols, cols);
    let (y, height) = span(h, i / cols, rows);
    ((x, y), (width, height))
}

fn rows(pic: &Picture, ((x, y), (width, height)): Window) -> impl Iterator<Item = &[u8]> {
    let start = usize::from(x) * 4;
    let end = start + usize::from(width) * 4;
    pic.rgba
        .chunks_exact(usize::from(pic.width) * 4)
        .skip(y.into())
        .take(height.into())
        .map(move |row| &row[start..end])
}

pub(super) fn crop(pic: &Picture, window: Window) -> Picture {
    let (_, (width, height)) = window;
    let mut rgba = Vec::with_capacity(usize::from(width) * usize::from(height) * 4);
    for row in rows(pic, window) {
        rgba.extend_from_slice(row);
    }
    Picture {
        width,
        height,
        rgba,
    }
}

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    min: Pair,
    max: Pair,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            min: (u16::MAX, u16::MAX),
            max: (0, 0),
        }
    }
}

impl Bounds {
    pub(super) fn include(&mut self, min: Pair, max: Pair) {
        self.min.0 = self.min.0.min(min.0);
        self.min.1 = self.min.1.min(min.1);
        self.max.0 = self.max.0.max(max.0);
        self.max.1 = self.max.1.max(max.1);
    }

    pub(super) fn union(&mut self, other: Self) {
        self.include(other.min, other.max);
    }

    pub(super) fn span(&mut self, x: u16, y: u16, row: &[u8]) {
        let pixels = row.as_chunks::<4>().0;
        if let Some(first) = pixels.iter().position(|p| p[3] != 0) {
            let last = pixels.iter().rposition(|p| p[3] != 0).unwrap();
            self.include((x + first as u16, y), (x + last as u16 + 1, y + 1));
        }
    }

    pub(super) fn scan(&mut self, pic: &Picture, window: Window) {
        let ((x, y), _) = window;
        for (i, row) in rows(pic, window).enumerate() {
            self.span(x, y + i as u16, row);
        }
    }

    pub(super) fn window(self) -> Option<Window> {
        (self.max.0 != 0).then(|| (self.min, (self.max.0 - self.min.0, self.max.1 - self.min.1)))
    }
}

/// All color variants must keep a common origin, even transparent ones.
pub(in crate::engine) fn trim_transparent<T>(frames: &mut [(T, Picture)]) -> Option<Window> {
    let (_, first) = frames.first()?;
    let full = ((0, 0), (first.width, first.height));
    let mut ink = Bounds::default();
    for (_, pic) in frames.iter() {
        ink.scan(pic, full);
    }
    let window = ink.window()?;
    if window != full {
        for (_, pic) in frames {
            *pic = crop(pic, window);
        }
    }
    Some(window)
}
