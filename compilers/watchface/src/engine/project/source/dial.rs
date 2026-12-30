//! CSS geometry for native gauges and progress tracks. Points are local
//! to the dial box. A transform-origin instead refers to the bitmap.
use super::{
    layout::{Rect, distance},
    length::{Length, Viewport},
    style::angle,
};
use crate::engine::model::{ArcMarker, Geometry, ImageRef, LineMarker};
use crate::{engine::text::Area, typography::Radial};
use anyhow::{Context, Result, bail, ensure};
use zeno::Cap;

pub(super) const CENTER: [Length; 2] = [const { Length::Percent(50.) }; 2];

#[derive(Default)]
pub(super) struct Dial {
    center: Option<[Length; 2]>,
    pub start: i16,
    sweep: Option<i16>,
    radius: Option<Length>,
    tick_length: Option<Length>,
    pub radial: Option<Radial>,
    from: Option<[Length; 2]>,
    to: Option<[Length; 2]>,
    thickness: Option<Length>,
    cap: Option<Cap>,
    marker_radius: Option<Length>,
    marker_offset: Option<[Length; 2]>,
}

pub(super) enum DialProperty {
    Center([Length; 2]),
    Start(i16),
    Sweep(i16),
    Radius(Length),
    TickLength(Length),
    Radial(Radial),
    From([Length; 2]),
    To([Length; 2]),
    Width(Length),
    LineCap(Cap),
    MarkerRadius(Length),
    MarkerOffset([Length; 2]),
}

impl DialProperty {
    pub fn parse(key: &str, s: &str, viewport: Viewport) -> Result<Self> {
        Ok(match key {
            "center" => Self::Center(viewport.pair(s)?),
            "start-angle" => Self::Start(angle(s)?),
            "sweep-angle" => Self::Sweep(angle(s)?),
            "radial-align" => Self::Radial(Radial::parse(Some(s))?),
            "radius" => Self::Radius(viewport.length(s)?),
            "tick-length" => Self::TickLength(viewport.length(s)?),
            "from" => Self::From(viewport.pair(s)?),
            "to" => Self::To(viewport.pair(s)?),
            "stroke-width" => Self::Width(viewport.length(s)?),
            "stroke-linecap" => Self::LineCap(match s {
                "round" => Cap::Round,
                "butt" => Cap::Butt,
                "square" => Cap::Square,
                _ => bail!("stroke-linecap 应为 round、butt 或 square"),
            }),
            "marker-radius" => Self::MarkerRadius(viewport.length(s)?),
            "marker-offset" => Self::MarkerOffset(viewport.pair(s)?),
            _ => bail!("未知样式属性 {key:?}"),
        })
    }

    pub fn apply(&self, dial: &mut Dial, tag: &str) -> Result<()> {
        use DialProperty::*;
        match (self, tag) {
            (Center(v), "arc" | "hand" | "gauge" | "arc-text" | "ticks") => {
                dial.center = Some(v.clone())
            }
            (Start(v), "arc" | "gauge" | "arc-text" | "ticks") => dial.start = *v,
            (Sweep(v), "arc" | "gauge" | "arc-text" | "ticks") => dial.sweep = Some(*v),
            (Radius(v), "arc" | "arc-text" | "ticks") => dial.radius = Some(v.clone()),
            (TickLength(v), "ticks") => dial.tick_length = Some(v.clone()),
            (TickLength(_), _) => bail!("tick-length 只适用于 ticks"),
            (Radial(v), "arc-text") => dial.radial = Some(*v),
            (Radial(_), _) => bail!("radial-align 只适用于弧形文字"),
            (From(v), "line") => dial.from = Some(v.clone()),
            (To(v), "line") => dial.to = Some(v.clone()),
            (Width(v), "line" | "arc" | "path" | "ticks") => dial.thickness = Some(v.clone()),
            (LineCap(Cap::Square), "line" | "arc") => {
                bail!("line 和 arc 只支持 round 或 butt，方头请用 path 的 stroke-linecap:square")
            }
            (LineCap(v), "line" | "arc" | "path" | "ticks") => dial.cap = Some(*v),
            (MarkerRadius(v), "arc") => dial.marker_radius = Some(v.clone()),
            (MarkerOffset(v), "line") => dial.marker_offset = Some(v.clone()),
            (Center(_), _) => bail!("<{tag}> 不支持 center"),
            (Start(_) | Sweep(_), _) => bail!("<{tag}> 不支持 start-angle 或 sweep-angle"),
            (Radius(_) | MarkerRadius(_), _) => bail!("<{tag}> 不支持此半径属性"),
            (From(_) | To(_) | MarkerOffset(_), _) => {
                bail!("from、to 和 marker-offset 只适用于 line")
            }
            (Width(_) | LineCap(_), _) => {
                bail!("stroke-width 和 stroke-linecap 只适用于 line、arc、path 或 ticks")
            }
        }
        Ok(())
    }
}

impl Dial {
    pub fn sweep(&self) -> Result<i16> {
        let sweep = self.sweep.unwrap_or(3600);
        ensure!(sweep != 0, "sweep-angle 不能为 0");
        Ok(sweep)
    }
    pub fn origin(&self, rect: Rect) -> Result<(i16, i16)> {
        rect.point(self.center.as_ref().unwrap_or(&CENTER))
    }
    pub fn curve(&self, rect: Rect, margin: u16) -> Result<(Rect, Area)> {
        let side = rect.width.min(rect.height);
        let radius = distance(
            self.radius
                .as_ref()
                .map_or(side / 2. - f64::from(margin), |r| r.of(side)),
        )
        .context("弧形文字 radius")?;
        ensure!(radius <= 512, "弧形文字半径不能超过 512px");
        let (x, y) = self.origin(rect)?;
        let half = f64::from(radius + margin);
        let ink = Rect {
            x: f64::from(x) - half,
            y: f64::from(y) - half,
            width: 2. * half,
            height: 2. * half,
        };
        Ok((
            ink,
            Area::Arc {
                radius,
                start_tenths: self.start,
                sweep_tenths: self.sweep()?,
            },
        ))
    }

    pub fn width(&self, rect: Rect) -> Result<u16> {
        let width = self.thickness.as_ref().unwrap_or(&Length::Pixels(4.));
        distance(width.of(rect.width.min(rect.height))).context("stroke-width")
    }

    pub fn cap(&self) -> Cap {
        self.cap.unwrap_or(Cap::Round)
    }

    pub fn tick_radii(&self, rect: Rect) -> Result<(f64, f64)> {
        let side = rect.width.min(rect.height);
        let inset = if self.cap() == Cap::Butt {
            0.
        } else {
            f64::from(self.width(rect)?) / 2.
        };
        let radius = self
            .radius
            .as_ref()
            .map_or(side / 2. - inset, |r| r.of(side));
        let length = self
            .tick_length
            .as_ref()
            .map_or(0.08 * side, |v| v.of(side));
        ensure!(
            radius.is_finite() && length > 0. && length <= radius,
            "刻度的 tick-length 应为正数且不超过 radius"
        );
        Ok((radius - length, radius))
    }
    pub fn line(&self, rect: Rect, image: Option<ImageRef>) -> Result<Geometry> {
        ensure!(
            image.is_some() || self.marker_offset.is_none(),
            "marker-offset 需要 marker"
        );
        let start = rect.point(
            self.from
                .as_ref()
                .unwrap_or(&[Length::Pixels(0.), Length::Percent(50.)]),
        )?;
        let end = rect.point(
            self.to
                .as_ref()
                .unwrap_or(&[Length::Percent(100.), Length::Percent(50.)]),
        )?;
        ensure!(start != end, "进度线 from 与 to 重合");
        let offset = rect.point(self.marker_offset.as_ref().unwrap_or(&Default::default()))?;
        Ok(Geometry::Line {
            start,
            end,
            marker: image.map(|image| LineMarker { image, offset }),
        })
    }
    pub fn arc(&self, rect: Rect, thickness: u16, image: Option<ImageRef>) -> Result<Geometry> {
        ensure!(
            image.is_some() || self.marker_radius.is_none(),
            "marker-radius 需要 marker"
        );
        let side = rect.width.min(rect.height);
        let radius = distance(
            self.radius
                .as_ref()
                .map_or((side - f64::from(thickness)) * 0.5, |r| r.of(side)),
        )
        .context("radius")?;
        let marker_radius = self
            .marker_radius
            .as_ref()
            .map(|r| distance(r.of(side)))
            .transpose()?
            .unwrap_or(radius);
        Ok(Geometry::Arc {
            center: self.origin(rect)?,
            radius,
            start_tenths: self.start,
            sweep_tenths: self.sweep()?,
            marker: image.map(|image| ArcMarker {
                image,
                radius: marker_radius,
            }),
        })
    }
}
