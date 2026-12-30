//! Percentages and translations compose in canvas space. Only the final
//! native rows require integer coordinates and dimensions.
use super::length::Length;
use anyhow::{Result, ensure};

#[derive(Default)]
pub(super) struct Layout {
    pub left: Length,
    pub top: Length,
    pub width: Option<Length>,
    pub height: Option<Length>,
    pub translate: [Length; 2],
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Layout {
    pub fn place(&self, parent: Rect, default: (f64, f64)) -> Result<Rect> {
        let width = self
            .width
            .as_ref()
            .map_or(default.0, |v| v.of(parent.width));
        let height = self
            .height
            .as_ref()
            .map_or(default.1, |v| v.of(parent.height));
        ensure!(
            width > 0. && height > 0. && width.is_finite() && height.is_finite(),
            "width 和 height 必须是有效正数"
        );
        let x = parent.x + self.left.of(parent.width) + self.translate[0].of(width);
        let y = parent.y + self.top.of(parent.height) + self.translate[1].of(height);
        ensure!(
            x.is_finite() && y.is_finite(),
            "left、top 或 translate 超出范围"
        );
        Ok(Rect {
            x,
            y,
            width,
            height,
        })
    }

    pub fn original(&self, parent: Rect, size: (u16, u16)) -> Result<Rect> {
        ensure!(
            self.width.is_none() && self.height.is_none(),
            "使用原图尺寸，不接受 width 或 height"
        );
        self.place(parent, (size.0.into(), size.1.into()))
    }

    pub fn explicit(&self, parent: Rect) -> Result<Rect> {
        ensure!(
            self.width.is_some() && self.height.is_some(),
            "需要明确设置 width 和 height"
        );
        self.place(parent, (0., 0.))
    }
}

// Decimal percentages can land a few floating-point steps below a half
// after nesting. Correct only this rounding noise, then round away from 0.
pub(super) fn pixel(n: f64) -> f64 {
    let a = n.abs();
    let half = a.floor() + 0.5;
    if (a - half).abs() <= f64::EPSILON * 16. * a.max(1.) {
        half.copysign(n).round()
    } else {
        n.round()
    }
}

pub(super) fn distance(n: f64) -> Result<u16> {
    let value = pixel(n);
    ensure!(
        (1.0..=65535.).contains(&value),
        "长度 {n} 像素取整后应在 1..65535"
    );
    Ok(value as u16)
}

pub(super) fn coordinate(n: f64) -> Result<i16> {
    let rounded = pixel(n);
    ensure!(
        (i16::MIN as f64..=i16::MAX as f64).contains(&rounded),
        "坐标 {n} 超出范围"
    );
    Ok(rounded as i16)
}

impl Rect {
    pub fn canvas((w, h): (u16, u16)) -> Self {
        Self {
            x: 0.,
            y: 0.,
            width: w.into(),
            height: h.into(),
        }
    }
    // Round the viewport once, even for negative fractional origins. Rounding
    // the sum instead can open a one-pixel gap between adjoining tiles.
    pub fn tile(self, (dx, dy): (u16, u16), size: (u16, u16)) -> Result<Self> {
        let (x, y) = self.pos()?;
        Ok(Self {
            x: f64::from(x) + f64::from(dx),
            y: f64::from(y) + f64::from(dy),
            ..Self::canvas(size)
        })
    }
    pub fn local(self) -> Self {
        Self {
            x: 0.,
            y: 0.,
            ..self
        }
    }
    pub fn point(self, [x, y]: &[Length; 2]) -> Result<(i16, i16)> {
        Ok((
            coordinate(self.x + x.of(self.width))?,
            coordinate(self.y + y.of(self.height))?,
        ))
    }
    pub fn size(self) -> Result<(u16, u16)> {
        let (w, h) = (pixel(self.width), pixel(self.height));
        ensure!(
            (1.0..=65535.).contains(&w) && (1.0..=65535.).contains(&h),
            "width 或 height 取整后超出范围，得到 {w}×{h}"
        );
        Ok((w as u16, h as u16))
    }
    pub fn pos(self) -> Result<(i16, i16)> {
        Ok((coordinate(self.x)?, coordinate(self.y)?))
    }
}
