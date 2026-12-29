//! SVG path data is an authoring primitive. Only pixels leave the compiler.
mod trail;

use super::{
    Node, Scene,
    controls::push,
    fields::binding,
    gradient::Gradient,
    layout::Rect,
    motion::{push_tiles, sampling, scale},
    required,
    style::{Paint, Style},
};
use crate::{
    engine::{
        assets::Images,
        generated::{Tiles, composite, rotate_onto},
        model::{Page, Shade},
    },
    files,
    picture::Picture,
};
use anyhow::{Context, Result, bail, ensure};
use zeno::{Cap, Command, Fill, Join, Mask, Stroke};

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
}

impl Default for PathStyle {
    fn default() -> Self {
        Self {
            fill: None,
            stroke: None,
            rule: Fill::NonZero,
            join: Join::Round,
        }
    }
}

fn view_box(view: Option<&str>, w: f64, h: f64) -> Result<[f64; 4]> {
    let Some(view) = view else {
        return Ok([0., 0., w, h]);
    };
    let mut values = view.split_ascii_whitespace();
    let mut next = || {
        values
            .next()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|n| n.is_finite())
            .context("viewBox 应为空格分隔的 x y 宽 高")
    };
    let rect = [next()?, next()?, next()?, next()?];
    ensure!(
        values.next().is_none() && rect[2] > 0. && rect[3] > 0.,
        "viewBox 需要四个数，宽高必须为正"
    );
    Ok(rect)
}

fn commands(n: Node<'_>, (width, height): (u16, u16)) -> Result<Vec<Command>> {
    use svgtypes::SimplePathSegment::*;
    let (w, h) = (f64::from(width), f64::from(height));
    let [left, top, vw, vh] = view_box(n.attribute("viewBox"), w, h)?;
    // Keep the transformed control polygon in the range of the
    // rasterizer's fixed-point edge arithmetic, including offscreen data.
    let point = |x: f64, y: f64| -> Result<zeno::Point> {
        let x = (x - left) * (w / vw);
        let y = (y - top) * (h / vh);
        ensure!(
            x.abs() <= 4096. && y.abs() <= 4096.,
            "path 坐标映射后应在 −4096..4096 像素之间"
        );
        Ok(zeno::Point::new(x as f32, y as f32))
    };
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
    pen: Stroke<'static>,
    shade: Shade,
    alpha: u8,
}

impl Drawing {
    fn new(n: Node<'_>, style: &Style, rect: Rect) -> Result<Self> {
        let size = rect.size()?;
        let (width, height) = size;
        let pixels = files::pixels(width.into(), height.into())?;
        let path = &style.path;
        let marker = n.has_attribute("marker");
        if n.has_attribute("value") {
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
                "path 的 background-color 用于进度底轨，需要 value"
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
        let cmds = commands(n, size)?;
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
        let mut pen = Stroke::new(f32::from(width));
        pen.join(path.join).cap(if style.dial.butt {
            Cap::Butt
        } else {
            Cap::Round
        });
        if let Some(background) = style.background {
            Brush::Flat(background).paint(&mut base, &cmds, pen);
        }
        Ok(Self {
            cmds,
            base,
            shade,
            pen,
            alpha: style.alpha,
        })
    }
}

fn opacity(mut pic: Picture, alpha: u8) -> Picture {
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
    ) -> Result<Rect> {
        let dynamic = n.has_attribute("value");
        if dynamic {
            self.leaf(
                n,
                &[
                    "d",
                    "viewBox",
                    "value",
                    "min",
                    "max",
                    "step",
                    "slices",
                    "refresh-ms",
                    "marker",
                    "marker-orient",
                    "action",
                    "hide-missing",
                    "render",
                ],
            )?;
        } else {
            self.leaf(n, &["d", "viewBox", "action"])?;
        }
        let rect = style.layout.explicit(parent)?;
        let mut drawing = Drawing::new(n, &style, rect)?;
        if !dynamic {
            if let Some(stroke) = &style.path.stroke {
                stroke.paint(&mut drawing.base, &drawing.cmds, drawing.pen);
            }
            let file = page.intern(opacity(drawing.base, drawing.alpha), drawing.shade)?;
            return self.static_layer(n, page, rect, file);
        }

        let tiles = self.trace(n, page, &drawing, style.path.stroke.as_ref())?;
        push_tiles(n, page, rect, tiles)?;
        if let Some(action) = n.attribute("action") {
            let hit = page.hit_area(self.action(action)?)?;
            push(n, page, rect, hit)?;
        }
        Ok(rect)
    }

    fn trace(
        &self,
        n: Node<'_>,
        page: &mut Page,
        drawing: &Drawing,
        stroke: Option<&Brush>,
    ) -> Result<Tiles> {
        let source = binding(n)?;
        let scale = scale(n)?;
        let size = (drawing.base.width, drawing.base.height);
        let sampling = sampling(n, size)?.context("路径需要预绘图集")?;
        let marker = n
            .attribute("marker")
            .map(|v| -> Result<_> {
                let file = self.image(v)?;
                ensure!(!file.varies(), "路径的 marker 不能随配色变化");
                Images::for_page(page, None).picture(&file)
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

        let trail = trail::Trail::new(&drawing.cmds)?;
        let mut path = Vec::new();
        sampling.paint(page, size, scale, source, drawing.shade, |fraction| {
            let tip = trail.trace(fraction, &mut path);
            let mut frame = drawing.base.clone();
            if !path.is_empty()
                && let Some(stroke) = stroke
            {
                stroke.paint(&mut frame, &path, drawing.pen);
            }
            if let Some(sprite) = &marker {
                // The path measures from pixel edges, the image sampler
                // numbers pixel centers. Convert both before rotating.
                let pivot = (
                    (f64::from(sprite.width) - 1.) / 2.,
                    (f64::from(sprite.height) - 1.) / 2.,
                );
                let center = (tip.center.0 - 0.5, tip.center.1 - 0.5);
                let angle = if follow { tip.angle } else { 0. };
                rotate_onto(&mut frame, sprite, center, pivot, angle, true);
            }
            opacity(frame, drawing.alpha)
        })
    }
}
