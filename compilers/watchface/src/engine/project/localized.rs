use super::THEME_NAMESPACE;
use crate::locales::LANGUAGES;
use anyhow::{Result, ensure};
use roxmltree::Node;

pub(super) fn allowed(n: Node<'_, '_>, key: &str) -> bool {
    (n.has_tag_name("FaceProject")
        || (n.has_tag_name("Widget")
            && n.attribute("Shape") == Some("34")
            && n.has_attribute((THEME_NAMESPACE, "thumbnail"))))
        && key
            .strip_prefix("lang-")
            .is_some_and(|code| code == "pt" || LANGUAGES[1..].contains(&code))
}

pub(super) fn specified(n: Node<'_, '_>) -> bool {
    n.attributes()
        .any(|a| a.namespace() == Some(THEME_NAMESPACE) && a.name().starts_with("lang-"))
}

/// Each set bit contributes a byte length, then the UTF-8 strings follow
/// without terminators or padding. Emit them in slot order, independent
/// of XML attribute order.
pub(super) fn encode(n: Node<'_, '_>, default: &str, limit: usize) -> Result<Option<Vec<u8>>> {
    if !specified(n) {
        return Ok(None);
    }
    ensure!(
        !default.trim().is_empty(),
        "多语言标题或选项缺少默认 Title 或 Name"
    );
    block(
        |language| {
            if language == "en" {
                Some(default)
            } else {
                n.attribute((THEME_NAMESPACE, format!("lang-{language}").as_str()))
                    .or_else(|| match language {
                        "pt-br" | "pt-pt" => n.attribute((THEME_NAMESPACE, "lang-pt")),
                        _ => None,
                    })
            }
        },
        limit,
    )
    .map(Some)
}

pub(super) fn block<'a>(
    mut value: impl FnMut(&str) -> Option<&'a str>,
    limit: usize,
) -> Result<Vec<u8>> {
    let mut strings = vec![];
    let mut mask = 0u32;
    for (bit, code) in LANGUAGES.iter().enumerate() {
        if let Some(text) = value(code) {
            ensure!(
                !text.trim().is_empty() && text.len() <= limit,
                "v:lang-{code} 需要 1..{limit} 个 UTF-8 字节"
            );
            strings.push(text);
            mask |= 1 << bit;
        }
    }
    let mut out = u64::from(mask).to_le_bytes().to_vec();
    for text in &strings {
        out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    }
    for text in strings {
        out.extend_from_slice(text.as_bytes());
    }
    Ok(out)
}
