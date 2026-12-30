use super::{
    Node, Scene,
    controls::push,
    dial::CENTER,
    fields::{binding, flag, numeric, optional},
    layout::Rect,
    parse, required,
    style::{Style, angle},
};
use crate::{
    engine::{
        generated::{Grid, Sampling, Tiles, pointer_renderer, progress},
        model::{ImageRef, Kind, Page, Pointer, Progress, Rule},
    },
    scale::{Limit, Scale},
};
use anyhow::{Context, Result, bail, ensure};

pub(super) fn fraction(raw: &str) -> Result<f64> {
    raw.trim()
        .strip_suffix('%')
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| (0.0..=100.).contains(v))
        .map(|v| v / 100.)
        .context("progress 需要 0% 到 100% 的百分比")
}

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

pub(super) fn grid(n: Node<'_>, size: (u16, u16)) -> Result<Grid> {
    if n.attribute("slices") == Some("auto") {
        let missing = flag(n, "hide-missing", false)?
            || n.ancestors().any(|node| node.has_attribute("available"));
        return Ok(Grid::Auto { missing });
    }
    if let Some((cols, rows)) = n.attribute("slices").and_then(|s| s.split_once('x')) {
        return Ok(Grid::Fixed(parse(cols, "slices")?, parse(rows, "slices")?));
    }
    let count = optional(n, "slices")?.unwrap_or(1);
    Ok(if size.0 >= size.1 {
        Grid::Fixed(count, 1)
    } else {
        Grid::Fixed(1, count)
    })
}

/// Keep native rotation and progress by default. Requesting discrete
/// values gives a device-driven selector, never a static preview.
pub(super) fn sampling(n: Node<'_>, size: (u16, u16)) -> Result<Option<Sampling>> {
    let path = n.has_tag_name("path");
    let hide = flag(n, "hide-missing", false)?;
    let step = optional(n, "step")?.unwrap_or(1);
    ensure!(step != 0, "step 不能为 0");
    let frames = Sampling {
        step,
        grid: grid(n, size)?,
        // Referenced paths share the entire SVG viewport with the artwork.
        trim: path && n.has_attribute("href"),
    };
    match n.attribute("render") {
        Some("frames") => Ok(Some(frames)),
        Some("native") => {
            ensure!(!path, "路径进度只能预绘为图集，请使用 render=\"frames\"");
            ensure!(!hide, "hide-missing 需要 render=\"frames\"");
            ensure!(step == 1, "非连续步长需要 render=\"frames\"");
            ensure!(!n.has_attribute("slices"), "slices 需要 render=\"frames\"");
            Ok(None)
        }
        None => Ok((path || hide || step > 1 || n.has_attribute("slices")).then_some(frames)),
        _ => bail!("render 应为 native 或 frames"),
    }
}

impl Scene<'_> {
    // The hot area belongs to the authored box, not to a moving sprite
    // or any one cropped frame. Emit one hit regardless of the tile count.
    fn motion_hit(&self, n: Node<'_>, page: &mut Page, rect: Rect) -> Result<Rect> {
        if let Some(action) = n.attribute("action") {
            let hit = page.hit_area(self.action(action)?)?;
            push(n, page, rect, hit)?;
        }
        Ok(rect)
    }

    pub(super) fn push_tiles(
        &self,
        n: Node<'_>,
        page: &mut Page,
        rect: Rect,
        tiles: Tiles,
    ) -> Result<Rect> {
        let hide = flag(n, "hide-missing", false)?;
        for (offset, size, mut kind) in tiles.into_layers() {
            let at = rect.tile(offset, size)?;
            if hide {
                page.hide_missing(&mut kind)?;
            }
            push(n, page, at, kind)?;
        }
        self.motion_hit(n, page, rect)
    }

    pub(super) fn pointer(
        &self,
        n: Node<'_>,
        parent: Rect,
        style: Style,
        page: &mut Page,
    ) -> Result<Rect> {
        let clock = n.has_tag_name("hand");
        let fixed = if clock { "angle" } else { "progress" };
        if n.has_attribute(fixed) {
            self.leaf(n, &["src", fixed, "action"])?;
        } else if clock {
            self.leaf(n, &["src", "value", "refresh-ms", "action"])?;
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
                    "hide-missing",
                    "action",
                ],
            )?;
        }
        let file = self.image(required(n, "src")?)?;
        let rect = style.layout.place(parent, (parent.width, parent.height))?;
        let bitmap = Rect::canvas(page.dimensions(&file, None)?);
        let pivot = bitmap
            .point(style.pivot.as_ref().unwrap_or(&CENTER))
            .context("transform-origin")?;
        if let Some(raw) = n.attribute(fixed) {
            let degrees = if clock {
                f64::from(angle(raw).context("hand 的 angle")?) / 10.
            } else {
                f64::from(style.dial.start) / 10.
                    + f64::from(style.dial.sweep()?) / 10. * fraction(raw)?
            };
            let origin = style.dial.origin(rect.local())?;
            let render = pointer_renderer(page, &file, rect.size()?, origin, pivot, true)?;
            let pose = page.add_picture(render(degrees))?;
            return self.static_layer(n, page, rect, pose);
        }
        let mut source = binding(n)?;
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
            return self.push_tiles(n, page, rect, tiles);
        }
        let (x, y) = Pointer::placed((0, 0), style.dial.origin(rect)?, pivot)?;
        let placed = Rect {
            x: x.into(),
            y: y.into(),
            ..rect
        };
        push(n, page, placed, Kind::Pointer(hand.checked()?))?;
        self.motion_hit(n, page, rect)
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
        let fixed = n.attribute("progress");
        if fixed.is_some() {
            self.leaf(n, &["src", "background", "marker", "progress", "action"])?;
        } else {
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
                    "hide-missing",
                    "action",
                ],
            )?;
        }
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
        let round = style.dial.cap() == zeno::Cap::Round;
        let background = match (n.attribute("background"), style.background) {
            (Some(_), Some(_)) => bail!("background 图片和 background-color 只能选一个"),
            (Some(path), None) => Some(self.brush(path, size, page).context("background")?),
            (None, Some(paint)) => Some(page.intern(
                geometry.track(size, thickness, round, paint.rgba(255))?,
                paint.shade(),
            )?),
            _ => None,
        };
        if let Some(raw) = fixed {
            let fraction = fraction(raw)?;
            let draw = progress::renderer(
                page,
                size,
                geometry,
                &foreground,
                background.as_ref(),
                thickness,
                round,
            )?;
            let pose = page.add_picture(draw(fraction))?;
            return self.static_layer(n, page, rect, pose);
        }
        let source = binding(n)?;
        let bar = Progress {
            source,
            foreground,
            scale: scale(n)?,
            geometry,
            thickness,
            round,
            background,
        };
        if let Some(sampling) = sampling(n, size)? {
            ensure!(source.rule == Rule::Always, "match-unit 需要原生进度");
            let tiles = progress::atlas(size, bar, page, sampling)?;
            return self.push_tiles(n, page, rect, tiles);
        }
        push(n, page, rect, Kind::Progress(bar))?;
        self.motion_hit(n, page, rect)
    }
}
