//! The renderer matches slots by key but shares the selected **index**.
//! Build a canonical order once, before assigning any binary IDs.
use super::{ChoiceOrder, GroupStyle, Kind, Project, SlotMode, Widget};
use anyhow::{Context, Result, ensure};
use std::collections::{HashMap, HashSet};

struct Menu {
    names: Vec<String>,
    default: Option<String>,
}

impl Project {
    pub(super) fn link_choices(&mut self) -> Result<()> {
        let mut menus = HashMap::new();
        let mut normal = HashSet::new();
        for page in &mut self.pages {
            let mut seen = HashSet::new();
            for widget in &mut page.widgets {
                let Kind::Group {
                    style:
                        GroupStyle::Options {
                            mode: SlotMode::Linked { key, order },
                            default,
                            ..
                        },
                    children,
                } = &mut widget.kind
                else {
                    continue;
                };
                ensure!(
                    seen.insert(*key),
                    "{} 此页重复使用 link={key}",
                    widget.location
                );
                ensure!(
                    !page.theme.aod || normal.contains(key),
                    "{} 息屏组件 link={key} 在对应主屏没有联动项",
                    widget.location
                );
                let menu = menus.entry(*key).or_insert_with(|| Menu {
                    names: children.iter().map(|c| c.name.clone()).collect(),
                    default: default.clone(),
                });
                menu.align(children, default, order)
                    .with_context(|| format!("{} 联动组件 link={key}", widget.location))?;
            }
            if !page.theme.aod {
                normal = seen;
            }
        }
        Ok(())
    }
}

impl Menu {
    fn align(
        &self,
        children: &mut [Widget],
        default: &mut Option<String>,
        order: &ChoiceOrder,
    ) -> Result<()> {
        ensure!(
            children.len() == self.names.len(),
            "需要 {} 个候选项，当前有 {} 个",
            self.names.len(),
            children.len()
        );
        if *order == ChoiceOrder::AsListed {
            return Ok(());
        }
        let by_name: HashMap<_, _> = self
            .names
            .iter()
            .enumerate()
            .map(|(i, name)| (name, i))
            .collect();
        ensure!(by_name.len() == self.names.len(), "联动候选项名称需要唯一");
        // Choice IDs are local to the page, so reordering whole widgets
        // keeps each name, thumbnail, action and all its content together.
        children.sort_by_key(|w| by_name.get(&w.name).copied());
        for (expected, child) in self.names.iter().zip(children) {
            ensure!(
                *expected == child.name,
                "{} 各页候选项名称应一致，需要 {expected:?}，收到 {:?}",
                child.location,
                child.name
            );
        }
        if let Some(name) = default {
            ensure!(
                Some(&*name) == self.default.as_ref().or_else(|| self.names.first()),
                "各页初始选项应一致，请在第一套样式设置 default"
            );
        } else {
            default.clone_from(&self.default);
        }
        Ok(())
    }
}
