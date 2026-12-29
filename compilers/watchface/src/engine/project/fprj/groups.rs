//! Runtime grouping is independent of palette selection. Plain containers
//! still flatten; an explicit layout lets firmware reflow live values.
use super::{
    Action, Align, Choice, Direction, Flow, GroupStyle, Panel, PanelRole, THEME_NAMESPACE,
    condition, image_ref, parse, positions, source,
};
use crate::engine::model::SlotMode;
use anyhow::{Context, Result, bail, ensure};
use roxmltree::Node;

pub(super) const ATTRS: &[&str] = &[
    "layout",
    "align",
    "cross",
    "gap",
    "action",
    "options",
    "positions",
    "link",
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
        ensure!(
            n.children()
                .filter(Node::is_element)
                .all(|c| c.has_attribute((THEME_NAMESPACE, "thumbnail"))),
            "v:options 的子项需要 Shape=34 和 v:thumbnail"
        );
        let focus = arg("focus").map(image_ref).transpose()?;
        ensure!(
            !focus.as_ref().is_some_and(|s| s.varies()),
            "v:focus 应为固定图片"
        );
        return Ok(GroupStyle::Options {
            focus,
            default: arg("default").map(str::to_owned),
            mode: SlotMode::new(
                match arg("positions") {
                    None => vec![],
                    Some(value) => positions(value.split('|').map(|item| {
                        let (x, y) = item
                            .split_once(',')
                            .context("v:positions 应为 x,y|x,y 等绝对坐标")?;
                        Ok((parse(x, "v:positions x")?, parse(y, "v:positions y")?))
                    }))?,
                },
                arg("link").map(|key| parse(key, "v:link")).transpose()?,
            )?,
        });
    }
    ensure!(
        arg("focus")
            .or(arg("default"))
            .or(arg("positions"))
            .or(arg("link"))
            .is_none(),
        "v:focus、v:positions、v:link 和 v:default 只能放在 v:options 上"
    );
    ensure!(name.len() <= 36, "分组名最多 36 个 UTF-8 字节");
    let role = if let Some(file) = thumb {
        ensure!(!name.is_empty(), "候选项需要 Name");
        ensure!(!file.contains("{color}"), "选项缩略图应为固定图片");
        PanelRole::Choice(Choice {
            thumbnail: image_ref(file)?,
            focus: None,
            localized_name: super::localized::read(n, name, 36)?,
        })
    } else if let Some(s) = when {
        PanelRole::Branch(condition::branch(s, "v:when", |v| source(v, "v:when"))?)
    } else {
        PanelRole::Plain
    };

    let layout = layout
        .map(|direction| {
            let align = |key| match arg(key).unwrap_or("center") {
                "start" => Ok(Align::Start),
                "center" => Ok(Align::Center),
                "end" => Ok(Align::End),
                other => bail!("v:{key}={other:?} 应为 start、center 或 end"),
            };
            let direction = match direction {
                "row" => Direction::Row,
                "column" => Direction::Column,
                _ => bail!("v:layout={direction:?} 应为 row 或 column"),
            };
            let gap: i16 = parse(arg("gap").unwrap_or("0"), "v:gap")?;
            // Main, cross and track alignment. A single track shares the
            // requested cross alignment, regardless of the tallest item.
            let cross = align("cross")?;
            Flow {
                direction,
                main: align("align")?,
                cross,
                items: cross,
                gap,
            }
            .checked()
            .context("v:gap")
        })
        .transpose()?;
    Ok(GroupStyle::Panel(Panel {
        role,
        action: action.map(Action::parse).transpose()?,
        layout,
    }))
}
