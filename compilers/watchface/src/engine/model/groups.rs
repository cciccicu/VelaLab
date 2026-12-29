use super::{Align, Condition, ImageRef, Kind, Project, Widget};
use crate::profiles::{MAX_POSITIONS, Selection};
use anyhow::{Result, ensure};

#[derive(Clone, PartialEq)]
pub(in crate::engine) enum Action {
    /// System application identifier, independent of group flag bits.
    Shortcut(u8),
    /// A dedicated table-8 slot, not a launcher shortcut.
    TimeZone,
    Workout(u32),
    QuickApp(String),
    Lua(String),
}

#[derive(Clone, PartialEq)]
pub(in crate::engine) enum Branch {
    When(Condition),
    Otherwise,
    // Additional panels use the preceding condition. Keeping all panels
    // at the same level makes positioning and tap bounds identical for
    // single- and multi-target branches.
    Next(Cycle),
}

#[derive(Clone, Copy, PartialEq)]
#[repr(u16)]
pub(in crate::engine) enum Cycle {
    Forward = 0,
    Reverse = 1,
    Random = 2,
}

impl Widget {
    fn continuation(&self) -> Option<Cycle> {
        match self.kind.branch() {
            Some((Branch::Next(order), _)) => Some(*order),
            _ => None,
        }
    }
}

pub(in crate::engine) struct Arm<'a> {
    pub test: Option<&'a Condition>,
    pub order: Cycle,
    pub panels: &'a [Widget],
}

impl<'a> Arm<'a> {
    pub fn collect(children: &'a [Widget]) -> Result<Vec<Self>> {
        let mut arms = Vec::new();
        for panels in children.chunk_by(|_, next| next.continuation().is_some()) {
            let first = &panels[0];
            let Some((branch, _)) = first.kind.branch() else {
                anyhow::bail!("{} 需要条件分支", first.location)
            };
            let test = match branch {
                Branch::When(c) => Some(c),
                Branch::Otherwise => None,
                Branch::Next(_) => anyhow::bail!("{} 缺少首个轮换面板", first.location),
            };
            let order = panels
                .get(1)
                .and_then(Widget::continuation)
                .unwrap_or(Cycle::Forward);
            arms.push(Self {
                test,
                order,
                panels,
            });
        }
        Ok(arms)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::engine) struct Comparison {
    pub source: [u8; 2],
    pub op: Operator,
    pub value: i32,
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::engine) enum Operator {
    Equal,
    Greater,
    AtLeast,
    Less,
    AtMost,
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::engine) enum Direction {
    Row,
    Column,
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::engine) struct Flow {
    pub direction: Direction,
    pub main: Align,
    pub cross: Align,
    pub items: Align,
    pub gap: i16,
}

impl Flow {
    pub fn checked(self) -> Result<Self> {
        ensure!(
            self.gap.unsigned_abs() <= 511,
            "排版间距 gap 应在 -511..511 之间"
        );
        Ok(self)
    }
}

/// A firmware option record can carry positions or a key shared with
/// another page. They use the same field and cannot be combined.
#[derive(Clone, PartialEq)]
pub(in crate::engine) enum SlotMode {
    Fixed,
    Positions(Vec<(u16, u16)>),
    Linked { key: u8, order: ChoiceOrder },
}

/// Authored choices have stable names. In a native table the stored
/// index is the identity; the captions may differ between pages.
#[derive(Clone, PartialEq)]
pub(in crate::engine) enum ChoiceOrder {
    ByName,
    AsListed,
}

impl SlotMode {
    pub fn new(points: Vec<(u16, u16)>, link: Option<u8>) -> Result<Self> {
        if let Some(key) = link {
            ensure!(points.is_empty(), "联动组件 link 不能同时设置可选位置");
            ensure!((1..=9).contains(&key), "联动组件 link 需要 1..9 的编号");
            Ok(Self::Linked {
                key,
                order: ChoiceOrder::ByName,
            })
        } else if points.is_empty() {
            Ok(Self::Fixed)
        } else {
            Ok(Self::Positions(points))
        }
    }
}

#[derive(Clone, PartialEq)]
pub(in crate::engine) enum GroupStyle {
    Options {
        focus: Option<ImageRef>,
        default: Option<String>,
        mode: SlotMode,
    },
    Choose,
    Panel(Panel),
}

/// A branch and an editable choice have different owners. Neither
/// has an independently positioned element at the page level.
#[derive(Clone, Default, PartialEq)]
pub(in crate::engine) enum PanelRole {
    #[default]
    Plain,
    Choice(Choice),
    Branch(Branch),
}

#[derive(Clone, Default, PartialEq)]
pub(in crate::engine) struct Panel {
    pub role: PanelRole,
    pub action: Option<Action>,
    pub layout: Option<Flow>,
}

#[derive(Clone, PartialEq)]
pub(in crate::engine) struct Choice {
    pub thumbnail: ImageRef,
    pub focus: Option<ImageRef>,
    pub localized_name: Option<super::Translations>,
}

impl Widget {
    // A timezone action is dispatched by a slot containing one ordinary
    // panel. Give it the same position handling as other table-8 controls.
    pub(super) fn with_slot(mut self) -> Self {
        let (x, y) = (self.x, self.y);
        (self.x, self.y) = (0, 0);
        Self {
            location: self.location.clone(),
            name: String::new(),
            x,
            y,
            size: self.size,
            kind: Kind::Group {
                style: GroupStyle::Options {
                    focus: None,
                    default: None,
                    mode: SlotMode::Fixed,
                },
                children: vec![self],
            },
        }
    }

    /// A single ordinary panel may follow positions without a choice
    /// name, thumbnail or focus image. A standalone tap uses a static icon.
    pub(in crate::engine) fn slot_panel(&self) -> Option<&Self> {
        let Kind::Group {
            style: GroupStyle::Options { .. },
            children,
        } = &self.kind
        else {
            return None;
        };
        let [only] = children.as_slice() else {
            return None;
        };
        match &only.kind {
            Kind::Group {
                style: GroupStyle::Panel(panel),
                ..
            } if panel.role == PanelRole::Plain => Some(only),
            Kind::Static {
                button: Some(Action::TimeZone),
                ..
            } => Some(only),
            _ => None,
        }
    }

    pub(in crate::engine) fn is_time_zone_slot(&self) -> bool {
        matches!(
            self.slot_panel().and_then(Self::action),
            Some(Action::TimeZone)
        )
    }
}

impl Project {
    pub(in crate::engine) fn prepare_groups(&mut self, selection: Selection) -> Result<()> {
        self.link_choices()?;
        let editable = self.editable();
        for (index, page) in self.pages.iter_mut().enumerate() {
            page.prepare_slots(selection, &self.inputs, editable && index == 0)?;
            page.prepare_numbers(&self.inputs)?;
            page.adjust_origins(&self.inputs)?;
        }
        self.link_positions()
    }

    // The editor uses a single position selector, sized from the first
    // style. Each choice moves all slots on that page. A slot without
    // coordinates otherwise jumps to (0,0) on the first swipe.
    fn link_positions(&mut self) -> Result<()> {
        let mut primary = 0;
        for (i, page) in self.pages.iter_mut().enumerate() {
            let slots = page
                .widgets
                .iter_mut()
                .filter_map(|w| {
                    let picker = w.is_time_zone_slot();
                    if let Kind::Group {
                        style: GroupStyle::Options { mode, .. },
                        ..
                    } = &mut w.kind
                    {
                        Some((mode, w.x, w.y, &w.location, picker))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            let Some(count) = slots.iter().find_map(|(mode, ..)| match mode {
                SlotMode::Positions(p) => Some(p.len()),
                _ => None,
            }) else {
                continue;
            };
            // Time zone slots can follow the position menu but the device
            // only creates that menu for an ordinary movable component.
            ensure!(
                slots.iter().any(
                    |(mode, _, _, _, picker)| !picker && matches!(mode, SlotMode::Positions(_))
                ),
                "{} timezone 的位置需要同页的普通可移动组件提供位置菜单",
                slots[0].3
            );
            if i == 0 {
                primary = count;
            }
            ensure!(
                primary != 0,
                "{} 固件从第一套样式生成位置菜单，请将带有可移动组件的样式放在首位",
                slots[0].3
            );
            let location = slots[0].3;
            let mut presets = vec![Vec::new(); primary];
            for (mode, x, y, loc, _) in slots {
                let SlotMode::Positions(positions) = mode else {
                    ensure!(
                        !matches!(mode, SlotMode::Linked { .. }),
                        "{loc} 联动组件不能与可移动组件同页"
                    );
                    ensure!(
                        (0..=1023).contains(&x) && (0..=1023).contains(&y),
                        "{loc} 和可移动组件同页时，固定组件的坐标 ({x},{y}) 也需要在 0..1023 内"
                    );
                    *mode = SlotMode::Positions(vec![(x as u16, y as u16); primary]);
                    continue;
                };
                ensure!(
                    positions.len() == primary,
                    "{loc} 的位置数为 {}，所有可移动组件应与首套样式的位置数 {primary} 一致",
                    positions.len()
                );
                for (preset, &point) in presets.iter_mut().zip(positions.iter()) {
                    preset.push(point);
                }
            }
            let mut seen = std::collections::HashSet::new();
            for (j, points) in presets.into_iter().enumerate() {
                ensure!(
                    seen.insert(points),
                    "{location} 页面 {} 的第 {} 套位置与前面的组合重复",
                    i + 1,
                    j + 1
                );
            }
        }
        if primary != 0 {
            for page in self.pages.iter_mut().filter(|p| !p.theme.aod) {
                page.anchor_switches(self.profile.canvas)?;
            }
        }
        Ok(())
    }
}

pub(super) fn checked_position(x: i32, y: i32) -> Result<(u16, u16)> {
    ensure!(
        (0..=1023).contains(&x) && (0..=1023).contains(&y),
        "可选位置 ({x},{y}) 的坐标超出 0..1023"
    );
    Ok((x as u16, y as u16))
}

/// Position choices are absolute screen coordinates. The renderer picks
/// the first pair on a fresh install and remembers the index thereafter.
pub(in crate::engine) fn positions(
    pairs: impl Iterator<Item = Result<(u16, u16)>>,
) -> Result<Vec<(u16, u16)>> {
    let mut result = Vec::new();
    for pair in pairs {
        let (x, y) = pair?;
        ensure!(
            result.len() < MAX_POSITIONS,
            "可选位置超过 {MAX_POSITIONS} 个"
        );
        result.push(checked_position(x.into(), y.into())?);
    }
    ensure!(result.len() >= 2, "可移动组件至少需要两个位置");
    Ok(result)
}
