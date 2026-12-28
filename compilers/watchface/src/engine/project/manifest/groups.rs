use super::super::{
    Action, GroupStyle, Panel,
    groups::{Choice, flex, positions},
};
use super::*;

fn jump(resources: &Resources<'_>, n: Element<'_>) -> Result<Option<Action>> {
    let Some(target) = n.attribute("jumpApp") else {
        ensure!(!n.has_attribute("args"), "args 缺少 jumpApp");
        return Ok(None);
    };
    if target == "luaApplication" {
        let file = resources.get(required(n, "args")?)?;
        ensure!(
            file.has_tag_name("File"),
            "luaApplication 的 args 应引用 File"
        );
        return Action::lua(required(file, "filename")?).map(Some);
    }
    ensure!(
        !n.has_attribute("args"),
        "尚未确认 jumpApp={target:?} 的 args 调用方式"
    );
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
        "wechat" => bail!("微信应用与 wxpay 付款码不同，请明确跳转目标"),
        other => other,
    };
    Action::parse(action).map(Some)
}

fn layout(n: Element<'_>) -> Result<Option<u32>> {
    let Some(dir) = n.attribute("flex_direction") else {
        ensure!(
            ["justify_content", "align_content", "align_items", "gap"]
                .iter()
                .all(|&k| !n.has_attribute(k)),
            "自动布局需要 flex_direction"
        );
        return Ok(None);
    };
    let column = match dir {
        "row" => false,
        "column" => true,
        _ => bail!("flex_direction={dir:?} 应为 row 或 column"),
    };
    let align = |key| match n.attribute(key).unwrap_or("flex-start") {
        "flex-start" => Ok(0),
        "center" => Ok(1),
        "flex-end" => Ok(2),
        other => bail!("{key}={other:?} 不是有效对齐值"),
    };
    flex(
        column,
        align("justify_content")?,
        align("align_content")?,
        align("align_items")?,
        num(n, "gap", 0)?,
    )
    .map(Some)
}

impl<'a> Resources<'a> {
    pub(super) fn place(&mut self, item: Element<'a>, choice: bool) -> Result<Widget> {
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
            location: format!("{} → {}", location(item), location(n)),
            name: String::new(),
            x: num(item, "x", 0)?,
            y: num(item, "y", 0)?,
            size: (0, 0),
            kind: self.kind(n, choice).with_context(|| location(n))?,
        };
        if n.has_tag_name("Widget") {
            let name = n.attribute("widgetName").unwrap_or(required(n, "name")?);
            let (title, localized_name) = self.title(name, 36)?;
            widget.name = title;
            widget.size = (num(n, "w", 0)?, num(n, "h", 0)?);
            if let Kind::Group {
                style: GroupStyle::Panel(panel),
                ..
            } = &mut widget.kind
                && let Some(choice) = &mut panel.choice
            {
                choice.localized_name = localized_name;
            }
        }
        self.stack.pop();
        Ok(widget)
    }

    fn kind(&mut self, n: Element<'a>, choice: bool) -> Result<Kind> {
        match n.tag_name().name() {
            "Image" => Ok(Kind::Static {
                file: self.image(self.stack.last().context("缺少图片引用")?)?,
                button: None,
            }),
            "File" => {
                let file = resource(required(n, "filename")?)?;
                ensure!(
                    file.ends_with(".lua") || file.ends_with(".riv"),
                    "只能以 .lua 或 .riv 作为入口，收到 {file:?}"
                );
                Ok(Kind::Entry(file))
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
                Ok(Kind::Animation {
                    files,
                    repeat,
                    delay,
                })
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
                        positions,
                    },
                    children: self.members(n, true)?,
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
                let choice = if choice {
                    Some(Choice {
                        thumbnail: self.fixed(required(n, "preview")?)?,
                        focus: n.attribute("editBox").map(|v| self.fixed(v)).transpose()?,
                        localized_name: None,
                    })
                } else {
                    None
                };
                let panel = Panel {
                    choice,
                    branch: None,
                    action: jump(self, n)?,
                    layout: layout(n)?,
                };
                let children = self.members(n, false)?;
                Ok(Kind::Group {
                    style: GroupStyle::Panel(panel),
                    children,
                })
            }
            tag if tag.starts_with("DataItem") => self.control(n),
            tag => bail!("{tag} 不能单独作为显示项"),
        }
    }

    fn members(&mut self, n: Element<'a>, slot: bool) -> Result<Vec<Widget>> {
        let mut items = vec![];
        let keys: &[&str] = if slot { &["ref"] } else { &["ref", "x", "y"] };
        for item in children(n, "Item") {
            validate(item, keys, &[])?;
            let member = self.place(item, slot).with_context(|| location(item))?;
            items.push(member);
            ensure!(items.len() <= 255 + usize::from(slot), "分组中 Item 过多");
        }
        ensure!(!items.is_empty(), "分组需要 Item");
        Ok(items)
    }
}
