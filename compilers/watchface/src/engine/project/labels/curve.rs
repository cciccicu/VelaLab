//! Rotate each glyph's vector outline around the midpoint of its advance.
//! Rasterizing after rotation preserves small strokes and the font's kerning.
use super::{parse, required};
use ab_glyph::{Font, Glyph, OutlineCurve, OutlinedGlyph, Point, PxScaleFactor, Rect, point};
use anyhow::{Context, Result, ensure};
use roxmltree::Node;

#[derive(Clone, Copy)]
pub(super) enum Area {
    Box(u16, u16),
    Arc { radius: u16, start: i16, sweep: i16 },
}

impl Area {
    pub(super) fn parse(n: Node<'_, '_>, (w, h): (u16, u16)) -> Result<Self> {
        if !["Radius", "StartAngle", "EndAngle"]
            .iter()
            .any(|&k| n.has_attribute(k))
        {
            return Ok(Self::Box(w, h));
        }
        ensure!(
            w == 0 && h == 0,
            "弧形文字由 Radius 决定尺寸，不接受 Width、Height"
        );
        let radius = parse::<u16>(required(n, "Radius")?, "Radius")?;
        let start = parse::<i16>(required(n, "StartAngle")?, "StartAngle")?;
        let end = parse::<i16>(required(n, "EndAngle")?, "EndAngle")?;
        ensure!((1..=512).contains(&radius), "Radius 应为 1..512");
        ensure!(
            (-360..=360).contains(&start) && (1..=360).contains(&start.abs_diff(end)),
            "StartAngle 应在 -360..360，角度跨度应为 1..360 度"
        );
        Ok(Self::Arc {
            radius,
            start,
            sweep: end - start,
        })
    }

    pub(super) fn baseline(
        self,
        size: u16,
        advance: f32,
        midline: f32,
        align: u8,
    ) -> Result<Option<Baseline>> {
        let Self::Arc {
            radius,
            start,
            sweep,
        } = self
        else {
            return Ok(None);
        };
        let radius = f32::from(radius);
        let direction = f32::from(sweep.signum());
        // Measure spacing near the middle of the glyphs. On the lower arc
        // their tops are closer together than the baseline would suggest.
        let advance_radius = radius + direction * midline;
        ensure!(advance_radius > 0., "半径太小，弧形文字会挤在圆心");
        let free = f32::from(sweep).to_radians().abs() - advance / advance_radius;
        ensure!(free >= 0., "文字过长，超出弧形范围，请增大半径或角度");
        Ok(Some(Baseline {
            radius,
            advance_radius,
            center: radius + f32::from(size),
            direction,
            angle: f32::from(start).to_radians() + direction * free * f32::from(align) / 2.,
        }))
    }
}

pub(super) struct Baseline {
    radius: f32,
    advance_radius: f32,
    pub center: f32,
    angle: f32,
    direction: f32,
}

impl Baseline {
    pub(super) fn glyph(
        &self,
        font: &impl Font,
        mut glyph: Glyph,
        scale: PxScaleFactor,
    ) -> Result<OutlinedGlyph> {
        let half = font.h_advance_unscaled(glyph.id) * 0.5;
        let angle = self.angle
            + self.direction * (glyph.position.x + half * scale.horizontal) / self.advance_radius;
        let (sin, cos) = angle.sin_cos();
        glyph.position = point(
            self.center + self.radius * sin,
            self.center - self.radius * cos,
        );
        rotate(
            font,
            glyph,
            scale,
            half,
            self.direction * sin,
            self.direction * cos,
        )
    }
}

pub(super) fn straight(
    font: &impl Font,
    mut glyph: Glyph,
    scale: PxScaleFactor,
    advance: f32,
    angle: i16,
) -> Result<OutlinedGlyph> {
    let (sin, cos) = (f32::from(angle) / 10.).to_radians().sin_cos();
    let dx = glyph.position.x - advance * 0.5;
    glyph.position = point(dx * cos, dx * sin);
    rotate(font, glyph, scale, 0., sin, cos)
}

fn rotate(
    font: &impl Font,
    glyph: Glyph,
    scale: PxScaleFactor,
    half: f32,
    sin: f32,
    cos: f32,
) -> Result<OutlinedGlyph> {
    let mut outline = font.outline(glyph.id).context("字符没有可用轮廓")?;
    let mut min = point(f32::INFINITY, f32::NEG_INFINITY);
    let mut max = point(f32::NEG_INFINITY, f32::INFINITY);
    // Font coordinates have an upward y axis. Include all control
    // points in the bounding rectangle, even for off-curve extrema.
    let mut rotate = |p: &mut Point| {
        let (x, y) = (p.x - half, p.y);
        p.x = x * cos + y * sin;
        p.y = y * cos - x * sin;
        min.x = min.x.min(p.x);
        min.y = min.y.max(p.y);
        max.x = max.x.max(p.x);
        max.y = max.y.min(p.y);
    };
    for curve in &mut outline.curves {
        use OutlineCurve::*;
        match curve {
            Line(a, b) => [a, b].into_iter().for_each(&mut rotate),
            Quad(a, b, c) => [a, b, c].into_iter().for_each(&mut rotate),
            Cubic(a, b, c, d) => [a, b, c, d].into_iter().for_each(&mut rotate),
        }
    }
    outline.bounds = Rect { min, max };
    Ok(OutlinedGlyph::new(glyph, outline, scale))
}
