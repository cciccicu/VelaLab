//! Deterministic weighted median cut. Opaque frames follow the Pillow RGB
//! authoring workflow (see FORMAT.md). Splitting ranges within one sample vector
//! keeps the final palette in left-to-right order regardless of hash iteration.
use anyhow::{Result, ensure};
use std::{cmp::Reverse, collections::HashMap, ops::Range};

type Color = [u8; 4];

struct Sample {
    color: Color,
    count: u32,
    sums: [u64; 4],
}

struct Region {
    span: Range<usize>,
    weight: u32,
}

/// Equal populations must break ties consistently. Prefer the left child on
/// descent and keep the insertion order when a new child ties its parent.
#[derive(Default)]
struct Regions(Vec<Region>);
impl Regions {
    fn insert(&mut self, region: Region) {
        let mut slot = self.0.len();
        self.0.push(region);
        while slot != 0 {
            let parent = (slot - 1) / 2;
            if self.0[parent].weight >= self.0[slot].weight {
                break;
            }
            self.0.swap(slot, parent);
            slot = parent;
        }
    }

    fn largest(&mut self) -> Option<Region> {
        if self.0.is_empty() {
            return None;
        }
        let top = self.0.swap_remove(0);
        let mut slot = 0;
        loop {
            let left = slot * 2 + 1;
            if left >= self.0.len() {
                break;
            }
            let right = left + 1;
            let child = if right < self.0.len() && self.0[right].weight > self.0[left].weight {
                right
            } else {
                left
            };
            if self.0[slot].weight > self.0[child].weight {
                break;
            }
            self.0.swap(slot, child);
            slot = child;
        }
        Some(top)
    }
}

fn histogram(rgba: &[u8]) -> (Vec<Sample>, u8) {
    // Reduce resolution only when the histogram grows beyond 65536 entries.
    // Full-precision sums are retained for the representative colors.
    for shift in 0..=4 {
        let mut table = HashMap::new();
        for p in rgba.chunks_exact(4) {
            let color = key(p, shift);
            let point = table.entry(color).or_insert(Sample {
                color,
                count: 0,
                sums: [0; 4],
            });
            point.count += 1;
            for (v, &c) in point.sums.iter_mut().zip(p) {
                *v += u64::from(c);
            }
            if table.len() > 65_536 {
                break;
            }
        }
        if table.len() <= 65_536 {
            return (table.into_values().collect(), shift);
        }
    }
    unreachable!("four 4-bit components fit into 65536 bins")
}

fn key(p: &[u8], shift: u8) -> Color {
    [p[0] >> shift, p[1] >> shift, p[2] >> shift, p[3] >> shift]
}

fn axis(colors: &[Sample]) -> usize {
    let mut lo = [255u8; 4];
    let mut hi = [0u8; 4];
    for p in colors {
        for i in 0..4 {
            lo[i] = lo[i].min(p.color[i]);
            hi[i] = hi[i].max(p.color[i]);
        }
    }
    let weights = [77u32, 150, 29, 255];
    (0..4)
        .max_by_key(|&i| (u32::from(hi[i] - lo[i]) * weights[i], Reverse(i)))
        .unwrap()
}

fn partition(samples: &mut [Sample], pixels: u32, capacity: usize) -> Vec<usize> {
    let mut starts = vec![0];
    let mut queue = Regions::default();
    queue.insert(Region {
        span: 0..samples.len(),
        weight: pixels,
    });
    while starts.len() < capacity {
        let Some(region) = queue.largest() else { break };
        let span = region.span;
        if span.len() <= 1 {
            continue;
        }
        let slice = &mut samples[span.clone()];
        let component = axis(slice);
        slice.sort_unstable_by_key(|p| Reverse(p.color[component]));
        // Do not split equal coordinates. If the median falls into the last
        // group, leave that entire group for the lower-intensity region.
        let last = slice[slice.len() - 1].color[component];
        let mut count = 0;
        let mut split = 0;
        while split < slice.len() {
            let v = slice[split].color[component];
            if v == last {
                break;
            }
            while split < slice.len() && slice[split].color[component] == v {
                count += slice[split].count;
                split += 1;
            }
            if count > region.weight / 2 {
                break;
            }
        }
        let cut = span.start + split;
        starts.push(cut);
        queue.insert(Region {
            span: span.start..cut,
            weight: count,
        });
        queue.insert(Region {
            span: cut..span.end,
            weight: region.weight - count,
        });
    }
    starts.push(samples.len());
    starts.sort_unstable();
    starts
}

fn average(samples: &[Sample]) -> Color {
    let mut sums = [0; 4];
    let mut n = 0u64;
    for p in samples {
        for (dst, src) in sums.iter_mut().zip(p.sums) {
            *dst += src;
        }
        n += u64::from(p.count);
    }
    sums.map(|v| ((v + n / 2) / n) as u8)
}

fn distance(a: Color, b: Color) -> u32 {
    (0..4).map(|i| u32::from(a[i].abs_diff(b[i])).pow(2)).sum()
}

/// After the split, compare to nearby representatives, preserving the region
/// on ties. By the triangle inequality no representative outside 2r can win.
pub fn indexed(rgba: &[u8], capacity: usize) -> Result<(Vec<Color>, Vec<u8>)> {
    ensure!(
        (1..=256).contains(&capacity),
        "索引色调色板容量必须在 1 到 256 之间"
    );
    ensure!(
        !rgba.is_empty() && rgba.len().is_multiple_of(4),
        "需要完整的 RGBA 像素"
    );
    let pixels = u32::try_from(rgba.len() / 4)?;
    let (mut samples, shift) = histogram(rgba);
    let starts = partition(&mut samples, pixels, capacity);
    let palette: Vec<_> = starts
        .windows(2)
        .map(|pair| average(&samples[pair[0]..pair[1]]))
        .collect();
    let mut indices = HashMap::with_capacity(samples.len());
    for (i, pair) in starts.windows(2).enumerate() {
        // Glyphs and flat artwork typically have no more than 256
        // distinct colors. A singleton is already an exact match.
        if pair[1] == pair[0] + 1 {
            indices.insert(samples[pair[0]].color, i as u8);
            continue;
        }
        let mut neighbors: Vec<_> = palette
            .iter()
            .enumerate()
            .map(|(j, &c)| (distance(palette[i], c), j))
            .collect();
        neighbors.sort_unstable();
        for sample in &samples[pair[0]..pair[1]] {
            let color = average(std::slice::from_ref(sample));
            let mut best = i;
            let mut score = distance(color, palette[i]);
            let limit = score * 4;
            for &(between, j) in &neighbors {
                if score == 0 || between > limit {
                    break;
                }
                let d = distance(color, palette[j]);
                if d < score {
                    score = d;
                    best = j;
                }
            }
            indices.insert(sample.color, best as u8);
        }
    }
    let data = rgba
        .chunks_exact(4)
        .map(|p| indices[&key(p, shift)])
        .collect();
    Ok((palette, data))
}
