//! Walk the currently attached LVGL children in drawing order. No string
//! search, cached DOM, OCR, or guest code. A bad edge invalidates the sample.
use super::{
    display::{Layers, Layout, Locator, Rect},
    memory::{MissingPages, Snapshot, Span},
};
use crate::{WidgetLayer, WidgetNode, WidgetProperty};
use anyhow::{Context, Result, ensure};
use std::collections::{HashMap, HashSet};

const MAX_NODES: usize = 16_384;
const MAX_TEXT: usize = 4096;
const HIDDEN: u32 = 1;

// See LVGL src/core/lv_obj.h (8.3.11 and 9.2.2). Ignore the firmware's
// private bits and the layout bookkeeping immediately after lv_state_t.
fn properties(flags: u32, state: u16, overflow: bool) -> Vec<WidgetProperty> {
    use WidgetProperty::*;
    [
        (flags & (1 << 1), Clickable),
        (flags & (1 << 2), ClickFocusable),
        (flags & (1 << 3), Checkable),
        (flags & (1 << 4), Scrollable),
        (flags & (1 << 13), PressLock),
        (flags & (1 << 14), EventBubble),
        (flags & (1 << 15), GestureBubble),
        (flags & (1 << 16), AdvancedHitTest),
        (flags & (1 << 18), Floating),
        (u32::from(overflow), OverflowVisible),
    ]
    .into_iter()
    .filter_map(|(bit, prop)| (bit != 0).then_some(prop))
    .chain(
        [
            Checked, Focused, FocusKey, Edited, Hovered, Pressed, Scrolled, Disabled,
        ]
        .into_iter()
        .enumerate()
        .filter_map(|(i, prop)| (state & (1 << i) != 0).then_some(prop)),
    )
    .collect()
}

fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let r = [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ];
    (r[0] <= r[2] && r[1] <= r[3]).then_some(r)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Text {
    None,
    Label,
    Spans,
}

#[derive(Clone)]
struct Class {
    kind: String,
    text: Text,
}

struct Walk<'a> {
    mem: &'a Snapshot,
    layout: Layout,
    base: u32,
    classes: HashMap<u32, Class>,
    seen: HashSet<u32>,
    text_bytes: usize,
}

/// A clipped overflow ancestor only belongs to the output when at least
/// one descendant intersects the viewport. In preorder the unused ones
/// are still a suffix as we ascend to the next sibling's parent.
fn trim_overflow(nodes: &mut Vec<WidgetNode>, addresses: &mut Vec<u32>, parent: Option<u32>) {
    while nodes
        .last()
        .is_some_and(|n| n.visible == Some(false) && n.id > parent.unwrap_or(0))
    {
        nodes.pop();
        addresses.pop();
    }
}

struct Visit {
    addr: u32,
    up: u32,
    parent: Option<u32>,
    clip: Rect,
    depth: u32,
}

#[derive(Default)]
struct Layer {
    pending: Vec<Visit>,
    nodes: Vec<WidgetNode>,
    addresses: Vec<u32>,
}

impl Walk<'_> {
    fn class(&mut self, start: u32) -> Result<Class> {
        if let Some(c) = self.classes.get(&start) {
            return Ok(c.clone());
        }
        let m = self.mem;
        let l = self.layout;
        let mut kind = None;
        let mut text = Text::None;
        let mut c = start;
        for depth in 0..16 {
            let size = l.class_size(m, c)?;
            ensure!(
                size == 0 || (l.object_size..=65535).contains(&size),
                "控件类大小无效"
            );
            if c == self.base {
                let info = Class {
                    kind: kind.unwrap_or_else(|| {
                        if start == self.base {
                            "object"
                        } else {
                            "other"
                        }
                        .into()
                    }),
                    text,
                };
                self.classes.insert(start, info.clone());
                return Ok(info);
            }
            let parent = m.word(c)?;
            if l.names {
                if let Some(name) = m.string(m.word(c + 20)?, 64)?
                    && !name.is_empty()
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
                {
                    match name.as_str() {
                        "span" if size == l.span_size => text = Text::Spans,
                        "label" if size >= l.object_size + 4 => text = Text::Label,
                        _ => {}
                    }
                    if depth == 0 {
                        kind = Some(name);
                    }
                }
            } else if parent == self.base && m.word(c + 20)? == 0x27d1_27d1 {
                // Some v8 builds omit class names. The two LV_SIZE_CONTENT defaults,
                // base type, instance size and extension structure distinguish
                // the text classes. Don't guess anonymous widget names.
                match size {
                    64 => {
                        kind = Some("span".into());
                        text = Text::Spans;
                    }
                    80 => {
                        kind = Some("label".into());
                        text = Text::Label;
                    }
                    _ => {}
                }
            }
            c = parent;
        }
        anyhow::bail!("控件类链未指向屏幕基类")
    }

    fn spans(&self, addr: u32) -> Result<Option<String>> {
        // lv_spangroup_t::child_ll. Link pointers follow the aligned node
        // payload. Validate both ends and the owning spangroup.
        let m = self.mem;
        let list = addr + if self.layout.old { 48 } else { 68 };
        let stride = m.word(list)?;
        if stride != self.layout.span_entry {
            return Ok(None);
        }
        let mut p = m.word(list + 4)?;
        let tail = m.word(list + 8)?;
        let mut prev = 0;
        let mut text = Some(String::new());
        for _ in 0..=512 {
            if p == 0 {
                ensure!(prev == tail, "文本链尾不一致");
                return Ok(text);
            }
            ensure!(
                m.ram(p, stride + 8) && m.word(p + 4)? == addr && m.word(p + stride)? == prev,
                "文本链暂不一致"
            );
            // An unknown string must not hide a torn or cyclic list.
            if let Some(out) = &mut text {
                if let Some(value) = m.string(m.word(p)?, MAX_TEXT - out.len())? {
                    out.push_str(&value);
                } else {
                    text = None;
                }
            }
            prev = p;
            p = m.word(p + stride + 4)?;
        }
        anyhow::bail!("文本链过长或有环")
    }

    fn layer(&mut self, root: u32) -> Result<(Vec<WidgetNode>, Vec<u32>)> {
        let mut layer = Layer::default();
        layer.pending.push(Visit {
            addr: root,
            up: 0,
            parent: None,
            clip: self.layout.panel,
            depth: 0,
        });
        let mut missing: Option<MissingPages> = None;
        while let Some(visit) = layer.pending.pop() {
            if let Err(error) = self.visit(visit, &mut layer) {
                // Walk independent branches to discover other allocations
                // in the same read. Never use this partial walk as output.
                let pages = error.downcast::<MissingPages>()?;
                match &mut missing {
                    Some(all) => all.extend(pages),
                    None => missing = Some(pages),
                }
            }
        }
        if let Some(pages) = missing {
            return Err(pages.into());
        }
        trim_overflow(&mut layer.nodes, &mut layer.addresses, None);
        Ok((layer.nodes, layer.addresses))
    }

    fn visit(&mut self, v: Visit, layer: &mut Layer) -> Result<()> {
        let Visit {
            addr,
            up,
            parent,
            clip,
            depth,
        } = v;
        let Layer {
            pending,
            nodes: out,
            addresses,
        } = layer;
        let m = self.mem;
        let l = self.layout;
        trim_overflow(out, addresses, parent);
        ensure!(
            depth <= 128 && self.seen.len() < MAX_NODES,
            "控件树超出深度或节点限制"
        );
        ensure!(
            m.ram(addr, l.object_size) && self.seen.insert(addr),
            "控件地址无效或重复"
        );
        let parent_addr = m.word(addr + 4)?;
        ensure!(
            parent_addr == 0 || m.ram(parent_addr, l.object_size),
            "控件父地址无效"
        );
        ensure!(parent_addr == up, super::pending("控件父子关系已变化"));
        let flags = m.word(addr + l.object_size - 8)?;
        if flags & HIDDEN != 0 {
            return Ok(());
        }
        let bounds = l.bounds(m, addr)?;
        let clipped = intersect(bounds, clip);
        let overflow = flags & (1 << if l.old { 19 } else { 20 }) != 0;
        if clipped.is_none() && !overflow {
            return Ok(());
        }
        let class = self.class(m.word(addr)?)?;
        let text = match class.text {
            _ if clipped.is_none() => None,
            Text::None => None,
            Text::Label => m.string(m.word(addr + l.object_size)?, MAX_TEXT)?,
            Text::Spans => self.spans(addr)?,
        };
        self.text_bytes += text.as_ref().map_or(0, String::len);
        ensure!(self.text_bytes <= 1 << 20, "控件文本超出读取上限");
        let id = out.len() as u32 + 1;
        out.push(WidgetNode {
            id,
            parent,
            kind: class.kind,
            text,
            bounds: clipped.unwrap_or(bounds),
            unclipped_bounds: (clipped != Some(bounds)).then_some(bounds),
            properties: properties(flags, m.word(addr + l.object_size - 4)? as u16, overflow),
            // Screen/parent clipping proves exclusion, never opacity,
            // lack of occlusion, clickability or a round-panel mask.
            visible: clipped.is_none().then_some(false),
        });
        addresses.push(addr);
        let attr = m.word(addr + 8)?;
        if attr == 0 {
            return Ok(());
        }
        ensure!(m.ram(attr, l.attr_count + 4), "控件属性不在 RAM");
        let count = m.word(attr + l.attr_count)?;
        let count = if l.old { count } else { count & 0xffff };
        if count == 0 {
            return Ok(());
        }
        let array = m.word(attr)?;
        ensure!(
            count <= 4096
                && self.seen.len() + pending.len() + count as usize <= MAX_NODES
                && m.ram(array, count * 4),
            "子控件列表越界"
        );
        let next_clip = if overflow {
            clip
        } else {
            clipped.context("控件裁剪失败")?
        };
        for i in (0..count).rev() {
            pending.push(Visit {
                addr: m.word(array + i * 4)?,
                up: addr,
                parent: Some(id),
                clip: next_clip,
                depth: depth + 1,
            });
        }
        Ok(())
    }
}

pub(super) struct Sample {
    pub locator: Locator,
    pub layer: WidgetLayer,
    layers: Layers,
    addresses: Vec<u32>,
    pub ranges: Vec<Span>,
    pub nodes: Vec<WidgetNode>,
}

pub(super) enum Observation {
    NoDisplay,
    // An actual layout pass or an empty container hierarchy. These are
    // transitions, never successful readings or malformed pointers.
    Building(Locator, Vec<Span>),
    Complete(Sample),
}

impl Observation {
    pub fn read(mem: Snapshot, layout: Layout, hint: Option<Locator>) -> Result<Self> {
        let locator = match hint {
            Some(loc) => loc,
            None => match Locator::find(&mem, layout)? {
                Some(loc) => loc,
                None => return Ok(Self::NoDisplay),
            },
        };
        mem.reset_tracking();
        let layers = locator.check(&mem, layout)?;
        if locator.laying_out(&mem, layout, &layers)? {
            return Ok(Self::Building(locator, mem.plan()));
        }
        let mut walk = Walk {
            mem: &mem,
            layout,
            base: layers.base_class,
            classes: HashMap::new(),
            seen: HashSet::new(),
            text_bytes: 0,
        };
        // A pairing request, tutorial, or other foreground window can live
        // on the system layer. Empty overlay containers and gesture handlers
        // must not mask the page. Avoid reporting a covered page's controls.
        for (layer, root) in [
            (WidgetLayer::System, layers.system),
            (WidgetLayer::Top, layers.top),
            (WidgetLayer::Active, layers.active),
        ] {
            let (nodes, addresses) = walk.layer(root)?;
            // A full-panel image can be the entire foreground, even without
            // labels. Small permanent icons are not evidence of a page.
            if root != layers.active
                && !nodes.iter().any(|n| {
                    n.visible != Some(false)
                        && (n.text.as_ref().is_some_and(|s| !s.is_empty())
                            || (n.bounds == layout.panel
                                && matches!(
                                    n.kind.as_str(),
                                    "pageview" | "image" | "img" | "vg_anim_player"
                                )))
                })
            {
                continue;
            }
            // A running app can consist solely of full-screen, textless
            // containers. Only boot detection needs evidence of a drawn dial.
            if !nodes.iter().skip(1).any(|node| node.visible != Some(false)) {
                return Ok(Self::Building(locator, mem.plan()));
            }
            return Ok(Self::Complete(Sample {
                locator,
                layer,
                layers,
                addresses,
                ranges: mem.plan(),
                nodes,
            }));
        }
        anyhow::bail!("未能定位前台页面")
    }
}

impl Sample {
    pub fn agrees(&self, b: &Self) -> bool {
        self.locator == b.locator
            && self.layers == b.layers
            && self.addresses == b.addresses
            && self.layer == b.layer
            && self.nodes == b.nodes
    }
}
