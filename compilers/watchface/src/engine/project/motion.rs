//! Motion uses native controls whenever the firmware can express the range.
//! Prepainted variants share the same range and sampling rules.
use super::{
    Kind, Marker, Page, THEME_NAMESPACE,
    binding::{Binding, Rule},
    brackets, num, parse, progress_frames, required, resource, source,
};
use crate::{
    engine::generated::Gauge,
    scale::{Limit, Scale},
};
use anyhow::{Context, Result, ensure};
use roxmltree::Node;

fn position(top: i16, center: i32, pivot: i16) -> Result<i16> {
    i16::try_from(i32::from(top) + center - i32::from(pivot))
        .context("表针中心和锚点叠加后坐标溢出")
}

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
        Some((_, s)) => parse::<u16>(brackets(s)?, "_smooth")?.clamp(30, 1000),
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
                file: resource(name)?,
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
            let file = resource(file)?;
            let interval = if source == 0x18 { ms } else { 1000 };
            parts.push((
                pivot,
                Kind::Pointer {
                    file,
                    source: Binding {
                        code: [source, 0x11],
                        interval,
                        rule: Rule::Always,
                    },
                    scale: Scale(
                        Limit::integer(0),
                        Limit::integer(if source == 8 { 24 } else { 60 }),
                    ),
                    start: 0,
                    sweep: if source == 8 { 7200 } else { 3600 },
                    pivot,
                },
            ));
        }
    }
    ensure!(parts.len() > backgrounds, "指针至少需要一张表针图");
    // Element coordinates locate the top left of the hand bitmap. The
    // firmware rotates around its local pivot even for a lone second hand.
    parts
        .into_iter()
        .map(|((px, py), kind)| {
            Ok((
                position(x, (w / 2).into(), px)?,
                position(y, (h / 2).into(), py)?,
                kind,
            ))
        })
        .collect()
}

pub(super) fn progress(
    n: Node<'_, '_>,
    line: bool,
    page: &mut Page,
    size: (u16, u16),
) -> Result<Kind> {
    let foreground = resource(required(n, "Foreground_ImageName")?)?;
    let background = n
        .attribute("Background_ImageName")
        .filter(|v| !v.is_empty())
        .map(resource)
        .transpose()?;
    let src = source(required(n, "Range_Val_Src")?, "Range_Val_Src")?;
    let (scale, step) = limits(n)?;
    let origin = (num(n, "Rotate_xc", 0i16)?, num(n, "Rotate_yc", 0i16)?);
    let a = i32::from(parse::<i16>(required(n, "StartAngle")?, "StartAngle")?);
    let b = i32::from(parse::<i16>(required(n, "EndAngle")?, "EndAngle")?);
    let (from, extent) = if line {
        (a, b)
    } else {
        ensure!(
            (1..=360).contains(&(b - a).abs()),
            "圆弧角度差应为 1 至 360 度"
        );
        (a * 10, (b - a) * 10)
    };
    let radius = num(n, "Radius", 0u16)?;
    let thickness = parse::<u16>(required(n, "Line_Width")?, "Line_Width")?;
    ensure!(
        thickness > 0 && (line || radius > 0),
        "Line_Width 和圆弧 Radius 必须大于 0"
    );
    let cap = num(n, "Butt_cap_ending_style_En", 0u8)?;
    ensure!(cap <= 1, "Butt_cap_ending_style_En 应为 0 或 1");
    ensure!(
        !line || origin != (from as i16, extent as i16),
        "进度线起点与终点重合"
    );
    let marker = n
        .attribute((THEME_NAMESPACE, "marker"))
        .map(resource)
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
    let marker = match marker {
        Some(image) if line => {
            let (a, b) = offset
                .unwrap_or("0,0")
                .split_once(',')
                .context("v:marker-offset 应为 X,Y")?;
            Some(Marker::Line {
                image,
                offset: (
                    parse(a, "v:marker-offset X")?,
                    parse(b, "v:marker-offset Y")?,
                ),
            })
        }
        Some(image) => Some(Marker::Arc {
            image,
            radius: distance
                .map(|s| parse(s, "v:marker-radius"))
                .transpose()?
                .unwrap_or(radius),
        }),
        None => None,
    };
    let path = Kind::Progress {
        source: Binding::project(n, src)?,
        foreground,
        background,
        scale,
        marker,
        origin,
        from: from.try_into().context("StartAngle 过大")?,
        extent: extent.try_into()?,
        radius: if line { 0 } else { radius },
        thickness,
        round: cap == 0,
        line,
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
        progress_frames::atlas(size, path, page, step)
    } else {
        Ok(path)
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
    let file = resource(required(n, "Pointer_Bitmap")?)?;
    let hide_outside = match n.attribute((THEME_NAMESPACE, "outside")) {
        None | Some("clamp") => false,
        Some("hide") => true,
        _ => anyhow::bail!("v:outside 仅支持 clamp 或 hide"),
    };
    // 0x30 flag 4 means [min, max). Some firmware (p67, q63)
    // drops fractional parts for this test, even though rotation uses them.
    ensure!(
        !hide_outside || ![scale.0, scale.1].iter().any(|v| v.fractional()),
        "部分机型的分段指针会忽略小数端点，请对 v:outside=\"hide\" 使用整数端点或改用 clamp"
    );
    let method = render(n)?;
    let frames = method == Some("frames") || step > 1 || quality == 1;
    ensure!(
        !frames || method != Some("native"),
        "原生指针需要步长 1 和 Render_Height_Quality_En=0，预绘请用 v:render=\"frames\""
    );
    ensure!(
        !frames || !hide_outside,
        "v:outside=\"hide\" 需要使用原生指针"
    );
    ensure!(
        !frames || !n.has_attribute((THEME_NAMESPACE, "refresh-ms")),
        "预绘指针不能设置刷新间隔"
    );
    if !frames {
        let mut binding = Binding::project(n, source)?;
        if hide_outside {
            binding.rule = Rule::InRange;
        }
        if binding.interval == 0 {
            binding.interval = 1000;
        }
        let hand = Kind::Pointer {
            file,
            source: binding,
            pivot,
            scale,
            start: (start % 360) * 10,
            sweep: (end - start) * 10,
        };
        return Ok((
            position(x, origin.0.into(), pivot.0)?,
            position(y, origin.1.into(), pivot.1)?,
            hand,
        ));
    }
    let gauge = Gauge {
        size,
        origin,
        pivot,
        degrees: (start, end),
        range: scale,
        smooth: quality == 1,
    };
    Ok((x, y, gauge.render(page, &file, source, step)?))
}

// Selection records, unlike digit runs, store whole degrees. They rotate
// around the top left pixel; move that pixel to pin the author's pivot.
pub(in crate::engine) struct Rotation {
    pub degrees: i16,
    pub(super) pivot: Option<(i16, i16)>,
}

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
        ensure!(
            !n.ancestors()
                .skip(1)
                .take_while(|p| p.has_tag_name("Widget"))
                .any(|p| p.has_attribute((THEME_NAMESPACE, "layout"))),
            "自动排版会覆盖图集旋转中心，请将旋转图集移出 v:layout"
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

    pub(in crate::engine) fn placement(
        &self,
        (x, y): (i16, i16),
        (w, h): (u16, u16),
    ) -> Result<(i16, i16)> {
        let (px, py) = match self.pivot {
            Some((a, b)) => (f64::from(a), f64::from(b)),
            None => ((f64::from(w) - 1.) * 0.5, (f64::from(h) - 1.) * 0.5),
        };
        let (sin, cos) = f64::from(self.degrees).to_radians().sin_cos();
        let offset = |pos: i16, delta: f64| {
            i16::try_from(i32::from(pos) + delta.round() as i32).context("图集旋转后的坐标溢出")
        };
        Ok((
            offset(x, px * (1. - cos) + py * sin)?,
            offset(y, py * (1. - cos) - px * sin)?,
        ))
    }
}
