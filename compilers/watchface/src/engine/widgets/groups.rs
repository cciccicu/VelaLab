//! Options point to named groups. Group members use local coordinates,
//! whereas elements in section zero live directly on the screen.
use super::{Builder, Kind, Widget, put16, put32};
use crate::engine::{
    layout::{ACTION, CONDITION, OPTIONS, TEXT, name_ref},
    model::{
        Action, Align, Arm, Condition, Direction, Flow, GroupStyle, Operator, Panel, PanelRole,
        SlotMode,
    },
};
use anyhow::{Context, Result, bail, ensure};

// The file stores a byte, but render_widget_create rejects the entire
// group above ten members on both the 8- and 12-byte record paths.
const GROUP_CAPACITY: usize = 10;

pub(super) struct Placement {
    pub id: u32,
    pub x: i16,
    pub y: i16,
}

impl Placement {
    pub fn write(&self, out: &mut [u8]) {
        put32(out, 0, self.id);
        put16(out, 4, self.x as u16);
        put16(out, 6, self.y as u16);
    }
}

impl Builder<'_> {
    pub(super) fn group(
        &mut self,
        w: &Widget,
        top: bool,
        style: &GroupStyle,
        children: &[Widget],
    ) -> Result<u32> {
        ensure!(
            self.format.extended(),
            "可选组件和布局分组需要 auto、i8-rle 或 i8-raw"
        );
        match style {
            GroupStyle::Choose => {
                ensure!(
                    top && self.version.wide_groups(),
                    "实时条件组必须在页面顶层"
                );
                self.switch(children)
            }
            GroupStyle::Options { focus, mode, .. } => {
                ensure!(top, "可选组件只允许放在页面顶层");
                ensure!(
                    !self.aod || matches!(mode, SlotMode::Linked { .. }),
                    "息屏可选组件需要 link 与正常页联动"
                );
                let picker = w.is_time_zone_slot();
                ensure!(
                    picker
                        || children.len() >= 2
                        || (matches!(mode, SlotMode::Positions(_)) && children.len() == 1),
                    "可选组件至少需要两个候选项，提供可选位置时可以只有一个候选项"
                );
                let focus = focus
                    .as_ref()
                    .map(|file| self.fixed_image(file))
                    .transpose()?;
                let mut data = (children.len() as u32).to_le_bytes().to_vec();
                if picker {
                    data[2] = 0x60;
                }
                if let Some(child) = w.slot_panel() {
                    let panel = self
                        .place(child, false)
                        .with_context(|| child.location.clone())?;
                    data.extend_from_slice(&panel.id.to_le_bytes());
                } else {
                    for child in children {
                        let Kind::Group {
                            style: GroupStyle::Panel(panel),
                            children: members,
                        } = &child.kind
                        else {
                            bail!("{} 候选项必须是带缩略图的分组", child.location);
                        };
                        ensure!(
                            matches!(panel.role, PanelRole::Choice(_)),
                            "{} 候选项需要缩略图 thumbnail",
                            child.location
                        );
                        let id = self
                            .panel(child, panel, members, focus)
                            .with_context(|| child.location.clone())?;
                        data.extend_from_slice(&id.to_le_bytes());
                    }
                }
                if let SlotMode::Positions(positions) = mode {
                    data[2] |= 1;
                    data[3] = positions.len().try_into()?;
                    for &(x, y) in positions {
                        let xy = u32::from(x) | u32::from(y) << 10;
                        data.extend_from_slice(&xy.to_le_bytes());
                    }
                }
                if picker && self.fixed_slot_stride && self.version.wide_groups() {
                    // S3 checks for a third word even for a single city panel.
                    data.resize(data.len().max(12), 0);
                }
                if let SlotMode::Linked { key, .. } = mode {
                    // A four-byte, zero-padded ASCII key follows the target IDs.
                    data[2] = 2;
                    data.extend_from_slice(&4u32.to_le_bytes());
                    data.extend_from_slice(&[b'0' + key, 0, 0, 0]);
                }
                self.layout.push(OPTIONS, data)
            }
            GroupStyle::Panel(panel) => {
                ensure!(
                    panel.role == PanelRole::Plain,
                    "候选项和条件分支必须直接放在相应的组件或条件组中"
                );
                self.panel(w, panel, children, None)
            }
        }
    }

    fn switch(&mut self, children: &[Widget]) -> Result<u32> {
        let arms = Arm::collect(children)?;
        let mut data = (0x0070_0000 | arms.len() as u32).to_le_bytes().to_vec();
        for arm in arms {
            let test = match arm.test {
                Some(expression) => self.layout.push(CONDITION, condition(expression))?,
                None => 0,
            };
            data.extend_from_slice(&test.to_le_bytes());
            data.extend_from_slice(&(arm.panels.len() as u16).to_le_bytes());
            data.extend_from_slice(&(arm.order as u16).to_le_bytes());
            for child in arm.panels {
                let Kind::Group {
                    style: GroupStyle::Panel(panel),
                    children: members,
                } = &child.kind
                else {
                    bail!("{} 需要条件分支", child.location);
                };
                let group = self
                    .panel(child, panel, members, None)
                    .with_context(|| child.location.clone())?;
                data.extend_from_slice(&group.to_le_bytes());
            }
        }
        if self.fixed_slot_stride {
            data.resize(crate::runtime::slot_storage_len(&data), 0);
        }
        self.layout.push(OPTIONS, data)
    }

    fn panel(
        &mut self,
        w: &Widget,
        panel: &Panel,
        members: &[Widget],
        focus: Option<u32>,
    ) -> Result<u32> {
        let area = (panel.layout.is_some() || panel.action.is_some() || w.size != (0, 0))
            .then_some(w.size);
        ensure!(!self.aod || panel.action.is_none(), "息屏不支持点击跳转");
        let sprites = if let PanelRole::Choice(choice) = &panel.role {
            let thumb = self.fixed_image(&choice.thumbnail)?;
            let local = choice
                .focus
                .as_ref()
                .map(|file| self.fixed_image(file))
                .transpose()?;
            Some((thumb, local.or(focus).unwrap_or(thumb)))
        } else {
            None
        };
        ensure!(
            panel.layout.is_none() || members.len() <= GROUP_CAPACITY,
            "固件自动排版最多支持 {GROUP_CAPACITY} 个直接成员，当前有 {} 个。请用固定布局或把一起排版的内容放入子面板",
            members.len()
        );
        let mut items = members
            .iter()
            .map(|child| {
                self.place(child, false)
                    .with_context(|| child.location.clone())
            })
            .collect::<Result<Vec<_>>>()?;
        self.pack_members(&mut items)?;
        let mut data = self.encode_group(
            &w.name,
            sprites,
            area,
            panel.action.as_ref(),
            panel.layout,
            &items,
        )?;
        if let PanelRole::Choice(choice) = &panel.role
            && let Some(label) = &choice.localized_name
        {
            let id = self.layout.push(TEXT, label.encode())?;
            name_ref(&mut data[..36], id);
        }
        self.layout.push(ACTION, data)
    }

    // Fixed positions are already local. Nest consecutive runs at (0,0),
    // leaving the name, hit area and editor metadata on the original group.
    // Each full group frees nine positions. Keep the tail at the current
    // level as soon as it fits, avoiding extra nodes for e.g. 11..19 items.
    fn pack_members(&mut self, items: &mut Vec<Placement>) -> Result<()> {
        while items.len() > GROUP_CAPACITY {
            let needed = (items.len() - GROUP_CAPACITY).div_ceil(GROUP_CAPACITY - 1);
            let count = needed.min(items.len() / GROUP_CAPACITY);
            let end = count * GROUP_CAPACITY;
            let mut next = Vec::with_capacity(count + items.len() - end);
            for chunk in items[..end].chunks(GROUP_CAPACITY) {
                let data = self.encode_group("", None, None, None, None, chunk)?;
                let id = self.layout.push(ACTION, data)?;
                next.push(Placement { id, x: 0, y: 0 });
            }
            next.extend(items.drain(end..));
            *items = next;
        }
        Ok(())
    }

    pub(super) fn tap_group(
        &self,
        w: &Widget,
        action: &Action,
        area: Placement,
    ) -> Result<Vec<u8>> {
        ensure!(!self.aod, "息屏不支持点击跳转");
        let label = if w.name.is_empty() { "tap" } else { &w.name };
        self.encode_group(label, None, Some(w.size), Some(action), None, &[area])
    }

    fn fixed_image(&mut self, file: &super::ImageRef) -> Result<u32> {
        Ok(self
            .texture(std::slice::from_ref(file), super::TextureRole::Fixed)?
            .id)
    }
    fn encode_group(
        &self,
        name: &str,
        sprites: Option<(u32, u32)>,
        area: Option<(u16, u16)>,
        action: Option<&Action>,
        layout: Option<Flow>,
        items: &[Placement],
    ) -> Result<Vec<u8>> {
        ensure!(name.len() <= 36, "分组名最多 36 个 UTF-8 字节");
        ensure!(
            items.len() <= GROUP_CAPACITY,
            "分组不能超过 {GROUP_CAPACITY} 个子控件"
        );
        ensure!(!items.is_empty(), "分组需要子控件");
        let stride = if self.version.wide_groups() { 12 } else { 8 };
        let mut b = vec![0; 44 + items.len() * stride];
        b[..name.len()].copy_from_slice(name.as_bytes());
        put32(&mut b, 36, sprites.map_or(0, |(thumb, _)| thumb));
        b[40] = items.len() as u8;
        // Screen elements store their target first, members store local x/y first.
        for (row, child) in b[44..].chunks_exact_mut(stride).zip(items) {
            put16(row, 0, child.x as u16);
            put16(row, 2, child.y as u16);
            put32(row, 4, child.id);
        }
        // Each flag contributes its own word, in order. An editable item
        // may also have a hit area and an automatic layout.
        let mut flags = match action {
            None | Some(Action::TimeZone) => 0,
            Some(Action::Shortcut(code)) => (u16::from(*code) << 4) | 3,
            Some(Action::Workout(_)) => 0x20f3,
            Some(Action::Lua(_)) => 0x2383,
            Some(Action::QuickApp(_)) => 0x0ff3,
        };
        if let Some((_, focus)) = sprites {
            flags |= 4;
            b.extend_from_slice(&focus.to_le_bytes());
        }
        if let Some((width, height)) = area {
            ensure!(
                width > 0 && height > 0,
                "动态排版或点击组需要 Width 和 Height（w 和 h）"
            );
            flags |= 0x1000;
            b.extend_from_slice(&height.to_le_bytes());
            b.extend_from_slice(&width.to_le_bytes());
        }
        let parameter = match action {
            Some(Action::Workout(sport)) => Some(*sport),
            Some(Action::Lua(file)) => Some(self.entry(file)?),
            _ => None,
        };
        if let Some(value) = parameter {
            b.extend_from_slice(&value.to_le_bytes());
        }
        if let Some(flow) = layout {
            flags |= 0x4000;
            b.extend_from_slice(&flow_word(flow).to_le_bytes());
        }
        if let Some(Action::QuickApp(package)) = action {
            // Include a terminator and pad the package field to four bytes.
            let size = (package.len() + 1).next_multiple_of(4);
            b.extend_from_slice(&(size as u32).to_le_bytes());
            b.extend_from_slice(package.as_bytes());
            b.resize(b.len() + size - package.len(), 0);
        }
        put16(&mut b, 42, flags);
        Ok(b)
    }
}

fn flow_word(flow: Flow) -> u32 {
    let align = |v| match v {
        Align::Start => 0u32,
        Align::Center => 1,
        Align::End => 2,
    };
    u32::from(matches!(flow.direction, Direction::Column))
        | (align(flow.main) << 2)
        | (align(flow.cross) << 5)
        | (align(flow.items) << 8)
        | (u32::from(flow.gap.unsigned_abs()) << 11)
        | (u32::from(flow.gap < 0) << 20)
}

fn condition(expr: &Condition) -> Vec<u8> {
    let mut sources = Vec::new();
    for cmp in expr.comparisons() {
        if !sources.contains(&cmp.source) {
            sources.push(cmp.source);
        }
    }
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&u16::from(expr.all).to_le_bytes());
    bytes.extend_from_slice(&(sources.len() as u16).to_le_bytes());
    bytes.extend_from_slice(&(expr.terms.len() as u32).to_le_bytes());
    bytes.extend_from_slice(sources.as_flattened());
    for term in &expr.terms {
        bytes.extend_from_slice(&u16::from(term.all).to_le_bytes());
        bytes.extend_from_slice(&(term.comparisons.len() as u16).to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        for cmp in &term.comparisons {
            let code: u16 = match cmp.op {
                Operator::Equal => 0,
                Operator::Greater => 1,
                Operator::AtLeast => 2,
                Operator::Less => 3,
                Operator::AtMost => 4,
            };
            bytes.extend_from_slice(&code.to_le_bytes());
            bytes.extend_from_slice(&cmp.source);
            bytes.extend_from_slice(&cmp.value.to_le_bytes());
        }
    }
    bytes
}
