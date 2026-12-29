//! Apply an exact quarter-turn before emitting firmware records. The layout
//! box changes orientation, but the data sources, z-order and hit areas live
//! on. Image references carry the transform through palette substitution.
use super::{
    Geometry, GroupStyle, ImageRef, Kind, NumberOrigin, Page, PanelRole, Picture, Progress, Widget,
};
use crate::typography::Area;
use anyhow::{Context, Result, bail, ensure};

type Point = (i16, i16);
type Size = (u16, u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i16)]
pub(in crate::engine) enum Turn {
    Right = 1,
    Half = 2,
    Left = -1,
}

impl ImageRef {
    /// A tap icon anchored at the top left of a larger hit rectangle
    /// changes corners when turned. Generated transparent touch proxies
    /// always stay at (0, 0) regardless of their actual bitmap size.
    pub fn button_origin(&self, hit: Size, icon: Size) -> Result<Point> {
        match self {
            Self::Turned(inner, turn) if matches!(**inner, Self::File(_)) => {
                let at = turn.origin(turn.size(hit), (0, 0), turn.size(icon))?;
                ensure!(at.0 >= 0 && at.1 >= 0, "旋转按钮的点击范围需覆盖图片");
                Ok(at)
            }
            _ => Ok((0, 0)),
        }
    }
}

impl Turn {
    pub fn from_tenths(angle: i16) -> Result<Option<Self>> {
        ensure!(angle % 900 == 0, "rotate 需要 90 度的整数倍");
        Ok(Self::quarters(angle / 900))
    }

    fn quarters(steps: i16) -> Option<Self> {
        match steps.rem_euclid(4) {
            1 => Some(Self::Right),
            2 => Some(Self::Half),
            3 => Some(Self::Left),
            _ => None,
        }
    }

    pub(super) fn then(self, other: Self) -> Option<Self> {
        Self::quarters(self as i16 + other as i16)
    }

    pub fn size(self, (w, h): Size) -> Size {
        if self == Self::Half { (w, h) } else { (h, w) }
    }

    fn angle(self, angle: i16) -> i16 {
        // Keep angles in the native signed domain, including composed
        // rotations of nested groups and already rotated controls.
        (angle % 3600 + self as i16 * 900 + 1800).rem_euclid(3600) - 1800
    }

    // Rectangle origins are at pixel edges. A zero-size rectangle is an
    // anchor (e.g. the top alignment point for a live number).
    pub fn origin(self, (w, h): Size, (x, y): Point, (a, b): Size) -> Result<Point> {
        let (x, y) = (i32::from(x), i32::from(y));
        let right = i32::from(w) - x - i32::from(a);
        let bottom = i32::from(h) - y - i32::from(b);
        let (x, y) = match self {
            Self::Right => (bottom, x),
            Self::Half => (right, bottom),
            Self::Left => (y, right),
        };
        Ok((
            x.try_into().context("旋转后 X 超出范围")?,
            y.try_into().context("旋转后 Y 超出范围")?,
        ))
    }

    pub fn pixels(self, source: Picture) -> Picture {
        let (w, h) = (usize::from(source.width), usize::from(source.height));
        let (width, height) = self.size((source.width, source.height));
        let mut rgba = vec![0; source.rgba.len()];
        for (i, pixel) in source.rgba.chunks_exact(4).enumerate() {
            let (x, y) = (i % w, i / w);
            let to = match self {
                Self::Right => x * h + h - 1 - y,
                Self::Half => w * h - 1 - i,
                Self::Left => (w - 1 - x) * h + y,
            };
            rgba[4 * to..4 * to + 4].copy_from_slice(pixel);
        }
        Picture {
            width,
            height,
            rgba,
        }
    }

    pub fn apply(
        self,
        page: &Page,
        size: Size,
        offset: Point,
        children: &mut [Widget],
    ) -> Result<()> {
        ensure!(size.0 != 0 && size.1 != 0, "旋转分组需要明确的宽高");
        for child in children {
            self.control(page, size, child)
                .with_context(|| child.location.clone())?;
            child.x = child.x.checked_add(offset.0).context("旋转分组 X 溢出")?;
            child.y = child.y.checked_add(offset.1).context("旋转分组 Y 溢出")?;
        }
        Ok(())
    }

    fn progress(self, bar: &mut Progress, size: Size) -> Result<()> {
        bar.foreground.turn(self);
        if let Some(bg) = &mut bar.background {
            bg.turn(self);
        }
        match &mut bar.geometry {
            Geometry::Line { start, end, marker } => {
                *start = self.origin(size, *start, (0, 0))?;
                *end = self.origin(size, *end, (0, 0))?;
                if let Some(m) = marker {
                    m.offset = self.origin((0, 0), m.offset, (0, 0))?;
                    m.image.turn(self);
                }
            }
            Geometry::Arc {
                center,
                start_tenths,
                ..
            } => {
                *center = self.origin(size, *center, (0, 0))?;
                *start_tenths = self.angle(*start_tenths);
            }
        }
        Ok(())
    }

    fn control(self, page: &Page, bounds: Size, w: &mut Widget) -> Result<()> {
        let pos = (w.x, w.y);
        let dims = |image: &ImageRef| page.dimensions(image, None);
        let rect = |size| self.origin(bounds, pos, size);
        let anchor = |pivot: Point| -> Result<Point> {
            let at = (
                w.x.checked_add(pivot.0).context("旋转中心 X 溢出")?,
                w.y.checked_add(pivot.1).context("旋转中心 Y 溢出")?,
            );
            let (x, y) = self.origin(bounds, at, (0, 0))?;
            Ok((
                x.checked_sub(pivot.0).context("旋转后 X 溢出")?,
                y.checked_sub(pivot.1).context("旋转后 Y 溢出")?,
            ))
        };
        (w.x, w.y) = match &mut w.kind {
            Kind::Static { file, button } => {
                let size = if button.is_some() {
                    w.size
                } else {
                    dims(file)?
                };
                file.turn(self);
                rect(size)?
            }
            Kind::Animation(anim) => {
                let size = dims(anim.first()?)?;
                for clip in &mut anim.clips {
                    for file in &mut clip.files {
                        file.turn(self);
                    }
                }
                rect(size)?
            }
            Kind::Atlas {
                files,
                rotation: None,
                ..
            } => {
                let size = dims(files.first().context("图集缺少首帧")?)?;
                for file in files {
                    file.turn(self);
                }
                rect(size)?
            }
            Kind::Atlas {
                files,
                rotation: Some(rotation),
                ..
            } => {
                let size = dims(files.first().context("图集缺少首帧")?)?;
                let at = rotation.placement(pos, size)?;
                rotation.degrees = self.angle(rotation.degrees * 10) / 10;
                rotation.pivot = Some((0, 0));
                self.origin(bounds, at, (0, 0))?
            }
            Kind::Digits(run) => {
                let mut x = w.x;
                if run.origin == NumberOrigin::LeftEdge {
                    let unit = run
                        .suffix
                        .as_ref()
                        .map(dims)
                        .transpose()?
                        .unwrap_or_default()
                        .0;
                    let glyph = dims(run.files.first().context("数字图集缺少首帧")?)?.0;
                    x = run.anchor(w.x, glyph, unit)?;
                    run.origin = NumberOrigin::Anchor;
                }
                run.angle = self.angle(run.angle);
                self.origin(bounds, (x, w.y), (0, 0))?
            }
            Kind::SystemText(text) => match &mut text.area {
                Area::Bounds {
                    width,
                    angle_tenths,
                    ..
                } => {
                    ensure!(*width > 0, "分组旋转需要系统文字明确宽度");
                    *angle_tenths = self.angle(*angle_tenths);
                    anchor((text.align.offset((*width).into()) as i16, 0))?
                }
                Area::Arc { start_tenths, .. } => {
                    *start_tenths = self.angle(*start_tenths);
                    rect(w.size)?
                }
            },
            Kind::Pointer(hand) => {
                hand.start_tenths = self.angle(hand.start_tenths);
                anchor(hand.pivot)?
            }
            Kind::Progress(bar) => {
                self.progress(bar, w.size)?;
                rect(w.size)?
            }
            Kind::Group {
                style: GroupStyle::Panel(panel),
                children,
            } if panel.role == PanelRole::Plain && panel.layout.is_none() => {
                self.apply(page, w.size, (0, 0), children)?;
                rect(w.size)?
            }
            Kind::Group { .. } => bail!("分组旋转需要固定排版，不能包含自动排版、条件或可编辑组件"),
            Kind::Entry(_) => bail!("分组旋转不能包含应用入口"),
        };
        w.size = self.size(w.size);
        Ok(())
    }
}
