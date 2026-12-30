//! Equally spaced radial marks. In a live dial, generate only the native
//! thresholds where another whole mark lights up, even for large step goals.
use super::super::{motion::grid, parse};
use super::{
    Drawing, Node, Page, Rect, Scene, Style, binding, fraction, opacity, point, required, scale,
};
use crate::{engine::generated::Sampling, scale::Scale};
use anyhow::{Context, Result, ensure};
use zeno::Command;

fn positions(rect: Rect, style: &Style, count: u16) -> Result<Vec<Command>> {
    let dial = &style.dial;
    let (x, y) = dial.origin(rect.local())?;
    let (inner, outer) = dial.tick_radii(rect)?;
    let sweep = dial.sweep()?;
    // A partial scale includes both endpoints. Don't paint 12 twice on
    // a clock. A single mark always starts at the requested angle.
    let gaps = if sweep.abs() == 3600 {
        count
    } else {
        (count - 1).max(1)
    };
    let mut commands = Vec::with_capacity(2 * usize::from(count));
    for i in 0..count {
        let angle = f64::from(dial.start) + f64::from(sweep) * f64::from(i) / f64::from(gaps);
        let (sin, cos) = (angle / 10.).to_radians().sin_cos();
        let end = |r| point(f64::from(x) + r * sin, f64::from(y) - r * cos);
        commands.push(Command::MoveTo(end(inner)?));
        commands.push(Command::LineTo(end(outer)?));
    }
    Ok(commands)
}

fn levels(scale: Scale, count: u16, tiles: u16) -> Result<Vec<(i32, u16)>> {
    let (min, max) = scale.fixed()?;
    let span = u64::from(max.abs_diff(min));
    let total = u64::from(count);
    ensure!(
        total.min(span) <= 254 * u64::from(tiles),
        "刻度图集超过 255 帧，请减小 count 或增加 slices"
    );
    // Invert floor((value - min) * count / span) at each boundary.
    // For a coarse source, a single increment can light several ticks.
    let mut levels = vec![(min, 0)];
    for i in 1..=count {
        let delta = (span * u64::from(i)).div_ceil(total);
        let at = (i64::from(min) + delta as i64) as i32;
        let last = levels.last_mut().unwrap();
        if last.0 == at {
            last.1 = i;
        } else {
            levels.push((at, i));
        }
    }
    Ok(levels)
}

impl Scene<'_> {
    pub(in super::super) fn ticks(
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
                    "count",
                    "action",
                    "value",
                    "min",
                    "max",
                    "refresh-ms",
                    "slices",
                    "hide-missing",
                ],
            )?;
        } else {
            self.leaf(n, &["count", "action", "progress"])?;
        }
        let count: u16 = parse(required(n, "count")?, "count")?;
        ensure!((1..=3600).contains(&count), "ticks 的 count 应为 1..3600");
        let rect = style.layout.place(parent, (parent.width, parent.height))?;
        let size = rect.size()?;
        let ink = style.path.stroke.as_ref().context("ticks 需要 stroke")?;
        let drawing = Drawing::new(n, &style, rect, positions(rect, &style, count)?)?;
        let draw = |lit: u16| {
            let mut frame = drawing.base.clone();
            drawing
                .pen
                .outline(ink, &mut frame, &drawing.cmds[..usize::from(lit) * 2]);
            opacity(frame, drawing.alpha)
        };
        if !dynamic {
            let progress = n
                .attribute("progress")
                .map(fraction)
                .transpose()?
                .unwrap_or(1.);
            // Keep exact percentage boundaries like 58% of 50 marks.
            let lit = (progress * f64::from(count) + 1e-10).floor() as u16;
            let file = page.intern(draw(lit), drawing.shade)?;
            return self.static_layer(n, page, rect, file);
        }
        let sampler = Sampling {
            grid: grid(n, size)?,
            trim: true,
            ..Sampling::new(1)
        };
        let tiles = sampler.paint_series(
            page,
            size,
            binding(n)?,
            drawing.shade,
            |tiles| levels(scale(n)?, count, tiles),
            draw,
        )?;
        self.push_tiles(n, page, rect, tiles)
    }
}
