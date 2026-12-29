//! A trigger, a text field, a gauge and its bounds can all subscribe to
//! the same source. Count independent lifetimes, not uses in the XML.
use super::{FrameMap, GroupStyle, Kind, Location, Page, Widget};
use crate::profiles::{Feature, Selection};
use anyhow::{Context, Result};
use std::collections::{HashMap, HashSet};

pub(super) type Source = [u8; 2];

// The low three bits select a decimal column after sampling the value.
fn key([field, family]: Source) -> Source {
    [field & !7, family]
}

// The activity counters and goals have separate caches. Progress
// registers for both events, even though it uses its own data key.
const ACTIVITY: [Source; 5] = [
    [0x08, 0x21],
    [0x18, 0x21],
    [0x08, 0x23],
    [0x08, 0x24],
    [0x08, 0x29],
];
const GOALS: [Source; 4] = [[0x20, 0x21], [0x18, 0x23], [0x18, 0x24], [0x18, 0x29]];
const PROGRESS: [Source; 4] = [[0x10, 0x21], [0x10, 0x23], [0x10, 0x24], [0x10, 0x29]];

struct Readers {
    first: usize,
    shared: bool,
    fixed: bool,
}

#[derive(Default)]
pub(super) struct Subscriptions {
    readers: HashMap<Source, Readers>,
    current_weather: bool,
}

fn visit(w: &Widget, f: &mut impl FnMut(&Kind, Source)) {
    w.kind.visit_sources(|code| f(&w.kind, code));
    if let Kind::Group { children, .. } = &w.kind {
        for child in children {
            visit(child, f);
        }
    }
}

impl Subscriptions {
    pub fn for_page(
        widgets: &[Widget],
        selection: Selection,
        editable_primary: bool,
    ) -> Result<Self> {
        if !widgets.iter().any(|w| w.kind.is_switch()) {
            return Ok(Self::default());
        }
        selection.check(Feature::Conditions)?;
        if editable_primary {
            selection.check(Feature::ConditionalEditing)?;
        }
        let page = Self::collect(widgets);
        if page.current_weather {
            selection.check(Feature::ConditionalWeather)?;
        }
        Ok(page)
    }

    fn shared(&self, source: Source) -> bool {
        self.readers.get(&source).is_some_and(|r| r.shared)
    }

    pub fn shares_sample(&self, w: &Widget) -> bool {
        reading(w, &|code| sampled(key(code)) && self.shared(key(code))).is_some()
    }

    pub fn collect(widgets: &[Widget]) -> Self {
        let mut page = Self::default();
        for (index, w) in widgets.iter().enumerate() {
            let slot = matches!(
                w.kind,
                Kind::Group {
                    style: GroupStyle::Choose | GroupStyle::Options { .. },
                    ..
                }
            );
            visit(w, &mut |kind, code| {
                let source = key(code);
                let readers = page.readers.entry(source).or_insert(Readers {
                    first: index,
                    fixed: false,
                    shared: false,
                });
                // A predicate remains subscribed when its panel is replaced.
                readers.fixed |= !slot || kind.branch().is_some();
                readers.shared |= readers.first != index;
                page.current_weather |= matches!(source, [0x08..=0xa8 | 0xd0, 0x31]);
            });
        }
        page
    }

    fn cache_anchors(&self, widgets: &[Widget]) -> Result<Vec<(Location, Source)>> {
        let spare = |keys: &[Source]| keys.iter().copied().find(|k| !self.readers.contains_key(k));
        let needs = |keys: &[Source]| {
            let uses = |source| keys.contains(&source) || PROGRESS.contains(&source);
            if self.readers.iter().any(|(&k, r)| r.fixed && uses(k)) {
                return None;
            }
            widgets
                .iter()
                .filter(|w| w.kind.is_switch())
                .find_map(|slot| reading(slot, &|code| uses(key(code))).map(|(loc, _)| loc))
        };
        let activity = needs(&ACTIVITY);
        let goals = needs(&GOALS);
        let progress = spare(&PROGRESS);
        if let (Some(loc), Some(_), Some(code)) = (activity, goals, progress) {
            return Ok(vec![(loc.clone(), code)]);
        }
        let mut anchors = Vec::new();
        for (needed, keys, label) in [
            (activity, ACTIVITY.as_slice(), "活动数据"),
            (goals, GOALS.as_slice(), "活动目标"),
        ] {
            if let Some(location) = needed {
                let code = spare(keys).or(progress).with_context(|| format!(
                    "{location} {label}切换后无法持续刷新，请将一项{label}或进度读数放在条件组外"
                ))?;
                anchors.push((location.clone(), code));
            }
        }
        Ok(anchors)
    }

    pub fn must_persist(&self, code: Source, triggers: &HashSet<Source>) -> bool {
        let source = key(code);
        // The weather cache forces notification for these fields. Other
        // forecasts may be available only on an incoming weather update.
        if matches!(
            source,
            [
                0x08 | 0x20 | 0x28 | 0x30 | 0x38 | 0x48 | 0x50 | 0x68 | 0x78 | 0xa8..=0xd0,
                0x31
            ] | [0x18 | 0x20 | 0x28 | 0x30 | 0x58 | 0x68 | 0x70 | 0x78, 0x32]
                | [0x10 | 0x20, 0x34]
        ) {
            return false;
        }
        if !sampled(source) {
            return true;
        }
        if triggers.contains(&source) {
            // A sole driver necessarily notifies when its condition changes.
            triggers.len() != 1
        } else {
            // Otherwise all users must disappear together so the new
            // controls get a fresh sample instead of an equality check.
            self.shared(source)
        }
    }
}

impl Page {
    pub(super) fn stabilize_readings(&mut self) -> Result<()> {
        if !self.widgets.iter().any(|w| w.kind.is_switch()) {
            return Ok(());
        }
        let page = Subscriptions::collect(&self.widgets);
        for slot in &self.widgets {
            if let Kind::Group {
                style: GroupStyle::Choose,
                children,
            } = &slot.kind
            {
                let drivers = triggers(children);
                let pin = |code| page.must_persist(code, &drivers);
                if let Some((loc, code)) = reading(slot, &pin) {
                    return Err(unstable_reading(loc, code, &drivers));
                }
            }
        }
        // Pin the cache on the initial page, before the first on-demand
        // reader appears. Reusing a displayed key suppresses its callback.
        for (location, code) in page.cache_anchors(&self.widgets)? {
            let anchor = Widget {
                location,
                name: String::new(),
                x: 0,
                y: 0,
                size: (1, 1),
                kind: Kind::Atlas {
                    files: vec![self.empty_frame((1, 1))?],
                    source: code.into(),
                    mapping: FrameMap::Ordinal,
                    rotation: None,
                },
            };
            self.widgets.push(anchor);
        }
        Ok(())
    }
}

// Inputs refreshed by the health and system cache paths on slot creation.
// Bluetooth and alarm times, for instance, need a separate event even
// when the new subscriber is their only user.
fn sampled(source: Source) -> bool {
    matches!(
        source,
        [0x08 | 0x10 | 0x18 | 0x20, 0x21 | 0x22]
            | [0x08 | 0x10 | 0x18, 0x23 | 0x24 | 0x28 | 0x29 | 0x41]
            | [0x08, 0x25 | 0x26]
    )
}

// Predicate subscriptions cannot be released by replacing a panel.
// Combining slots helps only if both *displays* consume a shared sample.
pub(super) fn shared_displays(left: &[Widget], right: &[Widget]) -> impl Fn(Source) -> bool {
    fn samples(branches: &[Widget]) -> HashSet<Source> {
        let mut keys = HashSet::new();
        for w in branches {
            visit(w, &mut |kind, code| {
                if kind.branch().is_none() && sampled(key(code)) {
                    keys.insert(key(code));
                }
            });
        }
        for trigger in triggers(branches) {
            keys.remove(&trigger);
        }
        keys
    }
    let a = samples(left);
    let b = samples(right);
    move |code| a.contains(&key(code)) && b.contains(&key(code))
}

pub(super) fn triggers(branches: &[Widget]) -> HashSet<Source> {
    let mut sources = HashSet::new();
    for w in branches {
        w.kind.visit_sources(|code| {
            sources.insert(key(code));
        });
    }
    sources
}

pub(super) fn unstable_reading(
    loc: &Location,
    code: Source,
    triggers: &HashSet<Source>,
) -> anyhow::Error {
    let [hi, lo] = code;
    let reason = if !sampled(key(code)) {
        "此数据源切换时没有可靠的初值，请把读数移出条件组"
    } else if triggers.contains(&key(code)) {
        "多个条件源均可触发切换，请仅以该读数为条件或把它移出条件组"
    } else {
        "同页其他控件或条件也在订阅此值，请把同源读数放入同一个条件组"
    };
    anyhow::anyhow!(
        "{loc} 条件分支切换后 {hi:02X}{lo:02X} 可能错误显示为零。{reason}。也可以让各分支的读数顺序、位置和样式一致，自动排版的面板需整体相同"
    )
}

pub(super) fn has_reading(w: &Widget) -> bool {
    reading(w, &|_| true).is_some()
}

// Only data consumed by displays here. Conditions are tracked separately.
pub(super) fn reading<'a>(
    w: &'a Widget,
    pin: &impl Fn(Source) -> bool,
) -> Option<(&'a Location, Source)> {
    if let Kind::Group { children, .. } = &w.kind {
        return children.iter().find_map(|child| reading(child, pin));
    }
    let mut found = None;
    w.kind.visit_sources(|code| {
        if found.is_none() && code != [0; 2] && !crate::sources::clock(code) && pin(code) {
            found = Some((&w.location, code));
        }
    });
    found
}
