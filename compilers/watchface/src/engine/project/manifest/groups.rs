use super::super::{
    Action, Align, AppEntry, Choice, Direction, Flow, GroupStyle, Panel, PanelRole, positions,
};
use super::*;
use crate::engine::{animation::Animation, model::SlotMode};

fn jump(resources: &Resources<'_>, n: Element<'_>) -> Result<Option<Action>> {
    let Some(target) = n.attribute("jumpApp") else {
        ensure!(!n.has_attribute("args"), "args 缺少 jumpApp");
        return Ok(None);
    };
    match (target, n.attribute("args")) {
        ("luaApplication", _) => {
            let file = resources.get(required(n, "args")?)?;
            ensure!(
                file.has_tag_name("File"),
                "luaApplication 的 args 应引用 File"
            );
            return Action::lua(required(file, "filename")?).map(Some);
        }
        ("jsApplication", _) => {
            bail!("尚未验证表盘内的 JS 脚本入口，请将已安装的快应用指定为 quickApplication")
        }
        ("quickApplication", _) => return Action::app(required(n, "args")?).map(Some),
        ("sport", Some(activity)) => return Action::workout(activity).map(Some),
        (_, Some(_)) => bail!("尚未确认 jumpApp={target:?} 的 args 调用方式"),
        ("wechat", None) => return Action::app("wechat").map(Some),
        _ => {}
    }
    let action = match target {
        "activities" => "steps",
        "heartrate" => "hrm",
        "sport" => "workout",
        "media" => "music",
        "chronograph" => "stopwatch",
        "remoteCamera" => "photo",
        "womenHealth" => "women",
        "wxpay" => "wechat",
        "nfcCard" => "cards",
        "voiceAssistant" => "voice",
        "vitalityValue" => "vitality",
        "miJia" => "mihome",
        "calendar" => "scheduler",
        "perpetualcalendar" => "calendar",
        other => other,
    };
    Action::parse(action).map(Some)
}

fn layout(n: Element<'_>) -> Result<Option<Flow>> {
    let Some(dir) = n.attribute("flex_direction") else {
        ensure!(
            ["justify_content", "align_content", "align_items", "gap"]
                .iter()
                .all(|&k| !n.has_attribute(k)),
            "自动布局需要 flex_direction"
        );
        return Ok(None);
    };
    let direction = match dir {
        "row" => Direction::Row,
        "column" => Direction::Column,
        _ => bail!("flex_direction={dir:?} 应为 row 或 column"),
    };
    let align = |key| match n.attribute(key).unwrap_or("flex-start") {
        "flex-start" => Ok(Align::Start),
        "center" => Ok(Align::Center),
        "flex-end" => Ok(Align::End),
        other => bail!("{key}={other:?} 不是有效对齐值"),
    };
    Flow {
        direction,
        main: align("justify_content")?,
        cross: align("align_content")?,
        items: align("align_items")?,
        gap: num(n, "gap", 0)?,
    }
    .checked()
    .map(Some)
}

impl<'a> Resources<'a> {
    pub(super) fn place(
        &mut self,
        item: Element<'a>,
        choice: bool,
        page: &mut Page,
    ) -> Result<Widget> {
        let value = required(item, "ref")?;
        let n = self.get(value)?;
        ensure!(
            self.stack.len() < 32 && !self.stack.contains(&value),
            "引用过深或循环引用 {value}"
        );
        ensure!(
            !choice || n.has_tag_name("Widget"),
            "Slot 中的 Item 需要引用 Widget"
        );
        self.count += 1;
        ensure!(self.count <= 65535, "展开后控件与资源引用总数超过 65535");
        self.stack.push(value);
        let mut widget = Widget {
            location: Location {
                path: format!("{} → {}", location(item), location(n).path),
                ..location(n)
            },
            name: String::new(),
            x: num(item, "x", 0)?,
            y: num(item, "y", 0)?,
            size: (0, 0),
            kind: self.kind(n, choice, page).with_context(|| location(n))?,
        };
        if n.has_tag_name("Widget") {
            let name = n.attribute("widgetName").unwrap_or(required(n, "name")?);
            let (title, localized_name) = self.title(name, 36)?;
            widget.name = title;
            widget.size = (num(n, "w", 0)?, num(n, "h", 0)?);
            if matches!(widget.kind, Kind::Static { .. }) {
                ensure!(
                    widget.size.0 > 0 && widget.size.1 > 0,
                    "空点击区域需要 w 和 h"
                );
            } else {
                page.infer_area(&mut widget, Some(&self.declared))
                    .with_context(|| location(n))?;
            }
            if let Kind::Group {
                style: GroupStyle::Panel(panel),
                ..
            } = &mut widget.kind
                && let PanelRole::Choice(choice) = &mut panel.role
            {
                choice.localized_name = localized_name;
            }
        }
        self.stack.pop();
        Ok(widget)
    }

    fn kind(&mut self, n: Element<'a>, choice: bool, page: &mut Page) -> Result<Kind> {
        match n.tag_name().name() {
            "Image" => Ok(Kind::Static {
                file: self.image(self.stack.last().context("缺少图片引用")?)?,
                button: None,
            }),
            "File" => {
                let file = resource(required(n, "filename")?)?;
                Ok(Kind::Entry(AppEntry::from_file(file)?))
            }
            "Sprite" => {
                validate(n, &["name", "ref", "repeatCount", "interval"], &[])?;
                let files = self.list(required(n, "ref")?, None)?;
                let repeat = num(n, "repeatCount", 0)?;
                let delay = num(n, "interval", 0)?;
                ensure!(
                    delay > 0 && files.len() >= 2,
                    "Sprite 需要至少两帧，interval 为 1..65535 毫秒"
                );
                self.count += files.len();
                Ok(Kind::Animation(Animation::single(files, repeat, delay)))
            }
            "Slot" => {
                validate(n, &["name", "type", "movable"], &["Item", "Position"])?;
                ensure!(
                    required(n, "type")? == "widget",
                    "Slot 需要 type=\"widget\""
                );
                let positions = if flag(n, "movable")? {
                    positions(children(n, "Position").map(|p| {
                        validate(p, &["x", "y"], &[])?;
                        Ok((
                            parse(required(p, "x")?, "Position.x")?,
                            parse(required(p, "y")?, "Position.y")?,
                        ))
                    }))?
                } else {
                    ensure!(
                        children(n, "Position").next().is_none(),
                        "Position 需要 movable=\"true\""
                    );
                    vec![]
                };
                Ok(Kind::Group {
                    style: GroupStyle::Options {
                        focus: None,
                        default: None,
                        mode: SlotMode::new(
                            positions,
                            n.attribute((THEME_NAMESPACE, "link"))
                                .map(|key| parse(key, "v:link"))
                                .transpose()?,
                        )?,
                    },
                    children: self.members(n, true, page)?,
                })
            }
            "Widget" => {
                validate(
                    n,
                    &[
                        "name",
                        "widgetName",
                        "groupType",
                        "jumpApp",
                        "args",
                        "w",
                        "h",
                        "preview",
                        "editBox",
                        "flex_direction",
                        "justify_content",
                        "align_content",
                        "align_items",
                        "gap",
                    ],
                    &["Item"],
                )?;
                ensure!(
                    n.attribute("groupType").unwrap_or("general") == "general",
                    "仅支持 general 分组"
                );
                let role = if choice {
                    PanelRole::Choice(Choice {
                        thumbnail: self.fixed(required(n, "preview")?)?,
                        focus: n.attribute("editBox").map(|v| self.fixed(v)).transpose()?,
                        localized_name: None,
                    })
                } else {
                    PanelRole::Plain
                };
                let panel = Panel {
                    role,
                    action: jump(self, n)?,
                    layout: layout(n)?,
                };
                // An empty Widget with a named destination is a
                // transparent hit region over already painted layers.
                if !choice && panel.layout.is_none() && children(n, "Item").next().is_none() {
                    return page.hit_area(panel.action.context("空 Widget 需要 jumpApp")?);
                }
                let children = self.members(n, false, page)?;
                Ok(Kind::Group {
                    style: GroupStyle::Panel(panel),
                    children,
                })
            }
            tag if tag.starts_with("DataItem") => self.control(n),
            tag => bail!("{tag} 不能单独作为显示项"),
        }
    }

    fn members(&mut self, n: Element<'a>, slot: bool, page: &mut Page) -> Result<Vec<Widget>> {
        let mut items = vec![];
        for item in children(n, "Item") {
            validate(item, &["ref", "x", "y"], &[])?;
            let member = self
                .place(item, slot, page)
                .with_context(|| location(item))?;
            items.push(member);
            ensure!(!slot || items.len() <= 255, "Slot 最多 255 个候选项");
        }
        ensure!(!items.is_empty(), "分组需要 Item");
        Ok(items)
    }
}
