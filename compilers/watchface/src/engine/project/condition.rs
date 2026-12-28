//! A condition is a disjunction of conjunctions. Firmware subscribes to
//! the unique sources at the front of the block, then evaluates each term.
use super::{Kind, Widget, parse, source};
use crate::scale::Limit;
use anyhow::{Context, Result, ensure};

pub(in crate::engine) enum Branch {
    When(Vec<u8>),
    Otherwise,
}

impl Branch {
    pub(super) fn parse(expression: &str) -> Result<Self> {
        if expression.trim() == "else" {
            return Ok(Self::Otherwise);
        }
        ensure!(expression.len() <= 1024, "v:when 条件过长");
        let mut sources = Vec::new();
        let mut body = Vec::new();
        let mut terms = 0u32;
        for term in expression.split(" or ") {
            terms += 1;
            let mut comparisons = Vec::new();
            for test in term.split(" and ") {
                let test = test.trim();
                let (pos, _) = test
                    .match_indices(['=', '>', '<'])
                    .next()
                    .context("v:when 需要比较，例如 @battery >= 20")?;
                let src = source(&test[..pos], "v:when")?;
                ensure!(
                    src != [0, 0]
                        && crate::sources::value_type(src) != Some(crate::ValueType::Decimal),
                    "v:when 需要非零的整数数据源"
                );
                if !sources.contains(&src) {
                    sources.push(src);
                }
                let (op, value) = [("==", 0u16), (">=", 2), ("<=", 4), (">", 1), ("<", 3)]
                    .iter()
                    .find_map(|(symbol, code)| {
                        test[pos..].strip_prefix(symbol).map(|value| (*code, value))
                    })
                    .context("v:when 支持 ==、>、>=、<、<=")?;
                let value = parse::<i32>(value.trim(), "v:when 比较值")?;
                comparisons.extend_from_slice(&op.to_le_bytes());
                comparisons.extend_from_slice(&src);
                comparisons.extend_from_slice(&value.to_le_bytes());
            }
            body.extend_from_slice(&1u16.to_le_bytes()); // all comparisons
            body.extend_from_slice(&((comparisons.len() / 8) as u16).to_le_bytes());
            body.extend_from_slice(&0u32.to_le_bytes());
            body.extend_from_slice(&comparisons);
        }
        let mut data = Vec::new();
        data.extend_from_slice(&0u16.to_le_bytes()); // any term
        data.extend_from_slice(&(sources.len() as u16).to_le_bytes());
        data.extend_from_slice(&terms.to_le_bytes());
        for code in sources {
            data.extend_from_slice(&code);
        }
        data.extend_from_slice(&body);
        Ok(Self::When(data))
    }
}

// Switching groups creates fresh controls. A subscription to battery, for
// example, stays at zero until the next notification. Calendar and clock
// fields are available on creation. This restriction only applies to the
// displayed values, never to the condition that selects the branch.
pub(super) fn check_content(children: &[Widget]) -> Result<()> {
    for w in children {
        let check = |[hi, lo]: [u8; 2]| -> Result<()> {
            ensure!(
                matches!(lo, 0x11..=0x13),
                "{} 条件分支切换后 {:02X}{:02X} 可能错误显示为零，请把数值放在 v:choose 外，或用 v:when 选择对应的静态内容。分支内仅支持时间和日期数据",
                w.location,
                hi,
                lo
            );
            Ok(())
        };
        match &w.kind {
            Kind::Group { children, .. } => check_content(children)?,
            Kind::SystemText(label) => label.args.iter().copied().try_for_each(check)?,
            Kind::Atlas { source, .. } | Kind::Digits { source, .. } => check(source.code)?,
            Kind::Pointer { source, scale, .. } | Kind::Progress { source, scale, .. } => {
                check(source.code)?;
                for limit in [scale.0, scale.1] {
                    if let Limit::Source(code) = limit {
                        check(code)?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}
