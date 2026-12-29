use super::{THEME_NAMESPACE, parse};
use crate::engine::model::{Binding, Rule};
use anyhow::{Result, bail};
use roxmltree::Node;

pub(super) fn bit(n: Node<'_, '_>, key: &str, default: bool) -> Result<bool> {
    match n.attribute((THEME_NAMESPACE, key)) {
        None => Ok(default),
        Some("1") => Ok(true),
        Some("0") => Ok(false),
        _ => bail!("v:{key} 应为 0 或 1"),
    }
}

pub(super) fn interval(n: Node<'_, '_>) -> Result<Option<u16>> {
    n.attribute((THEME_NAMESPACE, "refresh-ms"))
        .map(|s| parse(s, "v:refresh-ms"))
        .transpose()
}

impl Binding {
    pub(super) fn project(n: Node<'_, '_>, code: [u8; 2]) -> Result<Self> {
        let rule = if bit(n, "match-unit", false)? {
            Rule::MatchUnit
        } else {
            Rule::Always
        };
        Self::new(code, rule, interval(n)?)
    }
}
