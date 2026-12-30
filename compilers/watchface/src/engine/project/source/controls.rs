use super::{
    Node, Scene, attributes, check_attributes, fields, layout::Rect, location, required,
    style::TextStyle,
};
use crate::engine::model::{Action, AppEntry, Direction, ImageRef, Kind, Page, Visibility, Widget};
use anyhow::{Context, Result, bail, ensure};

pub(super) enum Tag {
    Bitmap,
    Frame,
    Group,
    Stack(Direction),
    Panel,
    Choose,
    When,
    Otherwise,
    Options,
    Choice,
    Position,
    Text,
    Span,
    Rect,
    Path,
    Vector,
    Ticks,
    Image,
    Tap,
    Digits,
    Atlas,
    Animation,
    Hand,
    Gauge,
    Line,
    Arc,
}

impl Tag {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "bitmap" => Self::Bitmap,
            "frame" | "missing" | "default" => Self::Frame,
            "group" => Self::Group,
            "row" => Self::Stack(Direction::Row),
            "column" => Self::Stack(Direction::Column),
            "panel" => Self::Panel,
            "choose" => Self::Choose,
            "when" => Self::When,
            "otherwise" => Self::Otherwise,
            "options" => Self::Options,
            "choice" => Self::Choice,
            "position" => Self::Position,
            "text" | "arc-text" => Self::Text,
            "span" => Self::Span,
            "rect" => Self::Rect,
            "path" => Self::Path,
            "vector" => Self::Vector,
            "ticks" => Self::Ticks,
            "image" => Self::Image,
            "tap" => Self::Tap,
            "digits" => Self::Digits,
            "atlas" => Self::Atlas,
            "animation" => Self::Animation,
            "hand" => Self::Hand,
            "gauge" => Self::Gauge,
            "line" => Self::Line,
            "arc" => Self::Arc,
            _ => return None,
        })
    }
}

pub(super) fn keys(n: Node<'_>, extra: &[&str]) -> Result<()> {
    let common: &[&str] = match n.tag_name().name() {
        "group" | "image" | "rect" | "path" | "vector" | "ticks" | "text" | "arc-text" => &[
            "id",
            "class",
            "style",
            "media",
            "visible",
            "hidden",
            "available",
            "unavailable",
        ],
        _ => &["id", "class", "style", "media"],
    };
    check_attributes(n, extra, common)
}

pub(super) fn push(n: Node<'_>, page: &mut Page, rect: Rect, kind: Kind) -> Result<Rect> {
    let (x, y) = rect.pos()?;
    page.widgets.push(Widget {
        name: n.attribute("name").unwrap_or_default().to_owned(),
        location: location(n),
        x,
        y,
        size: rect.size()?,
        kind,
    });
    Ok(rect)
}

impl Scene<'_> {
    pub(super) fn action(&self, value: &str) -> Result<Action> {
        if let Some(path) = value.strip_prefix("lua:") {
            return Action::lua(&self.asset(path)?);
        }
        Action::parse(value)
    }

    fn entry(&self, n: Node<'_>, page: &mut Page, depth: u8) -> Result<()> {
        attributes(n, &["src", "media"])?;
        let (label, extension) = if n.has_tag_name("lua") {
            ("Lua", ".lua")
        } else {
            ("Rive", ".riv")
        };
        ensure!(depth == 0, "{label} 入口必须直接放在 screen 或 aod 下");
        let src = required(n, "src")?;
        ensure!(
            src.ends_with(extension),
            "{label} 入口应为 {extension} 文件"
        );
        let entry = AppEntry::from_file(self.asset(src)?)?;
        let duplicate = page.widgets.iter().any(|w| match &w.kind {
            Kind::Entry(existing) => {
                std::mem::discriminant(existing) == std::mem::discriminant(&entry)
            }
            _ => false,
        });
        ensure!(!duplicate, "每页只能有一个 {label} 入口");
        page.widgets.push(Widget {
            location: location(n),
            name: String::new(),
            x: 0,
            y: 0,
            size: (0, 0),
            kind: Kind::Entry(entry),
        });
        Ok(())
    }

    pub(super) fn draw(
        &self,
        n: Node<'_>,
        parent: Rect,
        text: &TextStyle,
        page: &mut Page,
        depth: u8,
        flow: bool,
    ) -> Result<()> {
        for child in self.children(n) {
            if depth == 0 && child.has_tag_name("bitmap") {
                continue;
            }
            self.control(child, parent, text, page, depth, flow)
                .with_context(|| location(child))?;
        }
        Ok(())
    }

    pub(super) fn no_children(&self, n: Node<'_>) -> Result<()> {
        if let Some(child) = self.children(n).next() {
            bail!(
                "<{}> 不能包含子控件 {}",
                n.tag_name().name(),
                location(child)
            );
        }
        Ok(())
    }

    pub(super) fn leaf(&self, n: Node<'_>, extra: &[&str]) -> Result<()> {
        keys(n, extra)?;
        self.no_children(n)
    }

    pub(super) fn static_layer(
        &self,
        n: Node<'_>,
        page: &mut Page,
        rect: Rect,
        file: ImageRef,
    ) -> Result<Rect> {
        let button = n.attribute("action").map(|v| self.action(v)).transpose()?;
        push(n, page, rect, Kind::Static { file, button })
    }

    pub(super) fn filter_layers(&self, n: Node<'_>, page: &mut Page, start: usize) -> Result<()> {
        let mut filters = ["visible", "hidden", "available", "unavailable"]
            .into_iter()
            .filter_map(|key| n.attribute(key).map(|value| (key, value)));
        let Some((key, value)) = filters.next() else {
            return Ok(());
        };
        ensure!(
            filters.next().is_none(),
            "visible、hidden、available、unavailable 只能指定一项"
        );
        let signal = fields::numeric(value).with_context(|| key)?;
        let filter = match key {
            "available" => Visibility::Available(signal),
            "unavailable" => Visibility::Unavailable(signal),
            _ => {
                ensure!(
                    self.view.profile.supports_visibility(signal),
                    "此目标不支持 {key}={value:?}，请使用 atlas 或实时条件"
                );
                if key == "visible" {
                    Visibility::On(signal)
                } else {
                    Visibility::Off(signal)
                }
            }
        };
        let mut layers = page.widgets.split_off(start);
        for w in &mut layers {
            page.apply_visibility(&mut w.kind, filter)
                .with_context(|| w.location.clone())?;
        }
        page.widgets.extend(layers);
        Ok(())
    }

    pub(super) fn control(
        &self,
        n: Node<'_>,
        parent: Rect,
        text: &TextStyle,
        page: &mut Page,
        depth: u8,
        flow: bool,
    ) -> Result<Rect> {
        ensure!(depth <= 32, "控件嵌套超过 32 层");
        let tag = n.tag_name().name();
        if matches!(tag, "lua" | "rive") {
            self.no_children(n)?;
            return self.entry(n, page, depth).map(|_| parent);
        }
        let start = page.widgets.len();
        if tag == "svg" {
            // No VWF style, ID, visibility or action lookup inside the SVG.
            let rect = self.inline_svg(n, parent, page)?;
            return finish(page, start, rect, flow);
        }
        let tag = Tag::parse(tag).with_context(|| format!("未知控件 <{tag}>"))?;
        let style = self.sheet.resolve(n, text)?;
        let layout = &style.layout;
        let rect = match tag {
            Tag::Frame => bail!("<{}> 只能放在帧列表里", n.tag_name().name()),
            Tag::Bitmap => bail!("bitmap 必须直接放在 watchface、screen 或 aod 下"),
            Tag::Group if style.angle % 3600 == 0 => {
                keys(n, &[])?;
                let rect = layout.place(parent, (parent.width, parent.height))?;
                self.draw(n, rect, &style.text, page, depth + 1, flow)?;
                self.filter_layers(n, page, start)?;
                return Ok(rect);
            }
            Tag::Stack(axis) => self.stack(n, parent, style, page, depth, axis),
            Tag::Group | Tag::Panel | Tag::When | Tag::Otherwise | Tag::Choice => {
                self.panel(n, parent, style, page, depth)
            }
            Tag::Choose => self.switch(n, parent, style, page, depth),
            Tag::Options => self.options(n, parent, style, page, depth),
            Tag::Position => bail!("position 只能放在 options 里"),
            Tag::Span => bail!("span 只能放在 arc-text 里"),
            Tag::Text => self.label(n, parent, style, page),
            Tag::Rect => {
                self.leaf(n, &["action"])?;
                let rect = layout.explicit(parent)?;
                let file = style.rectangle(page, rect.size()?)?;
                self.static_layer(n, page, rect, file)
            }
            Tag::Path => self.path(n, parent, style, page, None),
            Tag::Ticks => self.ticks(n, parent, style, page),
            Tag::Vector => self.vector(n, parent, style, page),
            Tag::Image => {
                self.leaf(n, &["src", "action"])?;
                let file = self.image(required(n, "src")?)?;
                let rect = layout.original(parent, page.dimensions(&file, None)?)?;
                self.static_layer(n, page, rect, file)
            }
            Tag::Tap => {
                self.leaf(n, &["action"])?;
                let rect = layout.explicit(parent)?;
                let area = page.hit_area(self.action(required(n, "action")?)?)?;
                push(n, page, rect, area)
            }
            Tag::Digits => self.digits(n, parent, style, page, depth),
            Tag::Atlas => self.atlas(n, parent, style, page, depth),
            Tag::Hand | Tag::Gauge => self.pointer(n, parent, style, page),
            Tag::Line | Tag::Arc => self.progress(n, parent, style, page),
            Tag::Animation => self.animation(n, parent, style, page, depth),
        }?;
        self.filter_layers(n, page, start)?;
        finish(page, start, rect, flow)
    }
}

fn finish(page: &mut Page, start: usize, rect: Rect, flow: bool) -> Result<Rect> {
    if flow {
        ensure!(
            rect.pos()? == (0, 0),
            "固件自动排版会覆盖坐标，请将带偏移的内容包在一个固定大小的 panel 中"
        );
        page.flow_item(start, rect.size()?)?;
    }
    Ok(rect)
}
