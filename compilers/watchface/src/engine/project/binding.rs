//! Common header for live images, number runs, hands and progress.
use super::{THEME_NAMESPACE, parse};
use anyhow::{Result, bail, ensure};
use roxmltree::Node;

#[derive(Clone, Copy, Default)]
pub(in crate::engine) enum Rule {
    #[default]
    Always = 0,
    MatchUnit = 2,
    InRange = 4,
}

#[derive(Clone, Copy, Default)]
pub(in crate::engine) struct Binding {
    pub code: [u8; 2],
    pub rule: Rule,
    pub interval: u16,
}

impl From<[u8; 2]> for Binding {
    fn from(code: [u8; 2]) -> Self {
        Self {
            code,
            ..Self::default()
        }
    }
}

pub(super) fn bit(n: Node<'_, '_>, key: &str, default: bool) -> Result<bool> {
    match n.attribute((THEME_NAMESPACE, key)) {
        None => Ok(default),
        Some("1") => Ok(true),
        Some("0") => Ok(false),
        _ => bail!("v:{key} 应为 0 或 1"),
    }
}

impl Binding {
    pub(super) fn is_temperature(code: [u8; 2]) -> bool {
        matches!(
            code,
            [0x20 | 0xd0, 0x31] | [0x18 | 0x20 | 0x68 | 0x70, 0x32 | 0x33]
        )
    }

    pub(super) fn project(n: Node<'_, '_>, code: [u8; 2]) -> Result<Self> {
        let interval = n
            .attribute((THEME_NAMESPACE, "refresh-ms"))
            .map(|s| parse(s, "v:refresh-ms"))
            .transpose()?;
        let rule = if bit(n, "match-unit", false)? {
            Rule::MatchUnit
        } else {
            Rule::Always
        };
        Self::new(code, rule, interval)
    }

    pub(super) fn new(code: [u8; 2], rule: Rule, interval: Option<u16>) -> Result<Self> {
        if matches!(rule, Rule::MatchUnit) {
            ensure!(
                Self::is_temperature(code),
                "按单位隐藏仅适用于摄氏或华氏的当前气温及日最高、最低气温"
            );
        }
        ensure!(
            interval.is_none_or(|ms| (30..=1000).contains(&ms)),
            "刷新间隔应为 30..1000 毫秒"
        );
        Ok(Self {
            code,
            rule,
            interval: interval.unwrap_or(0),
        })
    }
}
