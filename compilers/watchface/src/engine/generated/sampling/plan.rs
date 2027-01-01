//! Choose a grid from the actual changes, including the rotating marker,
//! opacity, gradients and clipped edges. A measurement pass needs only two
//! full-size poses. No alternative set of atlases is allocated.
use super::{Bounds, Picture, edge, split};
use anyhow::{Context, Result};

// Keep the cost of searching all grids bounded. Explicit grids skip this planner.
const AUTO_TILES: u16 = 8;

/// Cut at every possible grid edge just once. A cell then belongs to
/// exactly one tile of each candidate, including on odd-sized canvases.
fn cuts(pixels: u16) -> Vec<u16> {
    let mut edges: Vec<_> = (1..=AUTO_TILES.min(pixels))
        .flat_map(|n| (0..=n).map(move |i| edge(pixels, i, n)))
        .collect();
    edges.sort_unstable();
    edges.dedup();
    edges
}

#[derive(Clone)]
struct Coverage {
    ink: Bounds,
    changes: Vec<u64>,
}

impl Coverage {
    fn empty(count: usize) -> Self {
        Self {
            ink: Bounds::default(),
            changes: vec![0; count.div_ceil(64)],
        }
    }

    fn change(&mut self, index: usize) {
        self.changes[index / 64] |= 1 << (index % 64);
    }

    fn include(&mut self, cell: &Self) {
        self.ink.union(cell.ink);
        for (dst, src) in self.changes.iter_mut().zip(&cell.changes) {
            *dst |= *src;
        }
    }
}

pub(super) fn choose(
    size: (u16, u16),
    poses: impl ExactSizeIterator<Item = (bool, Picture)>,
    extra: u32,
) -> Result<(u16, u16)> {
    let (w, h) = size;
    let xs = cuts(w);
    let ys = cuts(h);
    let mut required = Coverage::empty(poses.len());
    let mut cells = vec![vec![required.clone(); xs.len() - 1]; ys.len() - 1];
    let stride = usize::from(w) * 4;
    let mut previous = vec![0; stride * usize::from(h)];
    for (i, (reserved, frame)) in poses.enumerate() {
        if i == 0 || reserved {
            required.change(i);
        }
        for (&[top, bottom], band) in ys.array_windows().zip(&mut cells) {
            for y in top..bottom {
                let start = usize::from(y) * stride;
                let old = &previous[start..start + stride];
                let new = &frame.rgba[start..start + stride];
                if new == old {
                    continue;
                }
                for (&[x, end], cell) in xs.array_windows().zip(&mut *band) {
                    let range = usize::from(x) * 4..usize::from(end) * 4;
                    if new[range.clone()] != old[range.clone()] {
                        cell.change(i);
                        cell.ink.span(x, y, &new[range]);
                    }
                }
            }
        }
        previous = frame.rgba;
    }

    // The format stores a common width and height for every frame of an
    // atlas. A transition crossing several cells counts once in each tile.
    let mut plans = Vec::new();
    for cols in 1..=AUTO_TILES.min(w) {
        'grid: for rows in 1..=(AUTO_TILES / cols).min(h) {
            let mut layers = 0;
            let mut pixels = 0u64;
            for i in 0..cols * rows {
                let ((x, y), (width, height)) = split(size, (cols, rows), i);
                let inside = |edges: &[u16], start: u16, length: u16| {
                    edges.partition_point(|v| *v < start)
                        ..edges.partition_point(|v| *v < start + length)
                };
                let mut part = required.clone();
                for band in &cells[inside(&ys, y, height)] {
                    for cell in &band[inside(&xs, x, width)] {
                        part.include(cell);
                    }
                }
                let Some((_, (width, height))) = part.ink.window() else {
                    continue;
                };
                let frames = part.changes.iter().map(|v| v.count_ones()).sum::<u32>() + extra;
                if frames > 255 {
                    continue 'grid;
                }
                layers += 1;
                pixels += u64::from(width) * u64::from(height) * u64::from(frames);
            }
            plans.push((layers, pixels, cols * rows, (cols, rows)));
        }
    }
    // Prefer fewer subscriptions if the estimated area is within 10%.
    let smallest = plans
        .iter()
        .map(|p| p.1)
        .min()
        .context("slices=\"auto\" 找不到每块不超过 255 帧的布局，请手动指定分块或增大 step")?;
    let best = plans
        .into_iter()
        .filter(|p| p.1 <= smallest + smallest / 10)
        .min()
        .unwrap();
    Ok(best.3)
}
