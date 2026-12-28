//! Runtime grouping is independent of palette selection. Plain containers
//! still flatten; an explicit layout lets firmware reflow live values.
use super::{Action, Kind, Project, THEME_NAMESPACE, condition::Branch, parse, resource};
use anyhow::{Context, Result, bail, ensure};
use roxmltree::Node;

pub(in crate::engine) enum GroupStyle {
    Options {
        focus: Option<String>,
        default: Option<String>,
        positions: Vec<(u16, u16)>,
    },
    Choose,
    Panel(Panel),
}

pub(in crate::engine) struct Panel {
    pub choice: Option<Choice>,
    pub branch: Option<Branch>,
    pub action: Option<Action>,
    pub layout: Option<u32>,
}

pub(in crate::engine) struct Choice {
    pub thumbnail: String,
    pub focus: Option<String>,
    pub localized_name: Option<Vec<u8>>,
}

pub(super) const ATTRS: &[&str] = &[
    "layout",
    "align",
    "cross",
    "gap",
    "action",
    "options",
    "positions",
    "default",
    "thumbnail",
    "focus",
    "choose",
    "when",
];

pub(super) fn group(n: Node<'_, '_>) -> Result<GroupStyle> {
    let arg = |key| n.attribute((THEME_NAMESPACE, key));
    let layout = arg("layout");
    let action = arg("action");
    let thumb = arg("thumbnail");
    let options = arg("options");
    let when = arg("when");
    if let Some(value) = arg("choose") {
        ensure!(
            value == "1" && ATTRS.iter().all(|&a| a == "choose" || arg(a).is_none()),
            "条件分组应只指定 v:choose=\"1\""
        );
        return Ok(GroupStyle::Choose);
    }
    ensure!(
        when.is_none() || (options.is_none() && thumb.is_none()),
        "v:when 不能和可选组件混用"
    );
    let name = n.attribute("Name").unwrap_or_default();
    ensure!(
        options.is_none() || layout.or(action).or(thumb).is_none(),
        "v:options 不能与其他分组类型混用"
    );
    ensure!(
        layout.is_some() || ["align", "cross", "gap"].iter().all(|&a| arg(a).is_none()),
        "对齐和间距需要 v:layout"
    );
    if let Some(s) = options {
        ensure!(s == "1", "v:options 只能为 1");
        let focus = arg("focus").map(resource).transpose()?;
        ensure!(
            !focus.as_deref().is_some_and(|s| s.contains("{color}")),
            "v:focus 应为固定图片"
        );
        return Ok(GroupStyle::Options {
            focus,
            default: arg("default").map(str::to_owned),
            positions: match arg("positions") {
                None => vec![],
                Some(value) => positions(value.split('|').map(|item| {
                    let (x, y) = item
                        .split_once(',')
                        .context("v:positions 应为 x,y|x,y 等绝对坐标")?;
                    Ok((parse(x, "v:positions x")?, parse(y, "v:positions y")?))
                }))?,
            },
        });
    }
    ensure!(
        arg("focus")
            .or(arg("default"))
            .or(arg("positions"))
            .is_none(),
        "v:focus、v:positions 和 v:default 只能放在 v:options 上"
    );
    ensure!(name.len() <= 36, "分组名最多 36 个 UTF-8 字节");
    let choice = if let Some(file) = thumb {
        ensure!(!name.is_empty(), "候选项需要 Name");
        ensure!(!file.contains("{color}"), "选项缩略图应为固定图片");
        Some(Choice {
            thumbnail: resource(file)?,
            focus: None,
            localized_name: super::localized::encode(n, name, 36)?,
        })
    } else {
        None
    };

    let layout = layout
        .map(|direction| {
            let align = |key| match arg(key).unwrap_or("center") {
                "start" => Ok(0u32),
                "center" => Ok(1),
                "end" => Ok(2),
                other => bail!("v:{key}={other:?} 应为 start、center 或 end"),
            };
            let column = match direction {
                "row" => false,
                "column" => true,
                _ => bail!("v:layout={direction:?} 应为 row 或 column"),
            };
            let gap: i16 = parse(arg("gap").unwrap_or("0"), "v:gap")?;
            ensure!(
                n.children().filter(Node::is_element).all(|child| ["X", "Y"]
                    .iter()
                    .all(|&k| child.attribute(k).is_none_or(|v| v.parse::<i16>() == Ok(0)))),
                "v:layout 自动排列子项，子项的 X、Y 应为 0"
            );
            // Main, cross and track alignment. A single track shares the
            // requested cross alignment, regardless of the tallest item.
            let cross = align("cross")?;
            flex(column, align("align")?, cross, cross, gap)
        })
        .transpose()?;
    Ok(GroupStyle::Panel(Panel {
        choice,
        branch: when.map(Branch::parse).transpose()?,
        action: action.map(Action::parse).transpose()?,
        layout,
    }))
}

/// Position choices are absolute screen coordinates. The renderer picks
/// the first pair on a fresh install and remembers the index thereafter.
pub(super) fn positions(
    pairs: impl Iterator<Item = Result<(u16, u16)>>,
) -> Result<Vec<(u16, u16)>> {
    let mut result = Vec::new();
    for pair in pairs {
        let (x, y) = pair?;
        ensure!(
            x <= 1023 && y <= 1023,
            "可选位置 ({x},{y}) 的坐标超出 0..1023"
        );
        ensure!(result.len() < 255, "可选位置超过 255 个");
        result.push((x, y));
    }
    ensure!(result.len() >= 2, "可移动组件至少需要两个位置");
    Ok(result)
}

/// The editor uses a single position selector, sized from the first
/// style. Each choice moves *all* the slots on the current page. A slot
/// without coordinates would otherwise jump to (0,0) on the first swipe.
impl Project {
    pub(in crate::engine) fn link_positions(&mut self) -> Result<()> {
        let mut primary = 0;
        for (i, page) in self.pages.iter_mut().enumerate() {
            let slots = page
                .widgets
                .iter_mut()
                .filter_map(|w| {
                    if let Kind::Group {
                        style: GroupStyle::Options { positions, .. },
                        ..
                    } = &mut w.kind
                    {
                        Some((positions, w.x, w.y, &w.location))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            let Some(count) = slots
                .iter()
                .find_map(|(p, ..)| (!p.is_empty()).then_some(p.len()))
            else {
                continue;
            };
            if i == 0 {
                primary = count;
            }
            ensure!(
                primary != 0,
                "固件从第一套样式生成位置菜单，请将带有可移动组件的样式放在首位"
            );
            let mut presets = vec![Vec::new(); primary];
            for (positions, x, y, loc) in slots {
                if positions.is_empty() {
                    ensure!(
                        (0..=1023).contains(&x) && (0..=1023).contains(&y),
                        "{loc} 和可移动组件同页时，固定组件的坐标 ({x},{y}) 也需要在 0..1023 内"
                    );
                    positions.resize(primary, (x as u16, y as u16));
                    continue;
                }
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
                    "页面 {} 的第 {} 套位置与前面的组合重复",
                    i + 1,
                    j + 1
                );
            }
        }
        Ok(())
    }
}

pub(super) fn flex(column: bool, main: u32, cross: u32, items: u32, gap: i16) -> Result<u32> {
    ensure!(gap.unsigned_abs() <= 511, "v:gap 应在 -511..511 之间");
    Ok(u32::from(column)
        | (main << 2)
        | (cross << 5)
        | (items << 8)
        | (u32::from(gap.unsigned_abs()) << 11)
        | (u32::from(gap < 0) << 20))
}
