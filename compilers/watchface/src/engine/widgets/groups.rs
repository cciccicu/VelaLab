//! Options point to named groups. Group members use local coordinates,
//! whereas elements in section zero live directly on the screen.
use super::{Builder, Kind, Widget, put16, put32};
use crate::engine::{
    layout::{ACTION, CONDITION, OPTIONS, TEXT, name_ref},
    project::{Action, Branch, GroupStyle, Panel},
};
use anyhow::{Context, Result, bail, ensure};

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
                ensure!(top && self.wide_groups, "v:choose 必须在页面顶层");
                self.switch(children)
            }
            GroupStyle::Options {
                focus, positions, ..
            } => {
                ensure!(top && !self.aod, "可选组件只允许放在正常页顶层");
                ensure!(
                    (2..=256).contains(&children.len())
                        || (!positions.is_empty() && children.len() == 1),
                    "可选组件需要 2..256 个候选项，提供可选位置时可以只有一个候选项"
                );
                let focus = focus
                    .as_ref()
                    .map(|file| self.fixed_image(file))
                    .transpose()?;
                let mut data = (children.len() as u32).to_le_bytes().to_vec();
                for child in children {
                    let Kind::Group {
                        style: GroupStyle::Panel(panel),
                        children: members,
                    } = &child.kind
                    else {
                        bail!("v:options 的每个子项都需要 Shape=34 和 v:thumbnail");
                    };
                    ensure!(
                        panel.choice.is_some(),
                        "{} 需要 v:thumbnail",
                        child.location
                    );
                    let id = self
                        .panel(child, panel, members, focus)
                        .with_context(|| child.location.clone())?;
                    data.extend_from_slice(&id.to_le_bytes());
                }
                if !positions.is_empty() {
                    data[2] = 1;
                    data[3] = positions.len().try_into()?;
                    for &(x, y) in positions {
                        let xy = u32::from(x) | u32::from(y) << 10;
                        data.extend_from_slice(&xy.to_le_bytes());
                    }
                }
                self.layout.push(OPTIONS, data)
            }
            GroupStyle::Panel(panel) => {
                ensure!(
                    panel.choice.is_none() && panel.branch.is_none(),
                    "v:thumbnail 应直接属于 v:options，v:when 应直接属于 v:choose"
                );
                self.panel(w, panel, children, None)
            }
        }
    }

    fn switch(&mut self, children: &[Widget]) -> Result<u32> {
        ensure!(
            (2..=255).contains(&children.len()),
            "v:choose 需要 2..255 个分支，末项为 else"
        );
        let mut data = (0x0070_0000 | children.len() as u32).to_le_bytes().to_vec();
        for (index, child) in children.iter().enumerate() {
            let Kind::Group {
                style: GroupStyle::Panel(panel),
                children: members,
            } = &child.kind
            else {
                bail!("{} 条件分支需要 Shape=34 和 v:when", child.location);
            };
            let branch = panel
                .branch
                .as_ref()
                .with_context(|| format!("{} 缺少 v:when", child.location))?;
            ensure!(
                matches!(branch, Branch::Otherwise) == (index + 1 == children.len()),
                "{} 只有最后一项应为 v:when=\"else\"",
                child.location
            );
            let condition = match branch {
                Branch::When(bytes) => self.layout.push(CONDITION, bytes.clone())?,
                Branch::Otherwise => 0,
            };
            let group = self
                .panel(child, panel, members, None)
                .with_context(|| child.location.clone())?;
            data.extend_from_slice(&condition.to_le_bytes());
            data.extend_from_slice(&1u32.to_le_bytes());
            data.extend_from_slice(&group.to_le_bytes());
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
        let area = if panel.layout.is_some() || panel.action.is_some() || w.size != (0, 0) {
            ensure!(
                w.size.0 > 0 && w.size.1 > 0,
                "动态排版或点击组需要 Width 和 Height"
            );
            Some(w.size)
        } else {
            None
        };
        ensure!(!self.aod || panel.action.is_none(), "息屏不支持点击跳转");
        let sprites = if let Some(choice) = &panel.choice {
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
        let items = members
            .iter()
            .map(|child| {
                self.place(child, false)
                    .with_context(|| child.location.clone())
            })
            .collect::<Result<Vec<_>>>()?;
        let mut data = self.encode_group(
            &w.name,
            sprites,
            area,
            panel.action.as_ref(),
            panel.layout,
            &items,
        )?;
        if let Some(label) = panel
            .choice
            .as_ref()
            .and_then(|c| c.localized_name.as_ref())
        {
            let id = self.layout.push(TEXT, label.clone())?;
            name_ref(&mut data[..36], id);
        }
        self.layout.push(ACTION, data)
    }

    pub(super) fn tap_group(&self, w: &Widget, action: &Action, image: u32) -> Result<Vec<u8>> {
        ensure!(!self.aod, "息屏不支持点击跳转");
        let label = w
            .name
            .strip_prefix("btn_")
            .unwrap_or(&w.name)
            .split('[')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("tap");
        let area = Placement {
            id: image,
            x: 0,
            y: 0,
        };
        self.encode_group(label, None, Some(w.size), Some(action), None, &[area])
    }

    fn fixed_image(&mut self, file: &String) -> Result<u32> {
        Ok(self.texture(std::slice::from_ref(file), false, true)?.id)
    }
    fn encode_group(
        &self,
        name: &str,
        sprites: Option<(u32, u32)>,
        area: Option<(u16, u16)>,
        action: Option<&Action>,
        layout: Option<u32>,
        items: &[Placement],
    ) -> Result<Vec<u8>> {
        ensure!(name.len() <= 36, "分组名最多 36 个 UTF-8 字节");
        ensure!(items.len() <= 255, "分组不能超过 255 个子控件");
        ensure!(!items.is_empty(), "分组需要子控件");
        let stride = if self.wide_groups { 12 } else { 8 };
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
            None => 0,
            Some(Action::Shortcut(code)) => *code,
            Some(Action::Workout(_)) => 0x20f3,
            Some(Action::Lua(_)) => 0x2383,
            Some(Action::QuickApp(_)) => 0x0ff3,
        };
        if let Some((_, focus)) = sprites {
            flags |= 4;
            b.extend_from_slice(&focus.to_le_bytes());
        }
        if let Some((width, height)) = area {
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
        if let Some(code) = layout {
            flags |= 0x4000;
            b.extend_from_slice(&code.to_le_bytes());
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
