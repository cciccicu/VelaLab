//! SVG path data is an authoring primitive. Only pixels leave the compiler.
mod ticks;
mod trail;

use super::{
    Node, Scene,
    fields::binding,
    gradient::Gradient,
    layout::Rect,
    length::Length,
    motion::{fraction, sampling, scale},
    required,
    style::{Paint, Style},
};
use crate::{
    engine::{
        assets::Images,
        generated::{composite, rotate_onto},
        model::{Page, Shade},
    },
    files,
    picture::Picture,
};
use anyhow::{Context, Result, bail, ensure};
use zeno::{Command, Fill, Join, Mask, Stroke};

#[derive(Clone)]
pub(super) enum Brush {
    Flat(Paint),
    Gradient(Gradient),
}

impl Brush {
    pub fn parse(s: &str) -> Result<Option<Self>> {
        if s.starts_with('#') || s == "palette" {
            return Ok(Some(Self::Flat(Paint::parse(s)?)));
        }
        Ok(Gradient::parse(s)?.map(Self::Gradient))
    }

    fn shade(&self) -> Shade {
        match self {
            Self::Flat(ink) => ink.shade(),
            Self::Gradient(_) => Shade::Original,
        }
    }

    fn paint(&self, pic: &mut Picture, cmds: &[Command], style: impl Into<zeno::Style<'static>>) {
        let size = (pic.width, pic.height);
        let (mask, _) = Mask::new(cmds)
            .size(size.0.into(), size.1.into())
            .style(style)
            .render();
        let apply = |sample: &dyn Fn(u16, u16) -> [u8; 4]| {
            for (i, (px, alpha)) in pic
                .rgba
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(mask)
                .enumerate()
            {
                if alpha == 0 {
                    continue;
                }
                let w = usize::from(pic.width);
                let mut color = sample((i % w) as u16, (i / w) as u16);
                color[3] = alpha;
                *px = composite(color, *px, 4);
            }
        };
        match self {
            Self::Flat(ink) => apply(&|_, _| ink.rgba(255)),
            Self::Gradient(g) => apply(&g.sampler(size)),
        }
    }
}

pub(super) struct PathStyle {
    pub fill: Option<Brush>,
    pub stroke: Option<Brush>,
    pub rule: Fill,
    pub join: Join,
    pub dashes: Vec<Length>,
    pub dash_offset: Length,
}

impl Default for PathStyle {
    fn default() -> Self {
        Self {
            fill: None,
            stroke: None,
            rule: Fill::NonZero,
            join: Join::Round,
            dashes: Vec::new(),
            dash_offset: Length::default(),
        }
    }
}

// svgtypes::ViewBox accepts the first four coordinates and ignores the
// remainder. Check the complete list for both SVG and VWF path data.
pub(super) fn view_box(view: &str) -> Result<[f64; 4]> {
    let mut values = svgtypes::NumberListParser::from(view);
    let mut rect = [0.; 4];
    for value in &mut rect {
        *value = values
            .next()
            .context("viewBox 需要四个数")?
            .context("viewBox 应为 x y 宽 高，用空格或逗号分隔")?;
    }
    ensure!(
        values.next().is_none() && !view.trim_end().ends_with(',') && rect[2] > 0. && rect[3] > 0.,
        "viewBox 需要四个数，宽高必须为正"
    );
    Ok(rect)
}

// Keep the transformed control polygon in the range of the rasterizer's
// fixed-point edge arithmetic, including offscreen geometry from an SVG.
pub(super) fn point(x: f64, y: f64) -> Result<zeno::Point> {
    ensure!(
        x.abs() <= 4096. && y.abs() <= 4096.,
        "path 坐标映射后应在 −4096..4096 像素之间"
    );
    Ok(zeno::Point::new(x as f32, y as f32))
}

fn commands(n: Node<'_>, (width, height): (u16, u16)) -> Result<Vec<Command>> {
    use svgtypes::SimplePathSegment::*;
    let (w, h) = (f64::from(width), f64::from(height));
    let [left, top, vw, vh] = n
        .attribute("viewBox")
        .map(view_box)
        .transpose()?
        .unwrap_or([0., 0., w, h]);
    let point = |x, y| point((x - left) * (w / vw), (y - top) * (h / vh));
    let d = required(n, "d")?;
    ensure!(
        d.trim_start().starts_with(['M', 'm']),
        "path 的 d 应以 M 或 m 起笔"
    );
    let mut cmds = Vec::new();
    for seg in svgtypes::SimplifyingPathParser::from(d) {
        cmds.push(match seg.context("path 的 d 无效")? {
            MoveTo { x, y } => Command::MoveTo(point(x, y)?),
            LineTo { x, y } => Command::LineTo(point(x, y)?),
            Quadratic { x1, y1, x, y } => Command::QuadTo(point(x1, y1)?, point(x, y)?),
            CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => Command::CurveTo(point(x1, y1)?, point(x2, y2)?, point(x, y)?),
            ClosePath => Command::Close,
        });
    }
    ensure!(
        cmds.iter()
            .any(|c| !matches!(c, Command::MoveTo(_) | Command::Close)),
        "path 的 d 应包含线段或曲线"
    );
    Ok(cmds)
}

struct Drawing {
    cmds: Vec<Command>,
    base: Picture,
    pen: Pen,
    shade: Shade,
    alpha: u8,
}

struct Pen {
    stroke: Stroke<'static>,
    pattern: trail::Pattern,
}

impl Pen {
    fn outline(&self, brush: &Brush, canvas: &mut Picture, path: &[Command]) {
        let dashed;
        let path = if self.pattern.solid() {
            path
        } else {
            dashed = self.pattern.apply(path).collect::<Vec<_>>();
            &dashed
        };
        if !path.is_empty() {
            brush.paint(canvas, path, self.stroke);
        }
    }
}

impl Drawing {
    fn new(n: Node<'_>, style: &Style, rect: Rect, cmds: Vec<Command>) -> Result<Self> {
        let size = rect.size()?;
        let (width, height) = size;
        let pixels = files::pixels(width.into(), height.into())?;
        let path = &style.path;
        let marker = n.has_attribute("marker");
        if n.has_attribute("value") || n.has_attribute("progress") {
            ensure!(
                path.stroke.is_some() || marker,
                "进度路径需要 stroke 或 marker"
            );
        } else {
            ensure!(
                path.stroke.is_some() || path.fill.is_some(),
                "path 需要 fill 或 stroke"
            );
            ensure!(
                style.background.is_none(),
                "path 的 background-color 用于进度底轨，需要 value 或 progress"
            );
        }
        let mut paints = [
            path.fill.as_ref().map(Brush::shade),
            path.stroke.as_ref().map(Brush::shade),
            style.background.map(Paint::shade),
            marker.then_some(Shade::Original),
        ]
        .into_iter()
        .flatten();
        let shade = paints.next().context("path 需要可绘制的颜色")?;
        ensure!(
            paints.all(|s| s == shade),
            "path 不能混合 palette 与固定色，请分成两层"
        );
        let mut base = Picture {
            width,
            height,
            rgba: vec![0; pixels * 4],
        };
        if let Some(fill) = &path.fill {
            fill.paint(&mut base, &cmds, path.rule);
        }
        let width = style.dial.width(rect)?;
        ensure!(width <= 1024, "path 的 stroke-width 不能超过 1024 像素");
        let mut stroke = Stroke::new(f32::from(width));
        stroke.join(path.join).cap(style.dial.cap());
        Ok(Self {
            cmds,
            base,
            shade,
            pen: Pen {
                stroke,
                pattern: trail::Pattern::new(path, size)?,
            },
            alpha: style.alpha,
        })
    }
}

pub(super) fn opacity(mut pic: Picture, alpha: u8) -> Picture {
    if alpha != 255 {
        for px in pic.rgba.as_chunks_mut::<4>().0 {
            px[3] = ((u16::from(px[3]) * u16::from(alpha) + 127) / 255) as u8;
        }
    }
    pic
}

impl Scene<'_> {
    pub(super) fn path(
        &self,
        n: Node<'_>,
        parent: Rect,
        style: Style,
        page: &mut Page,
        geometry: Option<Vec<Command>>,
    ) -> Result<Rect> {
        let dynamic = n.has_attribute("value");
        let fixed = n.has_attribute("progress");
        if fixed {
            ensure!(
                !dynamic,
                "progress 是固定进度，不能和数据绑定 value 同时使用"
            );
            self.leaf(
                n,
                &[
                    "d",
                    "viewBox",
                    "href",
                    "progress",
                    "marker",
                    "marker-orient",
                    "direction",
                    "action",
                ],
            )?;
        } else if dynamic {
            self.leaf(
                n,
                &[
                    "d",
                    "viewBox",
                    "href",
                    "value",
                    "min",
                    "max",
                    "step",
                    "slices",
                    "refresh-ms",
                    "marker",
                    "marker-orient",
                    "direction",
                    "action",
                    "hide-missing",
                    "render",
                ],
            )?;
        } else {
            self.leaf(n, &["d", "viewBox", "href", "action"])?;
        }
        let (rect, cmds) = if let Some(cmds) = geometry {
            ensure!(
                !n.has_attribute("d") && !n.has_attribute("viewBox"),
                "引用 SVG 时请在原图定义 d 和 viewBox"
            );
            let placed = style.layout.place(parent, (parent.width, parent.height))?;
            ensure!(
                placed.pos()? == parent.pos()? && placed.size()? == parent.size()?,
                "引用 SVG 的 path 与底图共用布局框，请在 vector 上定位和设置尺寸"
            );
            (parent, cmds)
        } else {
            ensure!(
                !n.has_attribute("href"),
                "带 href 的 path 必须直接放在 vector 里"
            );
            let rect = style.layout.explicit(parent)?;
            (rect, commands(n, rect.size()?)?)
        };
        let mut drawing = Drawing::new(n, &style, rect, cmds)?;
        ensure!(
            style.pivot.is_none() || n.has_attribute("marker"),
            "path 的 transform-origin 需要 marker"
        );
        if !dynamic && !fixed {
            if let Some(stroke) = &style.path.stroke {
                let outline = trail::Trail::stroke(&drawing.cmds);
                drawing.pen.pattern.check(&outline)?;
                drawing.pen.outline(stroke, &mut drawing.base, &outline);
            }
            let file = page.intern(opacity(drawing.base, drawing.alpha), drawing.shade)?;
            return self.static_layer(n, page, rect, file);
        }

        match n.attribute("direction") {
            Some("reverse") => drawing.cmds = trail::reverse(&drawing.cmds),
            Some("forward") | None => (),
            _ => bail!("path 的 direction 应为 forward 或 reverse"),
        }
        let trail = trail::Trail::new(&drawing.cmds)?;
        drawing.pen.pattern.check(trail.path())?;
        if let Some(background) = style.background {
            drawing
                .pen
                .outline(&Brush::Flat(background), &mut drawing.base, trail.path());
        }
        self.trace(n, page, rect, &drawing, &trail, &style)
    }

    fn trace(
        &self,
        n: Node<'_>,
        page: &mut Page,
        rect: Rect,
        drawing: &Drawing,
        trail: &trail::Trail,
        style: &Style,
    ) -> Result<Rect> {
        let marker = n
            .attribute("marker")
            .map(|v| -> Result<_> {
                let file = self.image(v)?;
                ensure!(!file.varies(), "路径的 marker 不能随配色变化");
                let sprite = Images::for_page(page, None).picture(&file)?;
                // SVG and CSS measure from the image edges. The sampler
                // numbers pixel centers from zero, including for odd sizes.
                let [x, y] = style.pivot.as_ref().unwrap_or(&super::dial::CENTER);
                let (x, y) = (x.of(sprite.width.into()), y.of(sprite.height.into()));
                ensure!(
                    x.abs() <= 4096. && y.abs() <= 4096.,
                    "marker 的 transform-origin 超出范围"
                );
                Ok((sprite, (x - 0.5, y - 0.5)))
            })
            .transpose()
            .context("marker")?;
        ensure!(
            marker.is_some() || !n.has_attribute("marker-orient"),
            "marker-orient 需要 marker"
        );
        let follow = match n.attribute("marker-orient") {
            None | Some("fixed") => false,
            Some("auto") => true,
            _ => bail!("marker-orient 应为 fixed 或 auto"),
        };

        let mut path = Vec::new();
        let mut draw = |fraction| {
            let tip = trail.trace(fraction, &mut path);
            let mut frame = drawing.base.clone();
            if !path.is_empty()
                && let Some(stroke) = &style.path.stroke
            {
                drawing.pen.outline(stroke, &mut frame, &path);
            }
            if let Some((sprite, pivot)) = &marker {
                let center = (tip.center.0 - 0.5, tip.center.1 - 0.5);
                let angle = if follow { tip.angle } else { 0. };
                rotate_onto(&mut frame, sprite, center, *pivot, angle, true);
            }
            opacity(frame, drawing.alpha)
        };
        // A gallery cover can show a particular pose without copying a
        // curve, calculating a tangent or introducing a fake data source.
        if let Some(raw) = n.attribute("progress") {
            let file = page.intern(draw(fraction(raw)?), drawing.shade)?;
            return self.static_layer(n, page, rect, file);
        }
        let source = binding(n)?;
        let scale = scale(n)?;
        let size = (drawing.base.width, drawing.base.height);
        let sampling = sampling(n, size)?.context("路径需要预绘图集")?;
        let tiles = sampling.paint(page, size, scale, source, drawing.shade, draw)?;
        self.push_tiles(n, page, rect, tiles)
    }
}
