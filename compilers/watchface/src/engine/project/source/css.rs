//! Stylesheet blocks and inline lists share the same declaration parser.
//! Index selectors in source order. Apply matching rules from the lowest
//! specificity to the highest; a later declaration only replaces its key.
use super::{
    Node, TargetCapabilities,
    length::Viewport,
    media,
    style::{Property, Style, TextStyle, name},
};
use anyhow::{Context, Result, bail, ensure};
use indexmap::IndexMap;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Sheet {
    viewport: Viewport,
    pub per_page: bool,
    pub fonts: IndexMap<String, String>,
    selectors: HashMap<String, Vec<usize>>,
    rules: Vec<Vec<Property>>,
}

pub(super) fn identifier(s: &str) -> Result<()> {
    ensure!(
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')),
        "id 或 class 名 {s:?} 无效"
    );
    Ok(())
}

impl Sheet {
    pub fn new(view: &TargetCapabilities) -> Self {
        Self {
            viewport: Viewport(view.profile.canvas),
            ..Self::default()
        }
    }
    pub fn parse(
        node: Node<'_>,
        view: &TargetCapabilities,
        page: media::Scope<'_>,
    ) -> Result<Self> {
        let mut sheet = Self::new(view);
        let css = node
            .children()
            .filter(|c| c.is_text())
            .filter_map(|c| c.text())
            .collect::<String>();
        let mut parser = Cursor::new(&css);
        parser
            .rules(&mut sheet, view, page, true, 0)
            .with_context(|| {
                let mut texts = node.children().filter(|c| c.is_text()).map(|c| c.range());
                let mut range = texts.next().unwrap_or_else(|| node.range());
                if let Some(last) = texts.next_back() {
                    range.end = last.end;
                }
                let pos = parser.position(node, range);
                format!("VWF <style> 行 {} 列 {}", pos.row, pos.col)
            })?;
        Ok(sheet)
    }

    fn add(&mut self, selectors: &str, props: Vec<Property>) -> Result<()> {
        let index = self.rules.len();
        for selector in selectors.split(',').map(str::trim) {
            if let Some(id) = selector.strip_prefix(['#', '.']) {
                identifier(id)?;
            } else {
                ensure!(
                    super::Tag::parse(selector).is_some(),
                    "未知标签选择器 {selector:?}，请用单个标签、.class 或 #id"
                );
            }
            self.selectors
                .entry(selector.to_owned())
                .or_default()
                .push(index);
        }
        self.rules.push(props);
        Ok(())
    }

    pub fn resolve(&self, n: Node<'_>, parent: &TextStyle) -> Result<Style> {
        let tag = n.tag_name().name();
        let mut style = Style::inherit(parent);
        let mut apply = |i: usize| -> Result<()> {
            for prop in &self.rules[i] {
                prop.apply(&mut style, tag)?;
            }
            Ok(())
        };
        let matches = |s: &str| self.selectors.get(s).into_iter().flatten().copied();
        for i in matches(tag) {
            apply(i)?;
        }
        if let Some(class) = n.attribute("class") {
            let mut indices = Vec::new();
            for word in class.split_whitespace() {
                identifier(word)?;
                indices.extend(matches(&format!(".{word}")));
            }
            indices.sort_unstable();
            indices.dedup();
            for i in indices {
                apply(i)?;
            }
        }
        if let Some(id) = n.attribute("id") {
            for i in matches(&format!("#{id}")) {
                apply(i)?;
            }
        }
        if let Some(attr) = n.attribute_node("style") {
            let mut parser = Cursor::new(attr.value());
            let props = parser.properties(false, self.viewport).with_context(|| {
                let pos = parser.position(n, attr.range_value());
                format!("行内 style 行 {} 列 {}", pos.row, pos.col)
            })?;
            for prop in props {
                prop.apply(&mut style, tag)?;
            }
        }
        Ok(style)
    }
}

struct Cursor<'a> {
    input: &'a str,
    pos: usize,
    mark: usize,
}

impl<'a> Cursor<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            input,
            pos: 0,
            mark: 0,
        }
    }
    // XML expands entities and normalizes line endings. A byte offset in the
    // decoded CSS can fall inside a UTF-8 character in the original document.
    fn position(&self, n: Node<'_>, range: std::ops::Range<usize>) -> roxmltree::TextPos {
        let doc = n.document();
        let raw = &doc.input_text()[range.clone()];
        let (before, after) = self.input.split_at(self.mark);
        let offset = if raw.starts_with(before) {
            self.mark
        } else if let Some(prefix) = raw.strip_suffix(after) {
            prefix.len()
        } else {
            // Handle CRLF on both sides of the error. Fall back to the
            // source line when XML markup also changed the column.
            let line = before.matches('\n').count();
            let start: usize = raw.split_inclusive('\n').take(line).map(str::len).sum();
            let text = raw[start..].split(['\r', '\n']).next().unwrap_or_default();
            let key = after
                .split([':', '{', ';', '\n'])
                .next()
                .unwrap_or_default();
            start + text.find(key).unwrap_or(0)
        };
        doc.text_pos_at(range.start + offset)
    }

    fn rest(&self) -> &'a str {
        &self.input[self.pos..]
    }

    fn skip(&mut self) -> Result<()> {
        loop {
            self.pos += self.rest().len() - self.rest().trim_start().len();
            let Some(after) = self.rest().strip_prefix("/*") else {
                return Ok(());
            };
            self.pos += 4 + after.find("*/").context("CSS 注释缺少 */")?;
        }
    }

    /// A quoted path can contain spaces, semicolons and parentheses.
    /// Consume until a delimiter outside strings and parentheses.
    fn take(&mut self, stops: &str) -> Result<(String, Option<char>)> {
        let mut value = String::new();
        let mut quote = None;
        let mut nesting = 0usize;
        while let Some(c) = self.rest().chars().next() {
            if quote.is_none() && self.rest().starts_with("/*") {
                self.skip()?;
                value.push(' ');
                continue;
            }
            self.pos += c.len_utf8();
            if let Some(end) = quote {
                if c == end {
                    quote = None;
                }
            } else if nesting == 0 && stops.contains(c) {
                return Ok((value.trim().to_owned(), Some(c)));
            } else {
                match c {
                    '\'' | '"' => quote = Some(c),
                    '(' => nesting += 1,
                    ')' => nesting = nesting.checked_sub(1).context("CSS 多余的右括号")?,
                    '{' | '}' => bail!("意外的 CSS 花括号"),
                    _ => {}
                }
            }
            value.push(c);
        }
        ensure!(quote.is_none() && nesting == 0, "CSS 引号或括号未闭合");
        Ok((value.trim().to_owned(), None))
    }

    fn declarations(
        &mut self,
        block: bool,
        mut read: impl FnMut(&str, &str) -> Result<()>,
    ) -> Result<()> {
        loop {
            self.mark = self.pos;
            self.skip()?;
            self.mark = self.pos;
            if self.rest().is_empty() {
                ensure!(!block, "CSS 声明缺少右花括号");
                return Ok(());
            }
            if block && self.rest().starts_with('}') {
                self.pos += 1;
                return Ok(());
            }
            let (key, delim) = self.take(":;}")?;
            if key.is_empty() && delim == Some(';') {
                continue;
            }
            ensure!(
                delim == Some(':') && !key.is_empty(),
                "样式属性 {key:?} 缺少名称或冒号"
            );
            let (value, delim) = self.take(";}")?;
            ensure!(!value.is_empty(), "样式属性 {key:?} 缺少值");
            read(&key, &value).with_context(|| format!("样式 {key} = {value:?}"))?;
            if delim == Some('}') {
                ensure!(block, "行内 style 有多余的右花括号");
                return Ok(());
            }
        }
    }

    fn properties(&mut self, block: bool, viewport: Viewport) -> Result<Vec<Property>> {
        let mut result = Vec::new();
        self.declarations(block, |key, value| {
            result.push(Property::parse(key, value, viewport)?);
            Ok(())
        })?;
        Ok(result)
    }

    fn font(&mut self, sheet: &mut Sheet, active: bool) -> Result<()> {
        let (mut family, mut src) = (None, None);
        self.declarations(true, |key, value| {
            match key {
                "font-family" => {
                    let f = name(value)?;
                    ensure!(
                        !matches!(f, "system" | "system-digits")
                            && family.replace(f.to_owned()).is_none(),
                        "@font-face 字体名重复或为系统保留名 {f}"
                    );
                }
                "src" => {
                    let path = value
                        .strip_prefix("url(")
                        .and_then(|s| s.strip_suffix(')'))
                        .context("字体 src 需要 url(\"相对路径\")")?;
                    ensure!(
                        src.replace(name(path.trim())?.to_owned()).is_none(),
                        "字体 src 重复"
                    );
                }
                _ => bail!("未知 @font-face 属性 {key:?}"),
            }
            Ok(())
        })?;
        let family = family.context("@font-face 缺少 font-family")?;
        let src = src.context("@font-face 缺少 src")?;
        if active {
            ensure!(
                !sheet.fonts.contains_key(&family),
                "@font-face 重复定义 {family:?}"
            );
            sheet.fonts.insert(family, src);
        }
        Ok(())
    }

    fn rules(
        &mut self,
        sheet: &mut Sheet,
        view: &TargetCapabilities,
        page: media::Scope<'_>,
        active: bool,
        depth: u8,
    ) -> Result<()> {
        ensure!(depth <= 32, "@media 嵌套超过 32 层");
        loop {
            self.mark = self.pos;
            self.skip()?;
            self.mark = self.pos;
            if self.rest().is_empty() {
                ensure!(depth == 0, "@media 缺少右花括号");
                return Ok(());
            }
            if self.rest().starts_with('}') {
                ensure!(depth != 0, "样式表多余的右花括号");
                self.pos += 1;
                return Ok(());
            }
            let (selector, open) = self.take("{")?;
            ensure!(
                open.is_some() && !selector.is_empty(),
                "CSS 需要选择器和声明块"
            );
            if selector == "@font-face" {
                self.font(sheet, active)?;
            } else if let Some(expr) = selector.strip_prefix("@media") {
                let matched = media::evaluate(view, Some(page), expr)
                    .with_context(|| format!("@media{expr}"))?;
                sheet.per_page |= matched.per_page;
                self.rules(sheet, view, page, active && matched.active, depth + 1)?;
            } else {
                ensure!(!selector.starts_with('@'), "未知 CSS 指令 {selector:?}");
                let pos = self.mark;
                let props = self.properties(true, sheet.viewport)?;
                self.mark = pos;
                if active {
                    sheet.add(&selector, props)?;
                }
            }
        }
    }
}
