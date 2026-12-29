//! A slot transition destroys the previous group before subscribing its
//! replacement. Battery and health values are sampled, but the manager
//! suppresses unchanged values if another user kept that source alive.
//! Separate the controls that must persist from those the slot can own.
mod adjacent;

use super::selector::Selectors;
use super::subscriptions::{Subscriptions, has_reading, reading, triggers, unstable_reading};
use super::{Arm, Branch, Cycle, GroupStyle, Kind, Location, Page, Panel, PanelRole, Widget};
use crate::{engine::assets::Inputs, profiles::Selection};
use anyhow::{Context, Result, bail, ensure};
use std::collections::VecDeque;

#[derive(Clone, Copy)]
enum Switch<'a> {
    Native(&'a Subscriptions),
    Layers(&'a Selectors<'a>),
}

impl Page {
    // Firmware applies its shared position selector to every slot in
    // table 8, including condition switches. A switch has no position
    // table and jumps to (0,0) at any non-default index on p67. Keep the
    // slot at the origin and position its *contents*. A local group
    // preserves tap bounds and flex alignment.
    pub(super) fn anchor_switches(&mut self, canvas: (u16, u16)) -> Result<()> {
        for w in &mut self.widgets {
            let Kind::Group {
                style: GroupStyle::Choose,
                children: branches,
            } = &mut w.kind
            else {
                continue;
            };
            if (w.x, w.y) == (0, 0) {
                continue;
            }
            ensure!(
                w.x >= 0 && w.y >= 0,
                "{} 同页有可移动组件时，条件组的左上角不能越出屏幕",
                w.location
            );
            for branch in branches {
                branch.wrap_panel((w.x, w.y), canvas);
            }
            (w.x, w.y, w.size) = (0, 0, canvas);
        }
        Ok(())
    }

    pub(super) fn prepare_slots(
        &mut self,
        selection: Selection,
        inputs: &Inputs,
        editable_primary: bool,
    ) -> Result<()> {
        let capacity = selection.slot_capacity()?;
        let mut page = Subscriptions::for_page(&self.widgets, selection, editable_primary);
        let mut slots = Vec::with_capacity(self.widgets.len());
        let count = self.widgets.len();
        for mut w in std::mem::take(&mut self.widgets) {
            if let Some(super::Action::TimeZone) = w.action() {
                w = w.with_slot();
            }
            self.place_variants(&mut w)
                .with_context(|| w.location.clone())?;
            if w.kind.is_switch()
                && let Some(last) = slots.last_mut()
                && let Ok(plan) = &page
                && self.join_adjacent(last, &mut w, plan, capacity)?
            {
                continue;
            }
            slots.push(w);
        }
        if slots.len() != count {
            page = Ok(Subscriptions::collect(&slots));
        }
        let mut output = Vec::with_capacity(slots.len());
        for mut w in slots {
            let Kind::Group { style, children } = &mut w.kind else {
                output.push(w);
                continue;
            };
            match style {
                GroupStyle::Panel(_) => {}
                GroupStyle::Options { .. } => {
                    ensure!(
                        children.len() <= capacity,
                        "{} 可选组件最多支持 {capacity} 个候选项，当前有 {} 个",
                        w.location,
                        children.len()
                    );
                }
                GroupStyle::Choose => {
                    let arms = Arm::collect(children).with_context(|| w.location.clone())?;
                    validate(&arms).with_context(|| w.location.clone())?;
                    let native = page
                        .as_ref()
                        .map_err(ToString::to_string)
                        .and_then(|plan| fits(&arms, capacity).map(|()| plan));
                    let cycling = arms.iter().any(|a| a.panels.len() > 1);
                    if cycling && let Err(reason) = &native {
                        bail!("{} {reason}。cycle 轮换需要原生条件组", w.location);
                    }
                    // Preserve one slot for the whole cycle whenever possible.
                    // In particular two random slots draw independent indices.
                    let split = match &native {
                        Err(_) => true,
                        Ok(plan) if cycling => {
                            let drivers = triggers(children);
                            children.iter().any(|w| {
                                reading(w, &|code| plan.must_persist(code, &drivers)).is_some()
                            })
                        }
                        Ok(_) => children.iter().any(has_reading),
                    };
                    if split {
                        let location = w.location.clone();
                        let context = || match &native {
                            Err(reason) => {
                                format!("{location} {reason}。此条件组需使用单个数据源的状态图层")
                            }
                            Ok(_) => location.to_string(),
                        };
                        let selectors;
                        let mode = match &native {
                            Ok(plan) => Switch::Native(plan),
                            Err(_) => {
                                selectors = Selectors::new(
                                    &arms,
                                    inputs,
                                    selection.profile.global_recolor(),
                                )
                                .with_context(context)?;
                                Switch::Layers(&selectors)
                            }
                        };
                        let cases = std::mem::take(children);
                        self.partition(&w, cases, &mut output, mode)
                            .with_context(context)?;
                        continue;
                    }
                }
            }
            output.push(w);
        }
        // Lifting a panel can move another subscription out with it.
        // Two runs on opposite sides of a lifted layer are also distinct
        // slots, even when their conditions are identical.
        self.widgets = output;
        self.stabilize_readings()
    }

    fn partition(
        &mut self,
        slot: &Widget,
        branches: Vec<Widget>,
        out: &mut Vec<Widget>,
        mode: Switch<'_>,
    ) -> Result<()> {
        let triggers = triggers(&branches);
        let random = branches
            .iter()
            .any(|w| matches!(w.kind.branch(), Some((Branch::Next(Cycle::Random), _))));
        let mut runs = 0;
        let mut cases = branches
            .into_iter()
            .map(|w| Case::from_branch(self, w))
            .collect::<Result<Vec<_>>>()?;
        // If the complete sequence of readings agrees, retain it once
        // regardless of ownership. Otherwise only lift what must persist.
        let all = cases[1..].iter().all(|c| cases[0].same_readings(c));
        let pin = |code| match mode {
            Switch::Native(page) => all || page.must_persist(code, &triggers),
            Switch::Layers(_) => true,
        };
        let can_change = |w: &Widget| match mode {
            Switch::Native(_) => reading(w, &pin).is_none(),
            Switch::Layers(plan) => plan.accepts(w),
        };
        // Consume each branch in paint order. Runs between two readings can
        // have different lengths, including zero, in different branches.
        while cases.iter().any(|c| !c.items.is_empty()) {
            // Leave a shared selector in its original form. Shared punctuation
            // between two persistent readings also needs no separate slot.
            let shared = cases[0].items.front().is_some_and(|first| {
                (matches!(first.kind, Kind::Static { button: None, .. })
                    || matches!(mode, Switch::Layers(layers) if layers.accepts(first)))
                    && cases[1..]
                        .iter()
                        .all(|c| c.items.front().is_some_and(|w| same(w, first)))
            });
            if !shared && cases.iter().any(|c| c.has_run(&can_change)) {
                if let Switch::Layers(layers) = mode {
                    let layer = cases
                        .iter_mut()
                        .map(|c| {
                            if c.has_run(&can_change) {
                                c.items.pop_front()
                            } else {
                                None
                            }
                        })
                        .collect::<Vec<_>>();
                    layers.layer(self, slot, &layer, out)?;
                    continue;
                }
                runs += 1;
                ensure!(
                    !random || runs == 1,
                    "随机轮换不能分拆到多个条件组，请将共用的读数移到组外"
                );
                let children: Vec<_> = cases
                    .iter_mut()
                    .map(|c| c.take_run(self, &can_change))
                    .collect::<Result<_>>()?;
                out.push(Widget {
                    location: slot.location.clone(),
                    name: slot.name.clone(),
                    x: slot.x,
                    y: slot.y,
                    size: slot.size,
                    kind: Kind::Group {
                        style: GroupStyle::Choose,
                        children,
                    },
                });
                continue;
            }
            let sample = cases
                .iter()
                .find_map(|c| c.items.front())
                .context("缺少读数")?;
            if !cases
                .iter()
                .all(|c| c.items.front().is_some_and(|w| same(w, sample)))
            {
                ensure!(
                    matches!(mode, Switch::Native(_)),
                    "{} 按状态图切换时，可切换同源图集或取值范围有限的同源图片数字。其他读数、点击动作和动态控件须在各分支保持相同顺序、位置和样式",
                    sample.location
                );
                let (location, code) = reading(sample, &pin).context("未找到需保留的读数")?;
                return Err(unstable_reading(location, code, &triggers));
            }
            let mut w = cases[0].items.pop_front().unwrap();
            for branch in &mut cases[1..] {
                branch.items.pop_front();
            }
            w.x = w.x.checked_add(slot.x).context("条件组叠加后 X 溢出")?;
            w.y = w.y.checked_add(slot.y).context("条件组叠加后 Y 溢出")?;
            out.push(w);
        }
        Ok(())
    }
}

struct Case {
    location: Location,
    name: String,
    size: (u16, u16),
    test: Branch,
    items: VecDeque<Widget>,
}

impl Case {
    fn from_branch(page: &mut Page, mut w: Widget) -> Result<Self> {
        // Preserve automatic positioning as an indivisible panel. Lifting
        // one label alone would change how firmware lays out its siblings.
        if matches!(&w.kind,Kind::Group{style:GroupStyle::Panel(p),..} if p.layout.is_some()) {
            w.wrap_panel((0, 0), w.size);
        }
        let Kind::Group {
            style: GroupStyle::Panel(mut panel),
            mut children,
        } = w.kind
        else {
            bail!("需要条件分支")
        };
        let PanelRole::Branch(test) = std::mem::take(&mut panel.role) else {
            bail!("缺少分支条件")
        };
        page.separate_hit_area(&w.location, w.size, &mut panel, &mut children)?;
        Ok(Self {
            location: w.location,
            name: w.name,
            size: w.size,
            test,
            items: children.into(),
        })
    }
    fn same_readings(&self, other: &Self) -> bool {
        same_sequence(
            self.items.iter().filter(|w| has_reading(w)),
            other.items.iter().filter(|w| has_reading(w)),
        )
    }
    fn has_run(&self, can_change: &impl Fn(&Widget) -> bool) -> bool {
        self.items.front().is_some_and(can_change)
    }
    fn take_run(
        &mut self,
        page: &mut Page,
        can_change: &impl Fn(&Widget) -> bool,
    ) -> Result<Widget> {
        let mut children = Vec::new();
        while self.has_run(can_change) {
            children.push(self.items.pop_front().unwrap());
        }
        if children.is_empty() {
            // The renderer rejects groups with zero members. Preserve this
            // test and its priority with one transparent, non-interactive cell.
            children.push(Widget {
                location: self.location.clone(),
                name: String::new(),
                x: 0,
                y: 0,
                size: (4, 4),
                kind: Kind::Static {
                    file: page.solid_box(4, 4, "000000", 0)?,
                    button: None,
                },
            });
        }
        let panel = Panel {
            role: PanelRole::Branch(self.test.clone()),
            ..Panel::default()
        };
        Ok(Widget {
            location: self.location.clone(),
            name: self.name.clone(),
            x: 0,
            y: 0,
            size: self.size,
            kind: Kind::Group {
                style: GroupStyle::Panel(panel),
                children,
            },
        })
    }
}

// The slot and condition tables share a generation-specific count limit.
// Older readers skip a slot, or select the wrong default, on overflow.
fn fits(arms: &[Arm<'_>], limit: usize) -> Result<(), String> {
    if arms.len() > limit {
        return Err(format!(
            "原生条件组最多支持 {limit} 个分支，含默认项共有 {} 个",
            arms.len()
        ));
    }
    for arm in arms {
        let location = &arm.panels[0].location;
        if arm.panels.len() > limit {
            return Err(format!(
                "{location} 每个分支最多轮换 {limit} 个面板，当前有 {} 个",
                arm.panels.len()
            ));
        }
        if let Some(c) = arm.test {
            c.check_capacity(limit)
                .map_err(|message| format!("{location} {message}"))?;
        }
    }
    Ok(())
}

fn validate(arms: &[Arm<'_>]) -> Result<()> {
    ensure!(
        (2..=255).contains(&arms.len()),
        "条件组需要 2..255 个分支，末项为 else"
    );
    for (index, arm) in arms.iter().enumerate() {
        ensure!(
            arm.test.is_none() == (index + 1 == arms.len()),
            "{} 只有最后一项应为 else",
            arm.panels[0].location
        );
        for panel in arm.panels {
            ensure!(
                panel
                    .kind
                    .branch()
                    .is_some_and(|(_, children)| !children.is_empty()),
                "{} 条件组分支缺少成员",
                panel.location
            );
        }
    }
    Ok(())
}

fn same_sequence<'a>(
    mut a: impl Iterator<Item = &'a Widget>,
    mut b: impl Iterator<Item = &'a Widget>,
) -> bool {
    loop {
        match (a.next(), b.next()) {
            (None, None) => return true,
            (Some(x), Some(y)) if same(x, y) => {}
            _ => return false,
        }
    }
}

// Ignore source locations; all geometry, behavior and resource references
// must match. Animations restart on entry and cannot be lifted.
fn same(a: &Widget, b: &Widget) -> bool {
    if (a.x, a.y, a.size) != (b.x, b.y, b.size) {
        return false;
    }
    match (&a.kind, &b.kind) {
        (
            Kind::Group {
                style: GroupStyle::Panel(p),
                children: x,
            },
            Kind::Group {
                style: GroupStyle::Panel(q),
                children: y,
            },
        ) => p.role == PanelRole::Plain && p == q && same_sequence(x.iter(), y.iter()),
        (Kind::Group { .. } | Kind::Animation(_) | Kind::Entry(_), _) => false,
        (x, y) => x == y,
    }
}
