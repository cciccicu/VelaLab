//! Formatting syntax shared by the brace-based inputs (FPRJ, watchface.xml)
//! and printf-based inputs (manifest.xml and exported GMF text).
use super::{FieldFormat, Segment};
use crate::ValueType;
use anyhow::{Context, Result, bail, ensure};

pub(super) fn format(kind: ValueType, spec: Option<&str>) -> Result<FieldFormat> {
    use FieldFormat::*;
    Ok(match (kind, spec) {
        (ValueType::Text, None) => Text,
        (ValueType::Integer, None) => Integer,
        (ValueType::Decimal, None | Some("F1")) => Decimal(1),
        (ValueType::Decimal, Some("F2")) => Decimal(2),
        (ValueType::Integer, Some(s)) if s.starts_with('D') => {
            let width = &s[1..];
            ensure!(
                matches!(width.as_bytes(), [b'1'..=b'9'] | b"10"),
                "Format 位数应为 1..10"
            );
            Padded(width.parse()?)
        }
        _ => bail!(
            "此数据源不支持指定的格式 {:?}。D1..D10 用于整数，F1、F2 需要小数数据源，字符串不能指定格式",
            spec.unwrap_or_default()
        ),
    })
}

/// Firmware interprets the format only if the label has arguments.
/// Consume one typed placeholder at a time and reject unrecognized flags.
pub(super) fn printf(mut text: &str, args: Vec<[u8; 2]>) -> Result<Vec<Segment>> {
    if args.is_empty() {
        return Ok(vec![Segment::Text(text.to_owned())]);
    }
    let mut parts = vec![];
    let mut items = args.into_iter();
    let mut literal = String::new();
    while let Some((prefix, tail)) = text.split_once('%') {
        literal.push_str(prefix);
        if let Some(rem) = tail.strip_prefix('%') {
            literal.push('%');
            text = rem;
            continue;
        }
        if !literal.is_empty() {
            parts.push(Segment::Text(std::mem::take(&mut literal)));
        }
        let id = items.next().context("string 的占位符多于 Content")?;
        let kind =
            crate::sources::value_type(id).context("不能确认 Content 的数据类型，请查 sources")?;
        let (spec, rest) = match kind {
            ValueType::Text => (
                FieldFormat::Text,
                tail.strip_prefix('s').context("文字 Content 需要 %s")?,
            ),
            ValueType::Decimal => {
                if let Some(rem) = tail.strip_prefix(".1f") {
                    (FieldFormat::Decimal(1), rem)
                } else {
                    (
                        FieldFormat::Decimal(2),
                        tail.strip_prefix(".2f")
                            .context("小数 Content 需要 %.1f 或 %.2f")?,
                    )
                }
            }
            ValueType::Integer => {
                if let Some(rem) = tail.strip_prefix('d') {
                    (FieldFormat::Integer, rem)
                } else {
                    let (width, rem) = tail
                        .strip_prefix('0')
                        .and_then(|s| s.split_once('d'))
                        .context("整数 Content 需要 %d 或 %02d 等格式")?;
                    ensure!(
                        matches!(width.as_bytes(), [b'1'..=b'9'] | b"10"),
                        "整数补零宽度应为 1..10"
                    );
                    (FieldFormat::Padded(width.parse()?), rem)
                }
            }
        };
        parts.push(Segment::Value(id, spec));
        text = rest;
    }
    literal.push_str(text);
    if !literal.is_empty() {
        parts.push(Segment::Text(literal));
    }
    ensure!(items.next().is_none(), "Content 数量多于 string 的占位符");
    Ok(parts)
}
