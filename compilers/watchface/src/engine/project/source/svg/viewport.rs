//! Project an entire SVG or a single symbol into a rounded VWF layout box.
use super::{Node, SVG, attr, index, position, validate};
use anyhow::{Context, Result, bail, ensure};
use std::borrow::Cow;

// For drawings without a viewBox, use the original pixel dimensions as
// user units. A percentage is relative to the containing VWF viewport.
fn extent(root: Node<'_>, key: &str, viewport: u16) -> Result<f64> {
    use svgtypes::LengthUnit::*;
    let Some(raw) = attr(root, key) else {
        return Ok(viewport.into());
    };
    let length = raw
        .trim()
        .parse::<svgtypes::Length>()
        .with_context(|| format!("SVG {key}={raw:?} 无效"))?;
    let pixels = length.number
        * match length.unit {
            None | Px => 1.,
            Percent => f64::from(viewport) / 100.,
            In => 96.,
            Cm => 96. / 2.54,
            Mm => 96. / 25.4,
            Pt => 96. / 72.,
            Pc => 16.,
            _ => bail!("SVG {key}={raw:?} 需要 viewBox 或明确的像素尺寸"),
        };
    ensure!(pixels.is_finite() && pixels > 0., "SVG {key} 应为正数");
    Ok(pixels)
}

fn qualified(root: Node<'_>, local: &str) -> String {
    root.tag_name()
        .namespace()
        .and_then(|uri| root.lookup_prefix(uri))
        .map_or_else(|| local.to_owned(), |prefix| format!("{prefix}:{local}"))
}

// Preserve inherited bindings, including xmlns:xlink on <watchface>.
fn namespaces(xml: &mut String, root: Node<'_>) {
    for ns in root.namespaces() {
        xml.push_str(" xmlns");
        if let Some(prefix) = ns.name() {
            xml.push(':');
            xml.push_str(prefix);
        }
        xml.push_str("=\"");
        xml.push_str(
            &ns.uri()
                .replace('&', "&amp;")
                .replace('"', "&quot;")
                .replace('<', "&lt;"),
        );
        xml.push('"');
    }
}

// A <use> instance loses IDs inside the symbol in usvg. Instead make the
// symbol the document viewport, preserving every nested transform and ID.
// The rest of the sheet remains available for styles, paints and <use>,
// without drawing its other content or duplicating the selected subtree.
fn definitions(xml: &mut String, sheet: Node<'_>, symbol: Node<'_>) {
    let input = sheet.document().input_text();
    let name = qualified(sheet, "defs");
    xml.push_str(&format!("<{name}"));
    namespaces(xml, sheet);
    if sheet.default_namespace().is_none() && symbol.default_namespace().is_some() {
        xml.push_str(" xmlns=\"\"");
    }
    xml.push('>');
    // The selected descendant guarantees the sheet has a first and last child.
    xml.push_str(&input[sheet.first_child().unwrap().range().start..symbol.range().start]);
    xml.push_str(&input[symbol.range().end..sheet.last_child().unwrap().range().end]);
    xml.push_str(&format!("</{name}>"));
}

pub(super) struct Document {
    xml: String,
    fallback: Option<usize>,
}

impl Document {
    /// Supply an inherited color at the selected root only. Local color
    /// attributes, inline styles and rules in the sheet still win.
    pub fn colored(&self, color: Option<u32>) -> Cow<'_, str> {
        if let (Some(at), Some(rgb)) = (self.fallback, color) {
            let (start, end) = self.xml.split_at(at);
            format!(r##"{start} color="#{rgb:06x}"{end}"##).into()
        } else {
            (&self.xml[..]).into()
        }
    }
}

pub(super) fn document(
    sheet: Node<'_>,
    size: (u16, u16),
    symbol: Option<&str>,
) -> Result<Document> {
    let ids = index(sheet)?;
    let Some(href) = symbol else {
        validate(sheet, &ids)?;
        return viewport(sheet, sheet, size);
    };
    let id = href
        .strip_prefix('#')
        .filter(|id| !id.is_empty())
        .with_context(|| format!("symbol={href:?} 需要本图内的 #id"))?;
    let root = ids
        .get(id)
        .copied()
        .with_context(|| format!("找不到 SVG symbol={href:?}"))?;
    ensure!(
        root.has_tag_name("symbol") && matches!(root.tag_name().namespace(), None | Some(SVG)),
        "SVG {} 的 {href:?} 是 <{}>，需要 <symbol>",
        position(root),
        root.tag_name().name()
    );
    validate(sheet, &ids)
        .and_then(|()| viewport(sheet, root, size))
        .with_context(|| format!("SVG {} 的 symbol={href:?}", position(root)))
}

fn viewport(sheet: Node<'_>, root: Node<'_>, (w, h): (u16, u16)) -> Result<Document> {
    let input = root.document().input_text();
    let name = qualified(root, "svg");
    let mut xml = format!("<{name} width=\"{w}\" height=\"{h}\"");
    let fallback = attr(root, "color").is_none().then_some(xml.len());
    namespaces(&mut xml, root);
    for a in root.attributes() {
        if a.namespace().is_none() && matches!(a.name(), "width" | "height") {
            continue;
        }
        xml.push(' ');
        xml.push_str(&input[a.range()]);
    }
    if attr(root, "viewBox").is_none() {
        let width = extent(root, "width", w)?;
        let height = extent(root, "height", h)?;
        xml.push_str(&format!(" viewBox=\"0 0 {width} {height}\""));
    }
    xml.push('>');
    if let (Some(first), Some(last)) = (root.first_child(), root.last_child()) {
        xml.push_str(&input[first.range().start..last.range().end]);
    }
    if root != sheet {
        definitions(&mut xml, sheet, root);
    }
    xml.push_str(&format!("</{name}>"));
    Ok(Document { xml, fallback })
}
