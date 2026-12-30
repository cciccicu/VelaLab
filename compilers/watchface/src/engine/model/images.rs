//! References keep their identity until a page palette is selected.
//! File names never double as handles for generated or declared assets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::engine) enum Shade {
    Original,
    // This tile belongs to an image that needs truecolor. Preserve
    // the same blending path even if the tile has fewer colors.
    TrueColor,
    Palette,
    Rgb(u32),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(in crate::engine) enum ImageRef {
    Turned(Box<ImageRef>, super::Turn),
    File(String),
    Generated(usize, Shade),
    /// Prepainted alternatives indexed by the page's actual RGB values.
    /// Unlike a tint mask, a frame may also contain fixed-color details.
    Swatches(Vec<(u32, usize)>),
    Named {
        name: String,
        frame: u8,
        shade: Shade,
    },
}

impl ImageRef {
    pub fn turn(&mut self, turn: super::Turn) {
        // Fold nested turns before caching or decoding any pixels.
        if let Self::Turned(image, prior) = self {
            match prior.then(turn) {
                Some(combined) => *prior = combined,
                None => *self = (**image).clone(),
            }
        } else {
            *self = Self::Turned(Box::new(self.clone()), turn);
        }
    }

    pub fn truecolor_tile(&self) -> bool {
        match self {
            Self::Turned(image, _) => image.truecolor_tile(),
            Self::Generated(_, Shade::TrueColor) => true,
            _ => false,
        }
    }

    pub fn varies(&self) -> bool {
        match self {
            Self::Turned(image, _) => image.varies(),
            Self::File(name) => name.contains("{color}"),
            Self::Swatches(_) => true,
            Self::Generated(_, s) | Self::Named { shade: s, .. } => *s == Shade::Palette,
        }
    }

    pub fn color(&self, color: u32) -> Self {
        if !self.varies() {
            return self.clone();
        }
        match self {
            Self::Turned(image, turn) => Self::Turned(Box::new(image.color(color)), *turn),
            Self::File(name) => Self::File(name.replace("{color}", &format!("{color:06x}"))),
            Self::Generated(i, _) => Self::Generated(*i, Shade::Rgb(color)),
            Self::Swatches(slots) => slots.iter().find(|(rgb, _)| *rgb == color).map_or_else(
                || self.clone(),
                |&(_, i)| Self::Generated(i, Shade::Original),
            ),
            Self::Named { name, frame, .. } => Self::Named {
                name: name.clone(),
                frame: *frame,
                shade: Shade::Rgb(color),
            },
        }
    }

    pub fn original(&self) -> Self {
        match self {
            Self::Named { name, frame, .. } => Self::Named {
                name: name.clone(),
                frame: *frame,
                shade: Shade::Original,
            },
            Self::Generated(i, _) => Self::Generated(*i, Shade::Original),
            Self::Turned(image, turn) => Self::Turned(Box::new(image.original()), *turn),
            Self::File(_) | Self::Swatches(_) => self.clone(),
        }
    }
}

/// A state bit has a meaningful zero. Absence of a reading is a separate
/// event from receiving zero (a valid temperature or a discharged battery).
#[derive(Clone, Copy, PartialEq)]
pub(in crate::engine) enum Visibility {
    On([u8; 2]),
    Off([u8; 2]),
    Available([u8; 2]),
    Unavailable([u8; 2]),
}

/// A fallback boundary is inserted by exact matching. An availability mask
/// can replace it, but must never obscure an author's explicit state.
#[derive(Clone, Copy, PartialEq)]
pub(in crate::engine) enum FrameStart {
    Value(i32),
    Fallback(i32),
}

impl FrameStart {
    pub fn key(self) -> i32 {
        match self {
            Self::Value(v) | Self::Fallback(v) => v,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::engine) enum MissingFrame {
    None,
    Explicit,
    Hidden,
}

/// A no-data image is always last. It never consumes a numeric value
/// (in particular not the value zero).
#[derive(Clone, PartialEq)]
pub(in crate::engine) enum FrameMap {
    Ordinal,
    Thresholds {
        starts: Vec<FrameStart>,
        missing: MissingFrame,
    },
}

impl FrameMap {
    pub fn build<T>(
        frames: &mut Vec<T>,
        mut starts: Vec<i32>,
        missing: Option<T>,
    ) -> anyhow::Result<Self> {
        use anyhow::ensure;
        ensure!((1..=255).contains(&frames.len()), "图集需要 1..255 帧");
        if starts.is_empty() {
            if missing.is_none() {
                return Ok(Self::Ordinal);
            }
            starts.extend(0..frames.len() as i32);
        }
        ensure!(starts.len() == frames.len(), "阈值数量与帧数不同");
        ensure!(
            !starts.contains(&i32::MAX),
            "索引 2147483647 已保留给 missing"
        );
        ensure!(
            starts.is_sorted_by(|a, b| a < b),
            "图集索引应从小到大排列且不能重复"
        );
        let starts = starts.into_iter().map(FrameStart::Value).collect();
        Self::thresholds(frames, starts, missing)
    }

    fn thresholds<T>(
        frames: &mut Vec<T>,
        starts: Vec<FrameStart>,
        missing: Option<T>,
    ) -> anyhow::Result<Self> {
        let missing = if let Some(fallback) = missing {
            anyhow::ensure!(frames.len() < 255, "保留 missing 后最多 254 个常规状态");
            frames.push(fallback);
            MissingFrame::Explicit
        } else {
            MissingFrame::None
        };
        Ok(Self::Thresholds { starts, missing })
    }

    /// Fill the outer ranges and every gap. Keep the boundary's origin
    /// through text rasterization, rotation and enclosing group filters.
    pub fn exact<T: Clone>(
        mut keyed: Vec<(i32, T)>,
        fallback: T,
        missing: Option<T>,
    ) -> anyhow::Result<(Vec<T>, Self)> {
        use anyhow::ensure;
        ensure!(!keyed.is_empty(), "精确匹配至少需要一个 value");
        keyed.sort_by_key(|p| p.0);
        let mut out = Vec::new();
        let mut next = i32::MIN;
        for (key, file) in keyed {
            ensure!(key >= next, "帧值 {key} 重复");
            ensure!(key < i32::MAX, "2147483647 已保留给 missing");
            if key > next {
                out.push((FrameStart::Fallback(next), fallback.clone()));
            }
            out.push((FrameStart::Value(key), file));
            next = key + 1;
        }
        if next < i32::MAX {
            out.push((FrameStart::Fallback(next), fallback));
        }
        ensure!(out.len() <= 255, "图集需要 1..255 帧");
        let (starts, mut items) = out.into_iter().unzip();
        let mapping = Self::thresholds(&mut items, starts, missing)?;
        Ok((items, mapping))
    }
}
