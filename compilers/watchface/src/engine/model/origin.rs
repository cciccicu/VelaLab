//! Stock renderers accept signed page coordinates, but discard members
//! with negative local coordinates. Move the parent's origin and apply the
//! inverse translation to its members. Sibling cases share one origin.
use super::{GroupStyle, Kind, Location, Page, Panel, PanelRole, SlotMode, Widget};
use crate::engine::assets::Inputs;
use anyhow::{Context, Result, ensure};

impl Widget {
    /// Position presets share their slot's coordinate space. Panel contents
    /// and image pivots are local and stay in place.
    pub(in crate::engine) fn translate(&mut self, (dx, dy): (i32, i32)) -> Result<()> {
        self.x = (i32::from(self.x) + dx)
            .try_into()
            .context("移动后 X 坐标溢出")?;
        self.y = (i32::from(self.y) + dy)
            .try_into()
            .context("移动后 Y 坐标溢出")?;
        if let Kind::Group {
            style:
                GroupStyle::Options {
                    mode: SlotMode::Positions(positions),
                    ..
                },
            ..
        } = &mut self.kind
        {
            for point in positions {
                *point = super::groups::checked_position(
                    i32::from(point.0) + dx,
                    i32::from(point.1) + dy,
                )?;
            }
        }
        Ok(())
    }

    // Keep layout and action bounds together when positioning a branch
    // inside another box. Only the wrapper owns the condition or choice.
    pub(super) fn wrap_panel(&mut self, (x, y): (i16, i16), size: (u16, u16)) {
        let Kind::Group {
            style: GroupStyle::Panel(panel),
            children,
        } = &mut self.kind
        else {
            return;
        };
        let mut inner = std::mem::take(panel);
        panel.role = std::mem::take(&mut inner.role);
        let content = Widget {
            location: self.location.clone(),
            // A menu caption belongs to the choice, not its inner layout.
            name: String::new(),
            x,
            y,
            size: std::mem::replace(&mut self.size, size),
            kind: Kind::Group {
                style: GroupStyle::Panel(inner),
                children: std::mem::take(children),
            },
        };
        children.push(content);
    }
}

impl Page {
    // Table 8 places a slot, not its individual variants. Resolve their
    // local offsets before comparing layers or splitting out subscriptions.
    // A negative offset moves the common slot origin and all its presets.
    pub(super) fn place_variants(&mut self, slot: &mut Widget) -> Result<()> {
        let Kind::Group {
            style: GroupStyle::Choose | GroupStyle::Options { .. },
            children,
        } = &slot.kind
        else {
            return Ok(());
        };
        if children.iter().all(|w| (w.x, w.y) == (0, 0)) {
            return Ok(());
        }
        let origin = children
            .iter()
            .fold((0, 0), |(x, y), w| (x.min(w.x), y.min(w.y)));
        self.rebase(slot, origin)
    }

    pub(super) fn adjust_origins(&mut self, inputs: &Inputs) -> Result<()> {
        if !self
            .widgets
            .iter()
            .any(|w| matches!(w.kind, Kind::Group { .. }))
        {
            return Ok(());
        }
        let mut widgets = std::mem::take(&mut self.widgets);
        for w in &mut widgets {
            self.adjust(w, inputs).with_context(|| w.location.clone())?;
        }
        self.widgets = widgets;
        Ok(())
    }

    fn adjust(&mut self, w: &mut Widget, inputs: &Inputs) -> Result<()> {
        let Kind::Group { style, children } = &mut w.kind else {
            return Ok(());
        };
        let auto = matches!(style,GroupStyle::Panel(p) if p.layout.is_some());
        for item in children.iter_mut() {
            let before = (item.x, item.y);
            self.adjust(item, inputs)
                .with_context(|| item.location.clone())?;
            ensure!(
                !auto || (item.x, item.y) == before,
                "{} 自动排版内的子面板不能向左上方越界，否则固件会覆盖调整后的坐标",
                item.location
            );
        }
        // A choice or condition branch has no element of its own.
        let origin = match style {
            GroupStyle::Panel(panel) => {
                if panel.role != PanelRole::Plain || panel.layout.is_some() {
                    return Ok(());
                }
                self.origin(children, inputs)?
            }
            _ => {
                let mut point = (0, 0);
                for branch in children.iter() {
                    if let Kind::Group {
                        style: GroupStyle::Panel(panel),
                        children,
                    } = &branch.kind
                        && panel.layout.is_none()
                    {
                        let (x, y) = self.origin(children, inputs)?;
                        point = (x.min(point.0), y.min(point.1));
                    }
                }
                point
            }
        };
        if origin == (0, 0) {
            return Ok(());
        }
        self.rebase(w, origin)
    }

    fn rebase(&mut self, w: &mut Widget, origin: (i16, i16)) -> Result<()> {
        w.translate((origin.0.into(), origin.1.into()))?;
        let Kind::Group { style, children } = &mut w.kind else {
            return Ok(());
        };
        let dx = -i32::from(origin.0);
        let dy = -i32::from(origin.1);
        if matches!(style, GroupStyle::Panel(_)) {
            self.move_contents(w, (dx, dy))
        } else {
            for branch in children {
                let delta = (dx + i32::from(branch.x), dy + i32::from(branch.y));
                (branch.x, branch.y) = (0, 0);
                if delta != (0, 0) {
                    self.move_contents(branch, delta)
                        .with_context(|| branch.location.clone())?;
                }
            }
            Ok(())
        }
    }

    fn origin(&self, items: &[Widget], inputs: &Inputs) -> Result<(i16, i16)> {
        let mut origin = (0i16, 0i16);
        for item in items {
            let mut point = (item.x, item.y);
            if let Kind::Atlas {
                rotation: Some(rotation),
                files,
                ..
            } = &item.kind
            {
                let path = files.first().context("旋转图集缺少图片")?;
                let size = self
                    .dimensions(path, Some(inputs))
                    .with_context(|| item.location.clone())?;
                point = rotation.placement(point, size)?;
            }
            origin = (origin.0.min(point.0), origin.1.min(point.1));
        }
        Ok(origin)
    }

    pub(super) fn separate_hit_area(
        &mut self,
        location: &Location,
        size: (u16, u16),
        panel: &mut Panel,
        children: &mut Vec<Widget>,
    ) -> Result<()> {
        // Moving visual layers must not move or resize the hit area.
        // Put it behind the contents so child buttons keep precedence.
        if let Some(action) = panel.action.take() {
            children.insert(
                0,
                Widget {
                    location: location.clone(),
                    name: String::new(),
                    x: 0,
                    y: 0,
                    size,
                    kind: self.hit_area(action)?,
                },
            );
        }
        Ok(())
    }

    pub(super) fn move_contents(&mut self, w: &mut Widget, (dx, dy): (i32, i32)) -> Result<()> {
        if let Kind::Group { children, .. } = &w.kind {
            ensure!(!children.is_empty(), "分组需要子控件");
        }
        if matches!(&w.kind,Kind::Group{style:GroupStyle::Panel(p),..} if p.layout.is_some()) {
            w.wrap_panel((0, 0), w.size);
        }
        let Kind::Group {
            style: GroupStyle::Panel(panel),
            children,
        } = &mut w.kind
        else {
            return Ok(());
        };
        self.separate_hit_area(&w.location, w.size, panel, children)?;
        let fixed = w.size != (0, 0);
        let mut extent = (i32::from(w.size.0) + dx, i32::from(w.size.1) + dy);
        for child in children {
            child
                .translate((dx, dy))
                .with_context(|| child.location.clone())?;
            extent.0 = extent.0.max(i32::from(child.x) + i32::from(child.size.0));
            extent.1 = extent.1.max(i32::from(child.y) + i32::from(child.size.1));
        }
        // Keep the full redraw area. A child that extends past the right
        // edge can otherwise disappear on a partial refresh.
        if fixed {
            w.size = (
                extent.0.try_into().context("调整分组宽度后溢出")?,
                extent.1.try_into().context("调整分组高度后溢出")?,
            );
        }
        Ok(())
    }
}
