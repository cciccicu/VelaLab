//! Named bindings never evaluate user expressions. Resolve a field once,
//! including its type, before choosing a native or rasterized label.
use super::{
    Node, Scene,
    controls::keys,
    layout::Rect,
    parse, required,
    style::{Paint, Style, TextStyle},
};
use crate::{
    DATA_SOURCES, DataSource, ValueType,
    engine::{
        model::{
            Binding, FrameMap, Kind, Page, Rule, Segment, Shade, SystemFont, SystemText, TextRun,
            Weight,
        },
        text::{self, LocalFont, Typesetting},
    },
};
use anyhow::{Context, Result, bail, ensure};

fn lookup(name: &str) -> Result<&'static DataSource> {
    DATA_SOURCES
        .iter()
        .find(|s| s.name.strip_prefix('@') == Some(name))
        .with_context(|| format!("未知数据源 {name:?}，请按 sources 中的名称填写并省略 @"))
}

fn code(field: &DataSource) -> Result<[u8; 2]> {
    Ok(u16::from_str_radix(field.code, 16)?.to_be_bytes())
}

pub(super) fn flag(n: Node<'_>, key: &str, default: bool) -> Result<bool> {
    match n.attribute(key) {
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        None => Ok(default),
        _ => bail!("{key} 只能是 true 或 false"),
    }
}

pub(super) fn optional<T: std::str::FromStr>(n: Node<'_>, key: &str) -> Result<Option<T>> {
    n.attribute(key).map(|v| parse(v, key)).transpose()
}

pub(super) fn numeric(value: &str) -> Result<[u8; 2]> {
    let name = value
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .filter(|s| !s.contains(['{', '}', ':']))
        .with_context(|| format!("{value:?} 需要单个数值字段，如 {{battery}}"))?;
    let field = lookup(name)?;
    ensure!(
        field.value_type != ValueType::Text,
        "{name:?} 是文字数据源，请用系统字体 text"
    );
    code(field)
}

pub(super) fn binding(n: Node<'_>) -> Result<Binding> {
    let code = numeric(required(n, "value")?).context("value")?;
    let rule = if flag(n, "match-unit", false)? {
        Rule::MatchUnit
    } else {
        Rule::Always
    };
    Binding::new(code, rule, optional(n, "refresh-ms")?)
}

fn parts(mut s: &str) -> Result<Vec<Segment>> {
    ensure!(
        !s.is_empty() && !s.chars().any(char::is_control),
        "text 需要单行非空内容"
    );
    let mut result = Vec::new();
    while !s.is_empty() {
        if let Some(after) = s.strip_prefix('{') {
            let (field, tail) = after.split_once('}').context("数据绑定缺少右花括号")?;
            let (name, spec) = field
                .split_once(':')
                .map_or((field, None), |(k, v)| (k, Some(v)));
            let source = lookup(name)?;
            let fmt = super::super::fields::format(source.value_type, spec)
                .with_context(|| format!("字段 {{{field}}}"))?;
            result.push(Segment::Value(code(source)?, fmt));
            s = tail;
        } else {
            let (value, tail) = s.split_at(s.find('{').unwrap_or(s.len()));
            ensure!(!value.contains('}'), "text 包含多余的右花括号");
            result.push(Segment::Text(value.to_owned()));
            s = tail;
        }
    }
    Ok(result)
}

fn raw_text(n: Node<'_>) -> String {
    n.children()
        .filter(|c| c.is_text())
        .filter_map(|c| c.text())
        .collect()
}

fn content(n: Node<'_>) -> String {
    raw_text(n).trim().to_owned()
}

enum LabelValue {
    Template(Vec<Segment>, Option<u16>),
    States(Binding, Vec<String>, FrameMap),
}

impl Scene<'_> {
    fn text_runs(&self, n: Node<'_>, parent: &TextStyle) -> Result<Vec<TextRun>> {
        keys(n, &["hide-missing"])?;
        if self.children(n).next().is_none() {
            return Ok(vec![TextRun::plain(parts(&content(n))?)]);
        }
        ensure!(
            n.has_tag_name("arc-text"),
            "分色 span 只适用于系统弧形文字 arc-text"
        );
        let mut runs = Vec::new();
        // Drop XML indentation before trimming the two ends of the line.
        // An ordinary space between inline spans remains significant.
        let mut nodes = n
            .children()
            .filter(|c| {
                if c.is_text() {
                    let s = c.text().unwrap_or_default();
                    !s.trim().is_empty() || !s.contains(['\n', '\r'])
                } else {
                    self.selected.contains(&c.id())
                }
            })
            .peekable();
        while let Some(child) = nodes.next() {
            let run = if child.is_text() {
                let mut s = child.text().unwrap_or_default();
                if runs.is_empty() {
                    s = s.trim_start();
                }
                if nodes.peek().is_none() {
                    s = s.trim_end();
                }
                if s.is_empty() {
                    continue;
                }
                TextRun::plain(parts(s)?)
            } else {
                self.span(child, parent)
                    .with_context(|| super::location(child))?
            };
            ensure!(
                !run.parts
                    .iter()
                    .any(|p| matches!(p, Segment::Text(s) if s.contains('#'))),
                "分色弧形文字中的 # 为固件保留符号"
            );
            runs.push(run);
        }
        Ok(runs)
    }

    fn span(&self, n: Node<'_>, parent: &TextStyle) -> Result<TextRun> {
        ensure!(n.has_tag_name("span"), "arc-text 中仅支持 span");
        self.leaf(n, &[])?;
        let style = self.sheet.resolve(n, parent)?;
        let Paint::Solid(color) = style.text.color else {
            bail!("span 需要固定的 color");
        };
        let s = raw_text(n);
        Ok(TextRun {
            color: Some(color),
            parts: parts(&s)?,
        })
    }

    fn label_value(&self, n: Node<'_>) -> Result<LabelValue> {
        let body = content(n);
        if !n.has_attribute("value") {
            self.leaf(n, &["cells", "hide-missing", "refresh-ms"])?;
            return Ok(LabelValue::Template(parts(&body)?, optional(n, "cells")?));
        }
        keys(
            n,
            &["value", "refresh-ms", "hide-missing", "labels", "period"],
        )?;
        ensure!(body.is_empty(), "value 需要逐帧写入文字，不能混用模板");
        let source = numeric(required(n, "value")?).context("value")?;
        if let Some(labels) = n.attribute("labels") {
            ensure!(!n.has_attribute("period"), "labels 与 period 不能一起使用");
            self.no_children(n)?;
            ensure!(labels == "abbr", "labels 应为 abbr");
            let words = crate::sources::by_code(source)
                .and_then(|field| field.abbreviations)
                .context("该字段没有缩写表，labels=\"abbr\" 适用于 world_city")?;
            return Ok(LabelValue::States(
                source.into(),
                words.iter().map(|s| (*s).to_owned()).collect(),
                FrameMap::Ordinal,
            ));
        }
        let (labels, mapping) = self.states(n, source, &[], |c| {
            let text = content(c);
            ensure!(
                !text.is_empty()
                    && !text.contains(['{', '}'])
                    && !text.chars().any(char::is_control),
                "状态帧需要固定的单行文字"
            );
            Ok(text)
        })?;
        Ok(LabelValue::States(source.into(), labels, mapping))
    }

    pub(super) fn label(
        &self,
        n: Node<'_>,
        parent: Rect,
        style: Style,
        page: &mut Page,
    ) -> Result<Rect> {
        let text = style.text;
        let family = SystemFont::named(&text.family);
        let curved = n.has_tag_name("arc-text");
        let height = if curved {
            parent.height
        } else {
            text.size.into()
        };
        let layout = style.layout.place(parent, (parent.width, height))?;
        let (rect, area) = if curved {
            let margin = if family.is_some() {
                SystemText::arc_margin(text.size)
            } else {
                text.size
            };
            style.dial.curve(layout, margin)?
        } else {
            let (width, height) = layout.size()?;
            (layout, text::Area::Box(width, height))
        };
        let typesetting = Typesetting {
            area,
            align: text.align,
            spacing: text.spacing,
            angle: style.angle,
        };
        let color = text.color.rgba(style.alpha);
        let shade = text.color.shade();
        let hide = flag(n, "hide-missing", false)?;
        if let Some(font) = family {
            ensure!(
                !hide,
                "hide-missing 需要本地字体，请用 @font-face 或 digits"
            );
            ensure!(
                !n.has_attribute("value"),
                "文字状态图集需要 @font-face 本地字体"
            );
            ensure!(!n.has_attribute("cells"), "system 字体不使用 cells");
            let runs = self.text_runs(n, &text)?;
            ensure!(
                shade == Shade::Original,
                "系统字体需要固定的 color，配色文字请用本地字体"
            );
            let label = SystemText {
                font,
                interval_ms: 0,
                rgba: color,
                size: text
                    .size
                    .try_into()
                    .context("系统文字 font-size 应为 12..96px")?,
                align: text.align,
                spacing: text.spacing,
                weight: text.weight,
                overflow: style.overflow,
                area: typesetting
                    .system_area(style.line_gap, style.dial.radial.unwrap_or_default())?,
                runs,
            }
            .checked(self.view.profile)?;
            super::controls::push(n, page, rect, Kind::SystemText(label))?;
            return Ok(layout);
        }
        ensure!(
            text.weight == Weight::Default && style.overflow.is_none() && style.line_gap == 0,
            "font-weight、text-overflow 和 line-gap 只适用于系统字体"
        );
        ensure!(style.dial.radial.is_none(), "radial-align 仅用于系统字体");
        let path = self
            .sheet
            .fonts
            .get(&text.family)
            .with_context(|| format!("字体 {:?} 尚未用 @font-face 定义", text.family))?;
        if !path.rsplit_once('.').is_some_and(|(_, ext)| {
            ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("otf")
        }) {
            bail!("@font-face 需要本地 TTF 或 OTF 文件，收到 {path:?}");
        }
        let font = LocalFont {
            path: self.asset(path)?,
            size: text.size,
            color,
            shade,
        };
        let mut label = match self.label_value(n)? {
            LabelValue::Template(parts, cells) => font.text(page, typesetting, parts, cells),
            LabelValue::States(source, labels, mapping) => {
                font.states(page, typesetting, labels, Some((source, mapping)))
            }
        }
        .with_context(|| format!("字体 {:?}", text.family))?;
        if let Some(ms) = optional(n, "refresh-ms")? {
            label.refresh(ms)?;
        }
        if hide {
            label.hide_missing(page)?;
        }
        for cell in label.cells {
            super::controls::push(
                n,
                page,
                Rect {
                    x: rect.x + f64::from(cell.x),
                    y: rect.y + f64::from(cell.y),
                    ..rect
                },
                cell.kind,
            )?;
        }
        Ok(layout)
    }
}
