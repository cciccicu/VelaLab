//! Motion uses native controls whenever the firmware can express the range.
//! Prepainted variants share the same range and sampling rules.
use super::{
    ArcMarker, Binding, Geometry, Kind, LineMarker, Page, Pointer, Progress, Rule, THEME_NAMESPACE,
    brackets, image_ref, num, parse, required, source,
};
use crate::{
    engine::generated::{Sampling, progress},
    scale::{Limit, Scale},
};
use anyhow::{Context, Result, ensure};
use roxmltree::Node;

fn render(n: Node<'_, '_>) -> Result<Option<&'static str>> {
    match n.attribute((THEME_NAMESPACE, "render")) {
        None => Ok(None),
        Some("native") => Ok(Some("native")),
        Some("frames") => Ok(Some("frames")),
        _ => anyhow::bail!("v:render 仅支持 native 或 frames"),
    }
}

fn limits(n: Node<'_, '_>) -> Result<(Scale, u32)> {
    let read = |key: &str, source_key: &str, default: Option<i32>| -> Result<Limit> {
        let src = source(n.attribute(source_key).unwrap_or("0"), source_key)?;
        let value = n.attribute(key).map(|v| Limit::parse(v, key)).transpose()?;
        if src != [0, 0] {
            Ok(Limit::Source(src))
        } else {
            Ok(value
                .or_else(|| default.map(Limit::integer))
                .with_context(|| format!("缺少 {key} 或 {source_key}"))?)
        }
    };
    let low = read("Range_Min", "Range_Min_Src", Some(0))?;
    let high = read("Range_Max", "Range_Max_Src", None)?;
    if let (Limit::Value(a), Limit::Value(b)) = (low, high) {
        ensure!(b > a, "Range_Max 必须大于 Range_Min");
    }
    let step = num(n, "Range_Step", 0u32)?
        .max(num(n, "Range_MinStep", 0u32)?)
        .max(1);
    Ok((Scale(low, high), step))
}

pub(super) fn hands(
    n: Node<'_, '_>,
    name: &str,
    (x, y): (i16, i16),
    (w, h): (u16, u16),
) -> Result<Vec<(i16, i16, Kind)>> {
    for key in ["HourHandCorrection_En", "MinuteHandCorrection_En"] {
        ensure!(num(n, key, 0u8)? <= 1, "{key} 仅支持 0 或 1");
    }
    let ms = match name.split_once("_smooth") {
        None => 1000,
        Some((_, "")) => 30,
        Some((_, s)) => parse::<u16>(brackets(s)?, "_smooth")?.clamp(16, 1000),
    };
    let mut parts = vec![];
    if let Some(name) = n
        .attribute("Background_ImageName")
        .filter(|name| !name.is_empty())
    {
        let pivot = (
            num(n, "BgImage_rotate_xc", i16::try_from(w / 2)?)?,
            num(n, "BgImage_rotate_yc", i16::try_from(h / 2)?)?,
        );
        parts.push((
            pivot,
            Kind::Static {
                file: image_ref(name)?,
                button: None,
            },
        ));
    }
    let backgrounds = parts.len();
    for (field, stem, source) in [
        ("HourHand_ImageName", "Hour", 0x08),
        ("MinuteHand_Image", "Minute", 0x10),
        ("SecondHand_Image", "Second", 0x18),
    ] {
        let pivot = (
            num(n, &format!("{stem}Image_rotate_xc"), 0i16)?,
            num(n, &format!("{stem}Image_rotate_yc"), 0i16)?,
        );
        if let Some(file) = n.attribute(field).filter(|v| !v.is_empty()) {
            let file = image_ref(file)?;
            let interval = if source == 0x18 { ms } else { 1000 };
            parts.push((
                pivot,
                Kind::Pointer(Pointer::clock(
                    file,
                    Binding::new([source, 0x11], Rule::Always, Some(interval))?,
                    pivot,
                )?),
            ));
        }
    }
    ensure!(parts.len() > backgrounds, "指针至少需要一张表针图");
    // Element coordinates locate the top left of the hand bitmap. The
    // firmware rotates around its local pivot even for a lone second hand.
    parts
        .into_iter()
        .map(|(pivot, kind)| {
            let (left, top) = Pointer::placed((x, y), ((w / 2) as i16, (h / 2) as i16), pivot)?;
            Ok((left, top, kind))
        })
        .collect()
}

pub(super) fn progress(
    n: Node<'_, '_>,
    line: bool,
    page: &mut Page,
    size: (u16, u16),
) -> Result<Kind> {
    let foreground = image_ref(required(n, "Foreground_ImageName")?)?;
    let background = n
        .attribute("Background_ImageName")
        .filter(|v| !v.is_empty())
        .map(image_ref)
        .transpose()?;
    let src = source(required(n, "Range_Val_Src")?, "Range_Val_Src")?;
    let (scale, step) = limits(n)?;
    let origin = (num(n, "Rotate_xc", 0i16)?, num(n, "Rotate_yc", 0i16)?);
    let a: i16 = parse(required(n, "StartAngle")?, "StartAngle")?;
    let b: i16 = parse(required(n, "EndAngle")?, "EndAngle")?;
    let thickness: u16 = parse(required(n, "Line_Width")?, "Line_Width")?;
    ensure!(thickness > 0, "Line_Width 必须大于 0");
    let cap = num(n, "Butt_cap_ending_style_En", 0u8)?;
    ensure!(cap <= 1, "Butt_cap_ending_style_En 应为 0 或 1");
    let marker = n
        .attribute((THEME_NAMESPACE, "marker"))
        .map(image_ref)
        .transpose()?;
    let distance = n.attribute((THEME_NAMESPACE, "marker-radius"));
    let offset = n.attribute((THEME_NAMESPACE, "marker-offset"));
    ensure!(
        distance.is_none() || marker.is_some() && !line,
        "v:marker-radius 需要圆弧上的 v:marker"
    );
    ensure!(
        offset.is_none() || marker.is_some() && line,
        "v:marker-offset 需要直线上的 v:marker"
    );
    // EasyFace reuses StartAngle/EndAngle for the line endpoint.
    // Resolve that convention here, before any measurement or rendering.
    let geometry = if line {
        let end = (a, b);
        ensure!(origin != end, "进度线起点与终点重合");
        let (x, y) = offset
            .unwrap_or("0,0")
            .split_once(',')
            .context("v:marker-offset 应为 X,Y")?;
        let offset = (
            parse(x, "v:marker-offset X")?,
            parse(y, "v:marker-offset Y")?,
        );
        Geometry::Line {
            start: origin,
            end,
            marker: marker.map(|image| LineMarker { image, offset }),
        }
    } else {
        let radius = num(n, "Radius", 0u16)?;
        ensure!(radius > 0, "圆弧 Radius 必须大于 0");
        let sweep = i32::from(b) - i32::from(a);
        ensure!(
            (1..=360).contains(&sweep.abs()),
            "圆弧角度差应为 1 至 360 度"
        );
        let marker_radius = distance
            .map(|s| parse(s, "v:marker-radius"))
            .transpose()?
            .unwrap_or(radius);
        Geometry::Arc {
            center: origin,
            radius,
            start_tenths: a.checked_mul(10).context("StartAngle 过大")?,
            sweep_tenths: (sweep * 10) as i16,
            marker: marker.map(|image| ArcMarker {
                image,
                radius: marker_radius,
            }),
        }
    };
    let path = Progress {
        source: Binding::project(n, src)?,
        foreground,
        background,
        scale,
        geometry,
        thickness,
        round: cap == 0,
    };
    let method = render(n)?;
    if method == Some("frames") || step > 1 {
        ensure!(
            method != Some("native"),
            "非连续采样需要使用 v:render=\"frames\""
        );
        ensure!(
            !n.has_attribute((THEME_NAMESPACE, "match-unit")),
            "按单位隐藏需要使用原生进度控件"
        );
        progress::atlas(size, path, page, Sampling::new(step))?.into_atlas()
    } else {
        Ok(Kind::Progress(path))
    }
}

pub(super) fn gauge(
    n: Node<'_, '_>,
    page: &mut Page,
    size: (u16, u16),
    (x, y): (i16, i16),
) -> Result<(i16, i16, Kind)> {
    ensure!(size.0 > 0 && size.1 > 0, "仪表盘需要 Width 和 Height");
    let (scale, step) = limits(n)?;
    let start = parse::<i16>(required(n, "StartAngle")?, "StartAngle")?;
    let end = parse::<i16>(required(n, "EndAngle")?, "EndAngle")?;
    ensure!(
        (1..=360).contains(&start.abs_diff(end)),
        "仪表盘角度差应为 1..360 度"
    );
    let quality = num(n, "Render_Height_Quality_En", 0u8)?;
    ensure!(quality <= 1, "Render_Height_Quality_En 应为 0 或 1");
    let origin = (
        parse::<i16>(required(n, "Origo_x")?, "Origo_x")?,
        parse::<i16>(required(n, "Origo_y")?, "Origo_y")?,
    );
    let pivot = (
        num(n, "Pointer_Rotate_xc", 0i16)?,
        num(n, "Pointer_Rotate_yc", 0i16)?,
    );
    let source = source(required(n, "Range_Val_Src")?, "Range_Val_Src")?;
    let file = image_ref(required(n, "Pointer_Bitmap")?)?;
    let hide_outside = match n.attribute((THEME_NAMESPACE, "outside")) {
        None | Some("clamp") => false,
        Some("hide") => true,
        _ => anyhow::bail!("v:outside 仅支持 clamp 或 hide"),
    };
    let method = render(n)?;
    let frames = method == Some("frames") || step > 1 || quality == 1;
    ensure!(
        !frames || method != Some("native"),
        "原生指针需要步长 1 和 Render_Height_Quality_En=0，预绘请用 v:render=\"frames\""
    );
    let mut binding = Binding::project(n, source)?;
    if hide_outside {
        binding.rule = Rule::InRange;
    }
    let hand = Pointer {
        file,
        source: binding,
        pivot,
        scale,
        start_tenths: (start % 360) * 10,
        sweep_tenths: (end - start) * 10,
    };
    if frames {
        return Ok((
            x,
            y,
            hand.sampled(page, size, origin, Sampling::new(step), quality == 1)?
                .into_atlas()?,
        ));
    }
    let (left, top) = Pointer::placed((x, y), origin, pivot)?;
    Ok((left, top, Kind::Pointer(hand.checked()?)))
}

use super::Rotation;

impl Rotation {
    pub(super) fn atlas(n: Node<'_, '_>, tenths: i16, source: [u8; 2]) -> Result<Option<Self>> {
        let anchor = n.attribute((THEME_NAMESPACE, "pivot"));
        if tenths == 0 {
            ensure!(anchor.is_none(), "v:pivot 需要非零的 _angle");
            return Ok(None);
        }
        ensure!(
            tenths % 10 == 0,
            "图集只支持整数度，例如 _angle[450] 表示顺时针 45 度"
        );
        ensure!(
            source != [0, 0],
            "数据源为 0 时固件不会应用图集旋转，请检查 Index_Src"
        );
        let pivot = match anchor {
            None | Some("center") => None,
            Some(value) => {
                let (x, y) = value
                    .split_once(',')
                    .context("v:pivot 应为 center 或图片内的 X,Y")?;
                Some((parse(x, "v:pivot X")?, parse(y, "v:pivot Y")?))
            }
        };
        Ok(Some(Self {
            degrees: tenths / 10,
            pivot,
        }))
    }
}
