use super::super::localized::{attributes, locale};
use super::{THEME_NAMESPACE, Translations};
use anyhow::Result;
use roxmltree::Node;
pub(super) fn allowed(n: Node<'_, '_>, key: &str) -> bool {
    (n.has_tag_name("FaceProject")
        || (n.has_tag_name("Widget")
            && n.attribute("Shape") == Some("34")
            && n.has_attribute((THEME_NAMESPACE, "thumbnail"))))
        && locale(key)
}

pub(super) fn specified(n: Node<'_, '_>) -> bool {
    n.attributes()
        .any(|a| a.namespace() == Some(THEME_NAMESPACE) && a.name().starts_with("lang-"))
}

pub(super) fn read(n: Node<'_, '_>, default: &str, limit: usize) -> Result<Option<Translations>> {
    attributes(n, Some(THEME_NAMESPACE), default, limit)
}
