use super::super::labels::{SystemText, Weight};
use super::{
    controls::{alignment, code, degrees, parameter},
    *,
};
use crate::{
    Profile, ValueType,
    typography::{Area, Overflow, Radial},
};

/// Firmware interprets the format only if the label has arguments.
/// Consume one typed placeholder at a time and reject unrecognized flags.
fn arguments(n: Element<'_>, mut text: &str) -> Result<Vec<[u8; 2]>> {
    ensure!(
        text.len() <= 255 && !text.chars().any(char::is_control),
        "string 最多 255 个 UTF-8 字节，不能包含控制字符"
    );
    let mut args = vec![];
    for child in children(n, "Content") {
        validate(child, &["source"], &[])?;
        ensure!(args.len() < 16, "最多 16 个 Content");
        args.push(code(required(child, "source")?)?);
    }
    if args.is_empty() {
        return Ok(args);
    }
    let mut items = args.iter();
    while let Some((_, tail)) = text.split_once('%') {
        if let Some(rem) = tail.strip_prefix('%') {
            text = rem;
            continue;
        }
        let &id = items.next().context("string 的占位符多于 Content")?;
        let kind =
            crate::sources::value_type(id).context("不能确认 Content 的数据类型，请查 sources")?;
        text = match kind {
            ValueType::Text => tail.strip_prefix('s').context("文字 Content 需要 %s")?,
            ValueType::Decimal => tail
                .strip_prefix(".1f")
                .or_else(|| tail.strip_prefix(".2f"))
                .context("小数 Content 需要 %.1f 或 %.2f")?,
            ValueType::Integer => {
                if let Some(rem) = tail.strip_prefix('d') {
                    rem
                } else {
                    let (width, rem) = tail
                        .strip_prefix('0')
                        .and_then(|s| s.split_once('d'))
                        .context("整数 Content 需要 %d 或 %02d 等格式")?;
                    ensure!(
                        matches!(width.as_bytes(), [b'1'..=b'9'] | b"10"),
                        "整数补零宽度应为 1..10"
                    );
                    rem
                }
            }
        };
    }
    ensure!(items.next().is_none(), "Content 数量多于 string 的占位符");
    Ok(args)
}

pub(super) fn label(n: Element<'_>, profile: &Profile) -> Result<Kind> {
    let arc = match n.attribute("style").unwrap_or("normal") {
        "normal" => false,
        "arc" => true,
        _ => bail!("文字 style 应为 normal 或 arc"),
    };
    let mut fields = vec![
        "name",
        "fontId",
        "fontSize",
        "fontWeight",
        "color",
        "opacity",
        "style",
        "align",
        "letterSpace",
        "longMode",
        "string",
        "renderRule",
        "parameter",
    ];
    if arc {
        fields.extend(["radius", "verticalAlign", "startAngle", "span"]);
    } else {
        fields.extend(["w", "h", "lineSpace", "rotation"]);
    }
    validate(n, &fields, &["Content"])?;
    ensure!(
        n.attribute("fontId").unwrap_or("misans") == "misans",
        "目前已验证的中英文混排系统字体为 misans"
    );
    ensure!(
        n.attribute("renderRule").unwrap_or("alwaysShow") == "alwaysShow" && parameter(n)? == 1000,
        "系统文字目前支持 alwaysShow 和默认刷新间隔"
    );
    let area = if arc {
        Area::Arc {
            radius: num(n, "radius", 0)?,
            start_tenths: degrees(n, "startAngle")?,
            sweep_tenths: degrees(n, "span")?,
            vertical_align: Radial::parse(n.attribute("verticalAlign"))?,
        }
    } else {
        Area::Bounds {
            width: num(n, "w", 0)?,
            height: num(n, "h", 0)?,
            angle_tenths: degrees(n, "rotation")?,
            line_gap: num(n, "lineSpace", 0)?,
        }
    };
    let [_, r, g, b] = rgb(n.attribute("color").unwrap_or("#ffffff"))?.to_be_bytes();
    let opacity = num(n, "opacity", 100u16)?;
    ensure!(opacity <= 100, "opacity 应为 0..100");
    let format = required(n, "string")?;
    let label = SystemText {
        rgba: [r, g, b, ((opacity * 255 + 50) / 100) as u8],
        size: num(n, "fontSize", 0)?,
        align: alignment(n)?,
        area,
        spacing: num(n, "letterSpace", 0)?,
        weight: Weight::parse(n.attribute("fontWeight"))?,
        overflow: n.attribute("longMode").map(Overflow::parse).transpose()?,
        args: arguments(n, format)?,
        format: format.to_owned(),
    };
    Ok(Kind::SystemText(label.checked(profile)?))
}
