use super::{
    Node, Scene,
    controls::push,
    dial::CENTER,
    fields::{binding, numeric, optional},
    layout::Rect,
    parse, required,
    style::Style,
};
use crate::{
    engine::{
        generated::{Sampling, Tiles, progress},
        model::{ImageRef, Kind, Page, Pointer, Progress, Rule},
    },
    scale::{Limit, Scale},
};
use anyhow::{Context, Result, bail, ensure};

pub(super) fn scale(n: Node<'_>) -> Result<Scale> {
    let bound = |key: &str, default: &str| {
        let s = n.attribute(key).unwrap_or(default);
        if s.contains(['{', '}']) {
            numeric(s)
                .map(Limit::Source)
                .with_context(|| key.to_owned())
        } else {
            Limit::parse(s, key)
        }
    };
    let min = bound("min", "0")?;
    let max = bound("max", "100")?;
    match (min, max) {
        (Limit::Source(_), Limit::Value(_)) => bail!("动态 min 需要动态 max"),
        (Limit::Value(a), Limit::Value(b)) => ensure!(a < b, "max 必须大于 min"),
        _ => (),
    }
    Ok(Scale(min, max))
}

/// Keep native rotation and progress by default. Requesting discrete
/// values gives a device-driven selector, never a static preview.
pub(super) fn sampling(n: Node<'_>, size: (u16, u16)) -> Result<Option<Sampling>> {
    let path = n.has_tag_name("path");
    let step = optional(n, "step")?.unwrap_or(1);
    ensure!(step != 0, "step 不能为 0");
    let grid = match n.attribute("slices").and_then(|s| s.split_once('x')) {
        Some((cols, rows)) => (parse(cols, "slices")?, parse(rows, "slices")?),
        None => {
            let count = optional(n, "slices")?.unwrap_or(1);
            if size.0 >= size.1 {
                (count, 1)
            } else {
                (1, count)
            }
        }
    };
    let frames = Sampling { step, grid };
    match n.attribute("render") {
        Some("frames") => Ok(Some(frames)),
        Some("native") => {
            ensure!(!path, "路径进度只能预绘为图集，请使用 render=\"frames\"");
            ensure!(step == 1, "非连续步长需要 render=\"frames\"");
            ensure!(!n.has_attribute("slices"), "slices 需要 render=\"frames\"");
            Ok(None)
        }
        None => Ok((path || step > 1 || n.has_attribute("slices")).then_some(frames)),
        _ => bail!("render 应为 native 或 frames"),
    }
}

pub(super) fn push_tiles(n: Node<'_>, page: &mut Page, rect: Rect, tiles: Tiles) -> Result<Rect> {
    // Round the box once so a fractional origin, even below zero, cannot
    // introduce a gap between consecutive tiles.
    let (x, y) = rect.pos()?;
    let hide = super::fields::flag(n, "hide-missing", false)?;
    for layer in tiles.into_layers() {
        let ((dx, dy), size, mut kind) = layer?;
        let at = Rect {
            x: f64::from(x) + f64::from(dx),
            y: f64::from(y) + f64::from(dy),
            ..Rect::canvas(size)
        };
        if hide {
            page.hide_missing(&mut kind)?;
        }
        push(n, page, at, kind)?;
    }
    Ok(rect)
}

impl Scene<'_> {
    pub(super) fn pointer(
        &self,
        n: Node<'_>,
        parent: Rect,
        style: Style,
        page: &mut Page,
    ) -> Result<Rect> {
        let clock = n.has_tag_name("hand");
        if clock {
            self.leaf(n, &["src", "value", "refresh-ms"])?;
        } else {
            self.leaf(
                n,
                &[
                    "src",
                    "value",
                    "refresh-ms",
                    "min",
                    "max",
                    "step",
                    "outside",
                    "render",
                    "slices",
                ],
            )?;
        }
        let file = self.image(required(n, "src")?)?;
        let mut source = binding(n)?;
        let rect = style.layout.place(parent, (parent.width, parent.height))?;
        let bitmap = Rect::canvas(page.dimensions(&file, None)?);
        let pivot = bitmap
            .point(style.pivot.as_ref().unwrap_or(&CENTER))
            .context("transform-origin")?;
        let hand = if clock {
            Pointer::clock(file, source, pivot)?
        } else {
            match n.attribute("outside") {
                Some("hide") => source.rule = Rule::InRange,
                None | Some("clamp") => (),
                _ => bail!("outside 应为 clamp 或 hide"),
            }
            Pointer {
                file,
                source,
                pivot,
                scale: scale(n)?,
                start_tenths: style.dial.start,
                sweep_tenths: style.dial.sweep()?,
            }
        };
        if !clock && let Some(sampling) = sampling(n, rect.size()?)? {
            let origin = style.dial.origin(rect.local())?;
            let tiles = hand.sampled(page, rect.size()?, origin, sampling, true)?;
            return push_tiles(n, page, rect, tiles);
        }
        let (x, y) = Pointer::placed((0, 0), style.dial.origin(rect)?, pivot)?;
        let placed = Rect {
            x: x.into(),
            y: y.into(),
            ..rect
        };
        push(n, page, placed, Kind::Pointer(hand.checked()?))?;
        Ok(rect)
    }

    fn brush(&self, src: &str, size: (u16, u16), page: &Page) -> Result<ImageRef> {
        let file = self.image(src)?;
        let actual = page.dimensions(&file, None)?;
        ensure!(
            actual == size || actual == (1, 1),
            "进度素材 {src:?} 应为 1×1 或 {}×{}，收到 {}×{}",
            size.0,
            size.1,
            actual.0,
            actual.1
        );
        Ok(file)
    }

    pub(super) fn progress(
        &self,
        n: Node<'_>,
        parent: Rect,
        style: Style,
        page: &mut Page,
    ) -> Result<Rect> {
        self.leaf(
            n,
            &[
                "value",
                "min",
                "max",
                "step",
                "refresh-ms",
                "match-unit",
                "src",
                "background",
                "marker",
                "render",
                "slices",
            ],
        )?;
        let source = binding(n)?;
        let scale = scale(n)?;
        let rect = style.layout.explicit(parent)?;
        let size = rect.size()?;
        let thickness = style.dial.width(rect)?;
        let marker = n.attribute("marker").map(|s| self.image(s)).transpose()?;
        let geometry = if n.has_tag_name("line") {
            style.dial.line(rect.local(), marker)?
        } else {
            style.dial.arc(rect.local(), thickness, marker)?
        };
        let foreground = match (n.attribute("src"), style.gradient) {
            (Some(_), Some(_)) => bail!("src 图片和 stroke 渐变只能选一个"),
            (Some(path), None) => self.brush(path, size, page).context("src")?,
            (None, Some(gradient)) => page.add_picture(gradient.picture(size)?)?,
            (None, None) => page.solid_box(1, 1, &style.text.color.ink(), 255)?,
        };
        let mut bar = Progress {
            source,
            foreground,
            scale,
            geometry,
            thickness,
            round: !style.dial.butt,
            background: None,
        };
        bar.background = match (n.attribute("background"), style.background) {
            (Some(_), Some(_)) => bail!("background 图片和 background-color 只能选一个"),
            (Some(path), None) => Some(self.brush(path, size, page).context("background")?),
            (None, Some(paint)) => {
                Some(page.intern(bar.track(size, paint.rgba(255))?, paint.shade())?)
            }
            _ => None,
        };
        if let Some(sampling) = sampling(n, size)? {
            ensure!(source.rule == Rule::Always, "match-unit 需要原生进度");
            let tiles = progress::atlas(size, bar, page, sampling)?;
            return push_tiles(n, page, rect, tiles);
        }
        push(n, page, rect, Kind::Progress(bar))
    }
}
