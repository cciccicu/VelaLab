//! GMF exposes the same group as a raw record and (sometimes) editable
//! member positions. IDs are local to the source, never output IDs.
use super::{
    tables::{Reader, bytes, index_of},
    *,
};
use crate::{
    engine::model::{Choice, PanelRole},
    runtime::groups::{Child, Group},
};

const GROUP_LIMIT: usize = 44 + 255 * 12 + 5 * 4 + 4 + 256;

fn word(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

fn layout(word: u32) -> Result<crate::engine::model::Flow> {
    use crate::engine::model::{Align, Direction, Flow};
    let align = |bits: u32| match bits & 7 {
        0 => Ok(Align::Start),
        1 => Ok(Align::Center),
        2 => Ok(Align::End),
        _ => bail!("分组布局对齐无效"),
    };
    let gap = ((word >> 11) & 511) as i16;
    ensure!(
        word & !0x1ffffd == 0 && (gap != 0 || word & (1 << 20) == 0),
        "分组布局无效"
    );
    Ok(Flow {
        direction: if word & 1 != 0 {
            Direction::Column
        } else {
            Direction::Row
        },
        main: align(word >> 2)?,
        cross: align(word >> 5)?,
        items: align(word >> 8)?,
        gap: if word & (1 << 20) != 0 { -gap } else { gap },
    })
}

// Bits 4..11 select a system destination. Route 255 needs a separate
// application-name record, which is not present in a plain shortcut.
pub(super) fn shortcut(route: u16) -> Result<Action> {
    ensure!(
        route & 15 == 3 && (0x13..0xff3).contains(&route),
        "不支持的系统跳转 {route:04X}"
    );
    Ok(Action::Shortcut((route >> 4) as u8))
}

fn action(g: &Group) -> Result<Option<Action>> {
    let route = g.flags & 0xff3;
    Ok(match (route, g.parameter, &g.app_name) {
        (0, None, None) => None,
        (0xff3, None, Some(pkg)) => Some(Action::app(pkg)?),
        (0xf3, Some(n), None) if n > 0 => Some(Action::Workout(n)),
        (code, None, None) => Some(shortcut(code)?),
        _ => bail!("分组跳转 {route:04X} 的参数尚不支持"),
    })
}

fn read_group(data: &[u8]) -> Result<Group> {
    // A GMF record does not carry its source format version. The stride
    // is determined by the member count and the exact length of the tail.
    let g = Group::read(data, false).or_else(|err| Group::read(data, true).map_err(|_| err))?;
    ensure!(
        g.name_ref.is_none() && g.extra.is_none() && g.category == 0 && g.flags & 8 == 0,
        "分组含未支持的多语言引用、类别或标志"
    );
    Ok(g)
}

fn member(pair: &ChildRef) -> Result<Child> {
    ensure!(
        pair.group_index <= 0xffffff && matches!(pair.group_id, 2 | 4 | 7 | 9),
        "targetPairs 引用无效"
    );
    Ok(Child {
        x: pair.x,
        y: pair.y,
        target: (u32::from(pair.group_id) << 24) | pair.group_index,
    })
}

// A displayed group can also be referenced as a child elsewhere.
// Apply the same edits in both places without changing the child's origin.
#[derive(Default, Clone, Copy)]
pub(super) struct Changes<'a> {
    pub members: Option<&'a [ChildRef]>,
    pub name: Option<&'a str>,
    pub first: Option<&'a str>,
}
impl<'a> Changes<'a> {
    pub fn from_element(el: &'a Element) -> Result<Self> {
        let Control::Image { image } = &el.control else {
            bail!("jumpRaw 需要独立的 element 分组")
        };
        Ok(Self {
            name: el.jump_name.as_deref().filter(|s| !s.is_empty()),
            first: image.as_deref().filter(|s| !s.is_empty()),
            members: el.target_pairs.as_deref(),
        })
    }
    pub fn merge(&mut self, other: Self, index: u32) -> Result<()> {
        fn combine<T: PartialEq>(slot: &mut Option<T>, value: Option<T>, index: u32) -> Result<()> {
            if let Some(value) = value {
                ensure!(
                    slot.as_ref().is_none_or(|v| *v == value),
                    "prop9Index={index} 的分组修改冲突"
                );
                *slot = Some(value);
            }
            Ok(())
        }
        combine(&mut self.name, other.name, index)?;
        combine(&mut self.first, other.first, index)?;
        combine(&mut self.members, other.members, index)
    }
    fn apply(self, g: &mut Group) -> Result<()> {
        if let Some(name) = self.name {
            g.name = name.to_owned();
        }
        if let Some(pairs) = self.members {
            // targetPairs replaces the list in the raw record. Unlike
            // the record's count byte it may describe several groups.
            ensure!(
                pairs.len() <= u16::MAX as usize,
                "targetPairs 最多 65535 个成员"
            );
            g.children = pairs.iter().map(member).collect::<Result<_>>()?;
        }
        ensure!(
            self.first.is_none() || g.children.first().is_some_and(|v| v.target >> 24 == 2),
            "分组的 image 需要对应首个静态成员"
        );
        Ok(())
    }
}

impl Reader<'_, '_> {
    pub fn element(&mut self, el: &Element, loc: Location) -> Result<Widget> {
        if matches!(&el.control, Control::Editable { .. }) {
            return self.options(el, loc);
        }
        let declared = el
            .prop9_index
            .and_then(|i| self.tables.groups.get(&i).copied());
        let Some(raw) = el
            .jump_raw
            .as_deref()
            .or(el.prop9_raw.as_deref())
            .or(declared)
        else {
            return el.lower(self, loc);
        };
        ensure!(
            el.jump_raw.is_none() || el.prop9_raw.is_none(),
            "jumpRaw 与 prop9Raw 只能选一项"
        );
        let changes = match el.prop9_index.and_then(|i| self.tables.changes.get(&i)) {
            Some(changes) => *changes,
            None => Changes::from_element(el)?,
        };
        let data = bytes(raw, el.prop9_length, GROUP_LIMIT).context("jumpRaw/prop9Length")?;
        let code = el
            .jump_code
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|v| bytes(v, Some(4), 4))
            .transpose()
            .context("jumpCode")?;
        // Older S3 exporters put the route at 34, the bounds width first,
        // and a non-asset placeholder in the image field.
        if data.len() == 56 && el.prop9_index.is_none() && code.as_deref() == Some(&data[34..38]) {
            let flags = word(&data, 36);
            ensure!(
                data[34] == 1
                    && matches!(data[35], 0 | 12)
                    && flags & 0xe000 == 0
                    && data[40] == 1
                    && data[44..48] == [0; 4]
                    && data[51] == 2,
                "不支持的 jumpRaw 触摸区域"
            );
            let size = (word(&data, 52), word(&data, 54));
            ensure!(size.0 > 0 && size.1 > 0, "点击区域尺寸无效");
            return Ok(Widget {
                location: loc,
                x: el.x,
                y: el.y,
                name: String::new(),
                size,
                kind: self.page.hit_area(shortcut(flags & 0xff3)?)?,
            });
        }
        ensure!(
            code.as_deref().is_none_or(|c| data.get(40..44) == Some(c)),
            "jumpRaw 分组头与 jumpCode 不符"
        );
        let mut g = read_group(&data).context("jumpRaw 结构无效")?;
        changes.apply(&mut g)?;
        self.panel(g, loc, (el.x, el.y), changes.first, false)
    }

    pub fn referenced_group(
        &mut self,
        index: u32,
        loc: Location,
        at: (i16, i16),
        choice: bool,
    ) -> Result<Widget> {
        ensure!(self.stack.len() < 32, "GMF 分组嵌套超过 32 层");
        ensure!(
            !self.stack.contains(&index),
            "extraProp9[{index}] 形成循环引用"
        );
        let raw = self
            .tables
            .groups
            .get(&index)
            .with_context(|| format!("缺少 extraProp9[{index}]"))?;
        let data = bytes(raw, None, GROUP_LIMIT)?;
        let mut g = read_group(&data)?;
        let changes = self.tables.changes.get(&index).copied().unwrap_or_default();
        changes.apply(&mut g)?;
        self.stack.push(index);
        // A single movable panel can omit the editor sprites. The shared
        // slot encoder still requires them for any menu with choices.
        let choice = choice && g.image.is_some();
        let widget = self.panel(g, loc, at, changes.first, choice);
        self.stack.pop();
        widget
    }

    fn panel(
        &mut self,
        g: Group,
        loc: Location,
        at: (i16, i16),
        first: Option<&str>,
        choice: bool,
    ) -> Result<Widget> {
        // Each expanded panel consumes a distinct table-9 record.
        self.groups += 1;
        ensure!(self.groups <= u16::MAX as usize, "展开的分组超过 65535 个");
        let role = if choice {
            ensure!(!g.name.is_empty(), "候选项缺少名称");
            PanelRole::Choice(Choice {
                thumbnail: self.image(g.image.context("候选项缺少缩略图")?)?,
                focus: g.focus.map(|id| self.image(id)).transpose()?,
                localized_name: None,
            })
        } else {
            ensure!(g.image.is_none(), "带缩略图的候选项需要可编辑组件引用");
            PanelRole::Plain
        };
        let action = action(&g)?;
        let layout = g.layout.map(layout).transpose()?;
        let size = match (g.width, g.height) {
            (Some(w), Some(h)) if w > 0 && h > 0 => (w, h),
            (None, None) if action.is_none() && layout.is_none() => (0, 0),
            _ => bail!("点击或自动排版的分组需要有效尺寸"),
        };
        let kind = if g.children.is_empty() {
            ensure!(!choice && layout.is_none(), "分组缺少成员");
            self.page.hit_area(action.context("空分组没有跳转动作")?)?
        } else {
            let mut children = Vec::with_capacity(g.children.len());
            for (i, item) in g.children.into_iter().enumerate() {
                let loc =
                    Location::item(format!("{} / 成员 {} [0x{:08x}]", loc, i + 1, item.target));
                let image = if i == 0 { first } else { None };
                children.push(self.child(item, loc.clone(), image).context(loc)?);
            }
            Kind::Group {
                style: GroupStyle::Panel(Panel {
                    role,
                    action,
                    layout,
                }),
                children,
            }
        };
        Ok(Widget {
            location: loc,
            name: g.name,
            x: at.0,
            y: at.1,
            size,
            kind,
        })
    }

    fn child(&mut self, item: Child, location: Location, image: Option<&str>) -> Result<Widget> {
        let Child { target, x, y } = item;
        let i = target & 0xffffff;
        let kind = match target >> 24 {
            2 => Kind::Static {
                file: match image {
                    Some(name) => self.res.image(self.dir, name)?,
                    None => self.image(target)?,
                },
                button: None,
            },
            4 => {
                let ctrl = self
                    .tables
                    .animations
                    .get(i as usize)
                    .context("找不到同页 element_anim")?;
                self.control(ctrl)?
            }
            7 => self.property(i).with_context(|| format!("prop7[{i}]"))?,
            9 => return self.referenced_group(index_of(target, 9)?, location, (x, y), false),
            _ => bail!("不支持的分组成员 0x{target:08x}"),
        };
        Ok(Widget {
            location,
            name: String::new(),
            x,
            y,
            size: (0, 0),
            kind,
        })
    }
}
