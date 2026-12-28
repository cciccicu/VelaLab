//! Optional Helper palette for true-color PNGs with non-opaque pixels.
//! Implements the two-resolution RGBA histogram used by Pillow FASTOCTREE.
//! See THIRD_PARTY.md. The normal converter keeps distinct transparent
//! colors when possible, so this lossier policy requires an explicit option.
use std::cmp::Reverse;

type Color = [u8; 4];

#[derive(Clone, Copy, Default)]
struct Bucket {
    count: u32,
    sums: [u32; 4],
}

impl Bucket {
    fn insert(&mut self, c: Color) {
        self.count += 1;
        for (dst, v) in self.sums.iter_mut().zip(c) {
            *dst += u32::from(v);
        }
    }
    fn mean(self) -> Color {
        let count = self.count.max(1) as f32;
        self.sums.map(|v| (v as f32 / count) as u8)
    }
    fn remove(&mut self, group: &Self) {
        self.count -= group.count;
        for (sum, part) in self.sums.iter_mut().zip(group.sums) {
            *sum -= part;
        }
    }
}

fn coarse([r, g, b, a]: Color) -> usize {
    usize::from((r & 0xc0) | ((g & 0xc0) >> 2) | ((b & 0xc0) >> 4) | (a >> 6))
}

fn fine(color: Color) -> usize {
    let [r, g, b, a] = color.map(usize::from);
    (r >> 5) << 10 | (g >> 4) << 6 | (b >> 5) << 3 | (a >> 5)
}

pub fn indexed(rgba: &[u8], capacity: usize) -> (Vec<Color>, Vec<u8>) {
    let clear = rgba
        .chunks_exact(4)
        .find(|c| c[3] == 0)
        .map(|p| [p[0], p[1], p[2], 0])
        .unwrap_or_default();
    let colors = || {
        rgba.chunks_exact(4).map(|p| {
            if p[3] == 0 {
                clear
            } else {
                [p[0], p[1], p[2], p[3]]
            }
        })
    };

    let mut detail = vec![Bucket::default(); 8192];
    let mut base = vec![Bucket::default(); 256];
    for c in colors() {
        detail[fine(c)].insert(c);
        base[coarse(c)].insert(c);
    }

    // Spend remaining slots on frequent detailed colors. If selecting one
    // removes the last color in a broad bucket, another slot becomes free.
    // Stable sorting keeps the cube coordinate order for equal populations.
    detail.sort_by_key(|b| Reverse(b.count));
    let mut selected = 0;
    loop {
        let occupied = base.iter().filter(|b| b.count != 0).count();
        let limit = capacity.saturating_sub(occupied);
        if selected == limit {
            break;
        }
        for b in &detail[selected..limit] {
            base[coarse(b.mean())].remove(b);
        }
        selected = limit;
    }
    base.sort_by_key(|b| Reverse(b.count));
    let split = capacity - selected;
    let palette = base[..split]
        .iter()
        .chain(&detail[..selected])
        .map(|b| b.mean())
        .collect::<Vec<_>>();
    let mut fallback = [0u8; 256];
    let mut exact = vec![None; 8192];
    for (index, &c) in palette.iter().enumerate().rev() {
        if index < split {
            fallback[coarse(c)] = index as u8;
        } else {
            exact[fine(c)] = Some(index as u8);
        }
    }
    let indices = colors()
        .map(|c| exact[fine(c)].unwrap_or(fallback[coarse(c)]))
        .collect();
    (palette, indices)
}
