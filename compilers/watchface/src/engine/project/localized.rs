//! The EasyFace extension and watchface.xml use the same translated
//! names, in their own attribute namespaces.
use super::Translations;
use crate::locales::LANGUAGES;
use anyhow::{Result, ensure};
use roxmltree::Node;

pub(super) fn locale(key: &str) -> bool {
    key.strip_prefix("lang-")
        .is_some_and(|code| code == "pt" || LANGUAGES[1..].contains(&code))
}

pub(super) fn attributes(
    n: Node<'_, '_>,
    namespace: Option<&str>,
    default: &str,
    limit: usize,
) -> Result<Option<Translations>> {
    let attr = |key: &str| {
        n.attributes()
            .find(|a| a.namespace() == namespace && a.name() == key)
            .map(|a| a.value())
    };
    if !n
        .attributes()
        .any(|a| a.namespace() == namespace && locale(a.name()))
    {
        return Ok(None);
    }
    ensure!(!default.trim().is_empty(), "多语言标题或选项缺少默认名称");
    Translations::collect(
        |code| match code {
            "en" => Some(default),
            "pt-br" | "pt-pt" => attr(&format!("lang-{code}")).or_else(|| attr("lang-pt")),
            _ => attr(&format!("lang-{code}")),
        },
        limit,
    )
    .map(Some)
}
