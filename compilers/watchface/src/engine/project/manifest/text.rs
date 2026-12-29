use super::{
    controls::{alignment, code, degrees},
    *,
};
use crate::engine::model::{Segment, SystemFont, SystemText, TextRun, Weight};
use crate::{
    Profile,
    typography::{Area, Overflow, Radial},
};

fn segments(n: Element<'_>, text: &str) -> Result<Vec<Segment>> {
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
    super::super::fields::printf(text, args)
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
    let font = match n.attribute("fontId").unwrap_or("misans") {
        "misanslatin" => SystemFont::MiSansLatin,
        "misansw" => SystemFont::MiSansW,
        "misanstc" => SystemFont::MiSansTc,
        "misans" => SystemFont::Mixed,
        "notosans" => SystemFont::NotoSans,
        id => SystemFont::read(parse(id, "fontId")?)?,
    };
    ensure!(
        n.attribute("renderRule").unwrap_or("alwaysShow") == "alwaysShow",
        "系统文字目前支持 alwaysShow"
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
        font,
        interval_ms: num(n, "parameter", 0)?,
        rgba: [r, g, b, ((opacity * 255 + 50) / 100) as u8],
        size: num(n, "fontSize", 0)?,
        align: alignment(n)?,
        area,
        spacing: num(n, "letterSpace", 0)?,
        weight: Weight::parse(n.attribute("fontWeight"))?,
        overflow: n.attribute("longMode").map(Overflow::parse).transpose()?,
        runs: vec![TextRun::plain(segments(n, format)?)],
    };
    Ok(Kind::SystemText(label.checked(profile)?))
}
