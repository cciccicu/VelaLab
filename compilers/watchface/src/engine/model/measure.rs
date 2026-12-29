//! Intrinsic layout boxes for inputs that don't declare all dimensions.
//! A digit's origin is its alignment anchor. A native hand is placed by
//! the unrotated bitmap, even when most of its sweep lies outside it.
use super::{Direction, Flow, GroupStyle, Kind, NumberOrigin, Page, Panel, Widget};
use crate::{engine::assets::Inputs, typography::Area};
use anyhow::{Context, Result, bail, ensure};

#[derive(Default)]
pub(in crate::engine) struct Metrics {
    pub size: (u16, u16),
    /// Distance from the box's top left to the native placement point.
    pub anchor: (i32, i32),
}

impl Page {
    pub fn measure(&self, w: &Widget, inputs: Option<&Inputs>) -> Result<Metrics> {
        let dimensions = |file: &super::ImageRef| self.dimensions(file, inputs);
        let mut anchor = (0, 0);
        let size = match &w.kind {
            Kind::Static { file, .. } => dimensions(file)?,
            Kind::Animation(anim) => dimensions(anim.first()?)?,
            Kind::Atlas { files, .. } => dimensions(files.first().context("缺少首帧")?)?,
            Kind::Digits(run) => {
                let size = run.measure(dimensions)?;
                if matches!(run.origin, NumberOrigin::Anchor) {
                    anchor.0 = run.align.offset(size.0.into());
                }
                size
            }
            Kind::SystemText(text) => match text.area {
                Area::Bounds { width, height, .. } => (width, height),
                Area::Arc { .. } => bail!("弧形文字请显式设置外层宽高"),
            },
            Kind::Progress(track) => {
                let (fg_w, fg_h) = dimensions(&track.foreground)?;
                let (bg_w, bg_h) = track
                    .background
                    .as_ref()
                    .map(dimensions)
                    .transpose()?
                    .unwrap_or_default();
                (fg_w.max(bg_w), fg_h.max(bg_h))
            }
            Kind::Pointer(hand) => {
                // The touch target belongs to the dial, not to the thin
                // hand at zero degrees. Enclose its farthest corner.
                let (width, height) = dimensions(&hand.file)?;
                let (x, y) = (i32::from(hand.pivot.0), i32::from(hand.pivot.1));
                let dx = x.max(i32::from(width) - x);
                let dy = y.max(i32::from(height) - y);
                let r = f64::from(dx).hypot(f64::from(dy)).ceil() as i32;
                let side = u16::try_from(2 * r).context("指针旋转范围超出可用尺寸")?;
                anchor = (r - x, r - y);
                (side, side)
            }
            Kind::Group {
                style: GroupStyle::Panel(panel),
                children,
            } => self.panel_size(children, panel.layout, w.size, inputs)?,
            _ => bail!("此控件无法推算尺寸，请显式设置宽高"),
        };
        Ok(Metrics { size, anchor })
    }

    /// LVGL repositions each direct child. Keep the cells of a single
    /// label (or the hands of one dial) together, including their local
    /// anchors. Simple values remain free to grow and shrink at runtime.
    pub fn flow_item(&mut self, start: usize, size: (u16, u16)) -> Result<()> {
        let items = &self.widgets[start..];
        let Some(first) = items.first() else {
            return Ok(());
        };
        let anchored = match &first.kind {
            Kind::Pointer(_) => true,
            Kind::Atlas { rotation, .. } => rotation.is_some(),
            Kind::Digits(run) => run.hide_missing,
            _ => false,
        };
        if items.len() == 1 && (first.x, first.y) == (0, 0) && !anchored {
            return Ok(());
        }
        let size = self.panel_size(items, None, size, None)?;
        let location = first.location.clone();
        let children = self.widgets.split_off(start);
        self.widgets.push(Widget {
            location,
            name: String::new(),
            x: 0,
            y: 0,
            size,
            kind: Kind::Group {
                style: GroupStyle::Panel(Panel::default()),
                children,
            },
        });
        Ok(())
    }

    fn panel_size(
        &self,
        items: &[Widget],
        flow: Option<Flow>,
        declared: (u16, u16),
        inputs: Option<&Inputs>,
    ) -> Result<(u16, u16)> {
        let (mut width, mut height) = (0, 0);
        for (i, item) in items.iter().enumerate() {
            let measured =
                if (declared.0 == 0 && item.size.0 == 0) || (declared.1 == 0 && item.size.1 == 0) {
                    self.measure(item, inputs)
                        .with_context(|| item.location.clone())?
                } else {
                    Metrics::default()
                };
            let (w, h) = complete(item.size, measured.size);
            ensure!(
                (w != 0 || declared.0 != 0) && (h != 0 || declared.1 != 0),
                "{} 无法确定子项范围，请指定控件或外层的宽高（w 和 h）",
                item.location
            );
            let (w, h) = (i64::from(w), i64::from(h));
            if let Some(layout) = flow {
                let gap = if i == 0 { 0 } else { i64::from(layout.gap) };
                match layout.direction {
                    Direction::Row => {
                        width += w + gap;
                        height = height.max(h);
                    }
                    Direction::Column => {
                        height += h + gap;
                        width = width.max(w);
                    }
                }
            } else {
                width = width.max(i64::from(item.x) - i64::from(measured.anchor.0) + w);
                height = height.max(i64::from(item.y) - i64::from(measured.anchor.1) + h);
            }
        }
        if declared.0 != 0 {
            width = declared.0.into();
        }
        if declared.1 != 0 {
            height = declared.1.into();
        }
        ensure!(
            (1..=65535).contains(&width) && (1..=65535).contains(&height),
            "自动计算分组尺寸为 {width}×{height}，请核对位置和间距或给出宽高（w 和 h）"
        );
        Ok((width as u16, height as u16))
    }

    pub fn infer_area(&self, widget: &mut Widget, inputs: Option<&Inputs>) -> Result<()> {
        if widget.size.0 != 0 && widget.size.1 != 0 {
            return Ok(());
        }
        let needs_area = match &widget.kind {
            Kind::Group {
                style: GroupStyle::Panel(panel),
                ..
            } => panel.action.is_some() || panel.layout.is_some() || widget.size != (0, 0),
            Kind::Static {
                button: Some(_), ..
            } => true,
            _ => false,
        };
        if needs_area {
            widget.size = complete(widget.size, self.measure(widget, inputs)?.size);
        }
        Ok(())
    }
}

fn complete((width, height): (u16, u16), natural: (u16, u16)) -> (u16, u16) {
    (
        if width == 0 { natural.0 } else { width },
        if height == 0 { natural.1 } else { height },
    )
}
