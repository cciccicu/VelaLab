//! Diagnose unresolved paint, clip and effect references before usvg drops
//! a layer or renders it with the default paint. Reuse its CSS/IRI parsers.
use super::{Node, SVG, href, position};
use anyhow::{Context, Result, ensure};
use simplecss::{DeclarationTokenizer, StyleSheet};
use std::collections::{HashMap, HashSet};
use svgtypes::{FilterValue, FilterValueListParser, FuncIRI, Paint};

fn graphic(tag: &str) -> bool {
    matches!(
        tag,
        "path" | "line" | "rect" | "circle" | "ellipse" | "polygon" | "polyline"
    )
}

fn container(tag: &str) -> bool {
    matches!(tag, "svg" | "symbol" | "g" | "a" | "switch")
}

fn target<'a>(n: Node<'a>, ids: &HashMap<&str, Node<'a>>) -> Result<Node<'a>> {
    let value = href(n).unwrap_or_default();
    let svgtypes::IRI(id) =
        svgtypes::IRI::from_str(value).context("需要本地 href，不支持外部引用")?;
    let target = ids.get(id).copied().context("引用的元素不存在")?;
    let kind = target.tag_name().name();
    let valid = match n.tag_name().name() {
        "use" => graphic(kind) || container(kind) || matches!(kind, "image" | "text" | "use"),
        "textPath" => graphic(kind),
        "linearGradient" | "radialGradient" => matches!(kind, "linearGradient" | "radialGradient"),
        "pattern" | "filter" => n.tag_name().name() == kind,
        _ => true,
    };
    ensure!(
        valid && matches!(target.tag_name().namespace(), None | Some(SVG)),
        "不能引用 SVG {} 的 <{kind}>",
        position(target)
    );
    Ok(target)
}

// Walk links and rendered children, not the XML parent chain. A referenced
// group can contain more uses, but nested defs and symbols aren't instances.
// Use an explicit stack: an otherwise flat file can have a long chain of IDs.
pub(super) fn instances<'a>(root: Node<'a>, ids: &HashMap<&str, Node<'a>>) -> Result<()> {
    let linked = |n: Node<'_>| {
        let tag = n.tag_name().name();
        matches!(n.tag_name().namespace(), None | Some(SVG))
            && (tag == "use" || (!matches!(tag, "a" | "image") && href(n).is_some()))
    };
    let mut done = HashSet::new();
    let mut active = HashSet::new();
    let mut stack = Vec::new();
    for start in root.descendants().filter(|n| n.is_element() && linked(*n)) {
        stack.push((start, false));
        while let Some((n, leaving)) = stack.pop() {
            if leaving {
                active.remove(&n.id());
                done.insert(n.id());
                continue;
            }
            if done.contains(&n.id()) {
                continue;
            }
            let tag = n.tag_name().name();
            ensure!(
                active.insert(n.id()),
                "SVG {} 的 <{tag}> 引用形成循环，检查 {}",
                position(n),
                href(n)
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("#{}", n.attribute("id").unwrap_or_default()))
            );
            stack.push((n, true));
            if linked(n) {
                let dest = target(n, ids).with_context(|| {
                    format!(
                        "SVG {} 的 <{tag}> href={:?}",
                        position(n),
                        href(n).unwrap_or_default()
                    )
                })?;
                stack.push((dest, false));
            }
            if container(tag) {
                for child in n.children().rev().filter(|c| c.is_element()) {
                    let kind = child.tag_name().name();
                    if kind == "use" || (container(kind) && kind != "symbol") {
                        stack.push((child, false));
                    }
                }
            }
        }
    }
    Ok(())
}

pub(super) fn check(n: Node<'_>, ids: &HashMap<&str, Node<'_>>) -> Result<()> {
    let property = |name: &str, value: &str| {
        if !value.contains("url(") {
            return Ok(());
        }
        links(name, value, ids).with_context(|| {
            format!(
                "SVG {} 的 <{}> {name}={value:?}",
                position(n),
                n.tag_name().name()
            )
        })
    };
    for a in n.attributes().filter(|a| a.namespace().is_none()) {
        if a.name() == "style" {
            for d in DeclarationTokenizer::from(a.value()) {
                property(d.name, d.value)?;
            }
        } else {
            property(a.name(), a.value())?;
        }
    }
    if n.has_tag_name("style")
        && let Some(text) = n.text().filter(|s| s.contains("url("))
    {
        for rule in StyleSheet::parse(text).rules {
            for d in rule.declarations {
                property(d.name, d.value)?;
            }
        }
    }
    Ok(())
}

fn links(name: &str, value: &str, ids: &HashMap<&str, Node<'_>>) -> Result<()> {
    let require = |id: &str, kinds: &[&str]| {
        let target = ids.get(id).with_context(|| format!("引用 #{id} 不存在"))?;
        let kind = target.tag_name().name();
        ensure!(
            kinds.contains(&kind),
            "引用 #{id} 指向 <{kind}>，需要 {}",
            kinds.join(" 或 ")
        );
        Ok(())
    };
    const INVALID: &str = "需要本图内的 url(#id)，不支持外部引用";
    match name {
        "fill" | "stroke" => {
            // An explicit fallback is valid even if the paint server is absent.
            if let Paint::FuncIRI(id, None) = Paint::from_str(value).context(INVALID)? {
                require(id, &["linearGradient", "radialGradient", "pattern"])?;
            }
        }
        "filter" => {
            for item in FilterValueListParser::from(value) {
                if let FilterValue::Url(id) = item.context(INVALID)? {
                    require(id, &["filter"])?;
                }
            }
        }
        "clip-path" | "mask" | "marker" | "marker-start" | "marker-mid" | "marker-end" => {
            let FuncIRI(id) = FuncIRI::from_str(value).context(INVALID)?;
            let kind = match name {
                "clip-path" => "clipPath",
                "mask" => "mask",
                _ => "marker",
            };
            require(id, &[kind])?;
        }
        _ => (),
    }
    Ok(())
}
