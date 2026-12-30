//! Rows and columns use fixed design-time layout. A panel, editable slot or
//! conditional branch survives into the watch and owns local children.
use super::{
    Node, Scene,
    controls::{keys, push},
    fields::{numeric, optional},
    layout::{self, Rect},
    localized, location, required,
    style::Style,
};
use crate::engine::{
    model::{
        Align, Branch, Choice, Cycle, Direction, Flow, GroupStyle, ImageRef, Kind, Page, Panel,
        PanelRole, SlotMode, Turn, Widget, positions,
    },
    project::condition,
};
use anyhow::{Context, Result, bail, ensure};

#[derive(Default)]
pub(super) struct Packing {
    pub direction: Option<Direction>,
    pub main: Option<Align>,
    pub cross: Option<Align>,
    pub items: Option<Align>,
    pub gap: Option<i16>,
}

impl Packing {
    fn flow(self) -> Result<Option<Flow>> {
        let Some(direction) = self.direction else {
            ensure!(
                self.main.or(self.cross).or(self.items).is_none() && self.gap.is_none(),
                "设置动态对齐或 gap 时需要 flex-direction"
            );
            return Ok(None);
        };
        let cross = self.cross.unwrap_or(Align::Center);
        Flow {
            direction,
            main: self.main.unwrap_or(Align::Center),
            cross,
            items: self.items.unwrap_or(cross),
            gap: self.gap.unwrap_or_default(),
        }
        .checked()
        .map(Some)
    }
}

impl Scene<'_> {
    /// Advance by the child's authored box even when it emits multiple
    /// records or the rotated needle itself starts outside that box.
    pub(super) fn stack(
        &self,
        n: Node<'_>,
        parent: Rect,
        style: Style,
        page: &mut Page,
        depth: u8,
        axis: Direction,
    ) -> Result<Rect> {
        keys(n, &[])?;
        let rect = style.layout.place(parent, (parent.width, parent.height))?;
        // Map (x,y) to (main,cross) and back with the same permutation.
        let axes = |x, y| match axis {
            Direction::Row => (x, y),
            Direction::Column => (y, x),
        };
        let (length, breadth) = axes(rect.width, rect.height);
        let mut cursor = 0.;
        let mut boxes = Vec::new();
        let gap = f64::from(style.packing.gap.unwrap_or_default());
        for item in self.children(n) {
            let start = page.widgets.len();
            let (dx, dy) = axes(cursor, 0.);
            let cell = Rect {
                x: rect.x + dx,
                y: rect.y + dy,
                ..rect
            };
            let placed = self
                .control(item, cell, &style.text, page, depth + 1, false)
                .with_context(|| location(item))?;
            let (len, cross) = axes(placed.width, placed.height);
            ensure!(len + gap >= 0., "{} gap 导致顺序倒置", location(item));
            if style.packing.main.is_some() || style.packing.items.is_some() {
                boxes.push((placed, cross, start..page.widgets.len()));
            }
            cursor += len + gap;
        }

        // Align the authored box as a unit. Round its final origin once,
        // keeping all records (including taps) at their relative offsets.
        let offset = |align, free| match align {
            Some(Align::End) => free,
            Some(Align::Center) => free / 2.,
            _ => 0.,
        };
        let main = offset(style.packing.main, length - (cursor - gap));
        for (item, cross, range) in boxes {
            let (dx, dy) = axes(main, offset(style.packing.items, breadth - cross));
            let delta =
                |from, by| -> Result<i32> {
                    Ok(i32::from(layout::coordinate(from + by)?)
                        - i32::from(layout::coordinate(from)?))
                };
            let shift = (delta(item.x, dx)?, delta(item.y, dy)?);
            for widget in &mut page.widgets[range] {
                widget
                    .translate(shift)
                    .with_context(|| widget.location.clone())?;
            }
        }
        Ok(rect)
    }

    fn fixed_image(&self, path: &str) -> Result<ImageRef> {
        let file = self.image(path)?;
        ensure!(!file.varies(), "候选项缩略图和焦点图不能随配色变化");
        Ok(file)
    }

    fn panel_role(&self, n: Node<'_>) -> Result<Panel> {
        let parent = n.parent_element().context("分组缺少父节点")?;
        let role = match n.tag_name().name() {
            "group" => {
                keys(n, &[])?;
                PanelRole::Plain
            }
            "panel" => {
                keys(n, &["action"])?;
                PanelRole::Plain
            }
            "when" | "otherwise" => {
                ensure!(
                    parent.has_tag_name("choose"),
                    "条件分支应直接放在 choose 中"
                );
                PanelRole::Branch(if n.has_tag_name("when") {
                    keys(n, &["action", "test", "cycle"])?;
                    let expression = required(n, "test")?;
                    ensure!(expression.trim() != "else", "无条件的末项请用 otherwise");
                    condition::branch(expression, "test", numeric)?
                } else {
                    keys(n, &["action", "cycle"])?;
                    Branch::Otherwise
                })
            }
            "choice" => {
                ensure!(
                    parent.has_tag_name("options"),
                    "choice 应直接放在 options 中"
                );
                keys(n, &["name", "thumbnail", "focus", "action"])?;
                let name = required(n, "name")?;
                ensure!(
                    name.len() <= 36 && !name.chars().any(char::is_control),
                    "候选项 name 需要 1..36 个 UTF-8 字节的单行文字"
                );
                PanelRole::Choice(Choice {
                    thumbnail: self.fixed_image(required(n, "thumbnail")?)?,
                    focus: n
                        .attribute("focus")
                        .map(|s| self.fixed_image(s))
                        .transpose()?,
                    localized_name: localized::attributes(n, None, name, 36)?,
                })
            }
            _ => unreachable!(),
        };
        Ok(Panel {
            role,
            layout: None,
            action: n.attribute("action").map(|v| self.action(v)).transpose()?,
        })
    }

    pub(super) fn panel(
        &self,
        n: Node<'_>,
        parent: Rect,
        style: Style,
        page: &mut Page,
        depth: u8,
    ) -> Result<Rect> {
        let mut panel = self.panel_role(n)?;
        panel.layout = style.packing.flow()?;
        let turn = Turn::from_tenths(style.angle)?;
        ensure!(
            turn.is_none() || panel.layout.is_none(),
            "分组 rotate 需要固定排版，不能同时指定 flex-direction"
        );
        if let Some(order) = n.attribute("cycle") {
            let PanelRole::Branch(test) = panel.role else {
                bail!("cycle 只能用于 when 或 otherwise")
            };
            ensure!(
                panel.layout.is_none() && panel.action.is_none() && turn.is_none(),
                "轮换时请把自动排版、动作和旋转写在各个 panel 上"
            );
            let order = match order {
                "forward" => Cycle::Forward,
                "reverse" => Cycle::Reverse,
                "random" => Cycle::Random,
                _ => bail!("cycle 需要 forward、reverse 或 random"),
            };
            let rect = style.layout.place(parent, (parent.width, parent.height))?;
            let mut branch = test;
            let start = page.widgets.len();
            for candidate in self.children(n) {
                ensure!(
                    candidate.has_tag_name("panel"),
                    "{} 轮换分支只能包含 panel",
                    location(candidate)
                );
                self.control(candidate, rect, &style.text, page, depth + 1, false)
                    .with_context(|| location(candidate))?;
                let Some(Widget {
                    kind:
                        Kind::Group {
                            style: GroupStyle::Panel(panel),
                            ..
                        },
                    ..
                }) = page.widgets.last_mut()
                else {
                    bail!("{} 需要轮换面板", location(candidate))
                };
                panel.role = PanelRole::Branch(branch);
                branch = Branch::Next(order);
            }
            ensure!(
                page.widgets.len() - start >= 2,
                "轮换分支在本次构建中至少需要两个 panel"
            );
            return Ok(rect);
        }
        let mut rect = style.layout.place(parent, (parent.width, parent.height))?;
        let start = page.widgets.len();
        self.draw(
            n,
            rect.local(),
            &style.text,
            page,
            depth + 1,
            panel.layout.is_some(),
        )?;
        let mut children = page.widgets.split_off(start);
        ensure!(!children.is_empty(), "分组缺少本次构建可见的子控件");
        if let Some(turn) = turn {
            let size = rect.size()?;
            if turn != Turn::Half {
                // Percent translations position the final box. Children use
                // percentages of the original, unturned local drawing area.
                let [dx, dy] = style.layout.translate;
                rect.x += dx.of(rect.height) - dx.of(rect.width);
                rect.y += dy.of(rect.width) - dy.of(rect.height);
                std::mem::swap(&mut rect.width, &mut rect.height);
            }
            if n.has_tag_name("group") {
                turn.apply(page, size, rect.pos()?, &mut children)?;
                page.widgets.extend(children);
                return Ok(rect);
            }
            turn.apply(page, size, (0, 0), &mut children)?;
        }
        let kind = Kind::Group {
            style: GroupStyle::Panel(panel),
            children,
        };
        push(n, page, rect, kind)
    }

    pub(super) fn switch(
        &self,
        n: Node<'_>,
        parent: Rect,
        style: Style,
        page: &mut Page,
        depth: u8,
    ) -> Result<Rect> {
        keys(n, &[])?;
        let rect = style.layout.place(parent, (parent.width, parent.height))?;
        let start = page.widgets.len();
        for branch in self.children(n) {
            ensure!(
                matches!(branch.tag_name().name(), "when" | "otherwise"),
                "{} choose 下需要 when 或 otherwise",
                location(branch)
            );
            self.control(branch, rect.local(), &style.text, page, depth + 1, false)
                .with_context(|| location(branch))?;
        }
        let children = page.widgets.split_off(start);
        push(
            n,
            page,
            rect,
            Kind::Group {
                style: GroupStyle::Choose,
                children,
            },
        )
    }

    fn position(&self, n: Node<'_>, rect: Rect, style: &Style) -> Result<(u16, u16)> {
        self.leaf(n, &[])?;
        let layout = self.sheet.resolve(n, &style.text)?.layout;
        ensure!(
            layout.width.is_none() && layout.height.is_none(),
            "position 沿用组件尺寸"
        );
        let (x, y) = layout.place(rect, (rect.width, rect.height))?.pos()?;
        ensure!(x >= 0 && y >= 0, "组件位置不能为负数");
        Ok((x as u16, y as u16))
    }

    pub(super) fn options(
        &self,
        n: Node<'_>,
        parent: Rect,
        style: Style,
        page: &mut Page,
        depth: u8,
    ) -> Result<Rect> {
        keys(n, &["default", "focus", "link"])?;
        let mut rect = style.layout.place(parent, (parent.width, parent.height))?;
        let default = n.attribute("default").map(str::to_owned);
        let focus = n
            .attribute("focus")
            .map(|s| self.fixed_image(s))
            .transpose()?;
        let mut names = std::collections::HashSet::new();
        let mut points = Vec::new();
        let start = page.widgets.len();
        for child in self.children(n) {
            match child.tag_name().name() {
                "position" => points.push(
                    self.position(child, rect, &style)
                        .with_context(|| location(child))?,
                ),
                "choice" => {
                    self.control(child, rect.local(), &style.text, page, depth + 1, false)
                        .with_context(|| location(child))?;
                    let name = required(child, "name")?;
                    ensure!(
                        names.insert(name),
                        "{} 候选项 {name:?} 重复",
                        location(child)
                    );
                }
                "panel" => {
                    self.control(child, rect.local(), &style.text, page, depth + 1, false)
                        .with_context(|| location(child))?;
                }
                _ => bail!(
                    "{} options 只能包含 position、choice 或单个 panel",
                    location(child)
                ),
            }
        }
        let positions = if points.is_empty() {
            vec![]
        } else {
            let list = positions(points.into_iter().map(Ok))?;
            (rect.x, rect.y) = (list[0].0.into(), list[0].1.into());
            list
        };
        let children = page.widgets.split_off(start);
        if children.len() != names.len() {
            ensure!(
                children.len() == 1 && names.is_empty() && !positions.is_empty(),
                "options 中的 panel 需要可选位置，不可与其他 panel 或 choice 混用"
            );
            ensure!(
                default.is_none() && focus.is_none() && !n.has_attribute("link"),
                "只有位置的 panel 不使用 default、focus 或 link"
            );
        }
        let style = GroupStyle::Options {
            focus,
            default,
            mode: SlotMode::new(positions, optional(n, "link")?)?,
        };
        push(n, page, rect, Kind::Group { style, children })
    }
}
