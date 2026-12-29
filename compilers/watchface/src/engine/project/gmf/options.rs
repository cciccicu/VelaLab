//! Editable element order follows prop8Refs. Mi8WfBinTool may provide
//! the referenced groups inline, in extraProp9, or in both places.
use super::{
    tables::{Reader, bytes, index_of},
    *,
};
use crate::{
    engine::model::{ChoiceOrder, SlotMode, positions},
    runtime::groups::Options,
};

impl Reader<'_, '_> {
    pub fn options(&mut self, el: &Element, location: Location) -> Result<Widget> {
        let Control::Editable {
            prop8_index,
            prop8_length,
            prop8_raw,
            prop8_refs,
            editable_configs,
        } = &el.control
        else {
            unreachable!()
        };
        ensure!(
            el.jump_raw.is_none()
                && el.jump_code.is_none()
                && el.prop9_raw.is_none()
                && el.jump_name.is_none(),
            "可编辑组件的动作应设在候选项上"
        );
        let raw = prop8_raw
            .as_deref()
            .or_else(|| prop8_index.and_then(|i| self.tables.slots.get(&i).copied()));
        let mut indices = Vec::new();
        let mut points = vec![];
        let mut link = None;
        let mut timezone = false;
        if let Some(raw) = raw {
            let data = bytes(raw, *prop8_length, 4 + 4 * (256 + 255)).context("prop8Raw")?;
            let slot = Options::read(&data, true)?;
            link = slot.link;
            timezone = matches!(slot.mode as u8, 0x60 | 0x61);
            ensure!(
                slot.mode == 0 || timezone || link.is_some() || !slot.positions.is_empty(),
                "不支持的 prop8 模式"
            );
            for target in slot.targets {
                indices.push(index_of(target, 9)?);
            }
            if !slot.positions.is_empty() {
                points = positions(slot.positions.into_iter().map(Ok))?;
            }
        }
        if let Some(ids) = prop8_refs {
            indices.clone_from(ids);
        } else if indices.is_empty() {
            indices.extend(editable_configs.iter().map(|c| c.idx));
        }
        ensure!(
            (1..=255).contains(&indices.len()),
            "prop8Refs 需要 1..255 个候选项"
        );
        ensure!(
            !timezone || indices.len() == 1,
            "时区选择器只能引用一个分组"
        );
        let mut children = Vec::with_capacity(indices.len());
        for i in indices {
            let loc = Location::item(format!("{location} 候选项 prop9[{i}]"));
            let mut w = self
                .referenced_group(i, loc.clone(), (0, 0), !timezone)
                .context(loc)?;
            if timezone {
                let Kind::Group {
                    style: GroupStyle::Panel(panel),
                    ..
                } = &mut w.kind
                else {
                    bail!("时区选择器需要普通分组");
                };
                ensure!(panel.action.is_none(), "时区选择器不能同时跳转到其他应用");
                panel.action = Some(Action::TimeZone);
            }
            children.push(w);
        }
        let (x, y) = points
            .first()
            .map(|&(x, y)| (x as i16, y as i16))
            .unwrap_or((el.x, el.y));
        Ok(Widget {
            location,
            name: String::new(),
            x,
            y,
            size: (0, 0),
            kind: Kind::Group {
                style: GroupStyle::Options {
                    focus: None,
                    default: None,
                    mode: match link {
                        Some(key) => SlotMode::Linked {
                            key,
                            order: ChoiceOrder::AsListed,
                        },
                        None => SlotMode::new(points, None)?,
                    },
                },
                children,
            },
        })
    }
}
