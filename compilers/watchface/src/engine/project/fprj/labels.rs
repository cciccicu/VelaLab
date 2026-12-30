//! EasyFace label attributes and positional format arguments.
mod system;
use super::{
    Align, FieldFormat, Kind, Screen, Segment, Shade, SystemText, THEME_NAMESPACE, num, parse,
    required, resource, source,
};
use crate::engine::{
    model::SystemFont,
    raster_font,
    text::{Area, Label, LocalFont, Typesetting},
};
use anyhow::{Context, Result, bail, ensure};
use roxmltree::Node;

pub(super) fn alignment(n: Node<'_, '_>) -> Result<Align> {
    match num(n, "Alignment", 0u8)? {
        0 => Ok(Align::Start),
        1 => Ok(Align::Center),
        2 => Ok(Align::End),
        other => bail!("Alignment={other} 应为 0、1 或 2"),
    }
}

fn text_area(n: Node<'_, '_>, (w, h): (u16, u16)) -> Result<Area> {
    if !["Radius", "StartAngle", "EndAngle"]
        .iter()
        .any(|&k| n.has_attribute(k))
    {
        return Ok(Area::Box(w, h));
    }
    ensure!(
        w == 0 && h == 0,
        "弧形文字由 Radius 决定尺寸，不接受 Width、Height"
    );
    let radius = parse::<u16>(required(n, "Radius")?, "Radius")?;
    let start = parse::<i16>(required(n, "StartAngle")?, "StartAngle")?;
    let end = parse::<i16>(required(n, "EndAngle")?, "EndAngle")?;
    ensure!((1..=512).contains(&radius), "Radius 应为 1..512");
    ensure!(
        (-360..=360).contains(&start) && (1..=360).contains(&start.abs_diff(end)),
        "StartAngle 应在 -360..360，角度跨度应为 1..360 度"
    );
    Ok(Area::Arc {
        radius,
        start_tenths: start * 10,
        sweep_tenths: (end - start) * 10,
    })
}

pub(super) fn label(
    n: Node<'_, '_>,
    size: (u16, u16),
    angle: i16,
    screen: &mut Screen<'_>,
) -> Result<Label> {
    let page = &mut *screen.page;
    ensure!(
        num(n, "FontIndex", 0u16)? == 0,
        "本地字体不能推断非零的 FontIndex"
    );
    let ext = |name| n.attribute((THEME_NAMESPACE, name));
    let missing = ext("missing");
    ensure!(
        missing.is_none() || ext("values").is_some(),
        "文字的 v:missing 需要 v:values"
    );
    let font = ext("font").context("文字控件需要 v:font 字体文件或 system")?;
    let px = parse::<u16>(ext("size").context("缺少 v:size 字号")?, "v:size")?;
    ensure!((1..=1024).contains(&px), "字号应为 1..1024 像素");
    ensure!(
        !n.has_attribute("Color") || ext("color").is_none(),
        "Color 和 v:color 不能同时出现"
    );
    let ink = n.attribute("Color").or(ext("color")).unwrap_or("ffffff");
    let max = num(n, "MaxLength", 0u16)?;
    let alignment = alignment(n)?;
    let fmt = required(n, "Format")?;
    ensure!(fmt.len() <= 1024, "Format 长度超过限制");
    let src = n.attribute("Data_Src_List").unwrap_or("0").trim();
    let area = text_area(n, size)?;
    ensure!(
        matches!(area, Area::Box(..)) || angle == 0,
        "弧形文字请用 StartAngle 和 EndAngle，不能叠加 _angle"
    );
    let spacing = num(n, "Spacing", 0i8)?;
    let style = Typesetting {
        area,
        align: alignment,
        angle,
        spacing,
    };
    let mut color = raster_font::rgba(crate::engine::generated::ink(ink))?;
    color[3] = ((u16::from(color[3]) * u16::from(num(n, "Alpha", 255u8)?) + 127) / 255) as u8;
    if let Some(font) = SystemFont::named(font) {
        ensure!(
            max == 0 && ext("values").is_none(),
            "系统文字不使用 MaxLength 或 v:values"
        );
        ensure!(
            ink != "{color}",
            "系统文字需要固定颜色，配色字形请用本地字体"
        );
        let text = system::parse(
            n,
            style,
            screen.profile,
            font,
            px,
            color,
            template(src, fmt, false)?,
        )?;
        let width = match area {
            Area::Box(w, _) => w,
            Area::Arc { radius, .. } => 2 * (radius + SystemText::arc_margin(px)),
        };
        return Ok(Label::single(width, Kind::SystemText(text)));
    }
    ensure!(
        ["weight", "overflow", "line-gap", "radial"]
            .iter()
            .all(|&key| ext(key).is_none()),
        "v:weight、v:overflow、v:line-gap 和 v:radial 只用于系统文字"
    );
    let local = LocalFont {
        path: resource(font)?,
        size: px,
        color,
        shade: if ink == "{color}" {
            Shade::Palette
        } else {
            Shade::Original
        },
    };
    if src != "0" && !src.is_empty() && ext("values").is_none() {
        let fields = template(src, fmt, true)?;
        // In EasyFace the suffix consumes MaxLength. In the native model
        // only the variable number uses the reserved cells.
        let mut length = 0;
        let mut variable = false;
        for part in &fields {
            match part {
                Segment::Text(s) => length += s.encode_utf16().count(),
                Segment::Value(_, FieldFormat::Padded(n)) => length += usize::from(*n),
                Segment::Value(..) => variable = true,
            }
        }
        ensure!(
            max == 0 || length <= usize::from(max),
            "格式化文字长度 {length} 超过 MaxLength"
        );
        let cells = variable.then(|| max.saturating_sub(length as u16));
        let label = local
            .text(page, style, fields, cells.as_slice())
            .context("本地动态文字（MaxLength 含单位，弧形请用 D 位数或 v:values）")?;
        ensure!(
            label.flow.is_none(),
            "多段数字需要 D 位数，请拆分排版或使用系统字体"
        );
        return Ok(label);
    }
    let mut labels = vec![];
    let mut values = vec![];
    let binding = if src.is_empty() || src == "0" {
        ensure!(
            ext("values").is_none() && !fmt.contains("{0}") && !fmt.contains(":D"),
            "无数据源的固定文字不能指定 v:values 或占位符"
        );
        labels.push(fmt.to_owned());
        None
    } else {
        let code = source(src, "Data_Src_List")?;
        ensure!(code != [0, 0], "动态文字需要非零数据源");
        let items = ext("values").context("动态文字需要 v:values，例如 0:关|1:开")?;
        let (left, right) = fmt
            .split_once("{0}")
            .context("动态文字 Format 应包含一个 {0} 占位符")?;
        ensure!(
            !left.contains(['{', '}']) && !right.contains(['{', '}']),
            "动态文字只能有一个占位符"
        );
        for pair in items.split('|') {
            let (a, b) = pair
                .split_once(':')
                .context("v:values 应为整数:文字，以 | 分隔")?;
            let key = parse::<i32>(a, "v:values")?;
            ensure!(!values.contains(&key), "v:values 出现重复值 {key}");
            ensure!(values.len() < 255, "文字图集最多 255 帧");
            values.push(key);
            labels.push(format!("{left}{b}{right}"));
        }
        let mapping = super::FrameMap::build(
            &mut labels,
            values,
            missing.map(|s| format!("{left}{s}{right}")),
        )?;
        Some((code.into(), mapping))
    };
    ensure!(
        max == 0
            || labels
                .iter()
                .all(|s| s.encode_utf16().count() <= usize::from(max)),
        "文字长度超过 MaxLength"
    );
    local.states(page, style, labels, binding)
}

fn template(src: &str, mut fmt: &str, local: bool) -> Result<Vec<Segment>> {
    let sources = if src.is_empty() || src == "0" {
        vec![]
    } else {
        src.split('|')
            .map(|s| super::source_code(s, "Data_Src_List"))
            .collect::<Result<Vec<_>>>()?
    };
    ensure!(
        sources.len() <= 16 && !sources.contains(&[0, 0]),
        "Data_Src_List 最多 16 个非零数据源"
    );
    ensure!(!fmt.chars().any(char::is_control), "Format 包含控制字符");
    let mut used = vec![false; sources.len()];
    let mut parts = Vec::new();
    while !fmt.is_empty() {
        if let Some(rest) = fmt.strip_prefix('{') {
            let (arg, tail) = rest.split_once('}').context("Format 缺少右花括号")?;
            let (idx, spec) = arg
                .split_once(':')
                .map_or((arg, None), |(k, s)| (k, Some(s)));
            let index = parse::<usize>(idx, "Format 序号")?;
            let code = *sources
                .get(index)
                .context("Format 引用了 Data_Src_List 中不存在的序号")?;
            used[index] = true;
            let kind = crate::sources::value_type(code)
                .or_else(|| local.then_some(crate::ValueType::Integer))
                .with_context(|| {
                    format!(
                        "系统文字无法确认 {:02X}{:02X} 的数据类型，请用 sources 中的数据源",
                        code[0], code[1]
                    )
                })?;
            parts.push(Segment::Value(code, super::fields::format(kind, spec)?));
            fmt = tail;
        } else {
            let (literal, tail) = fmt.split_at(fmt.find('{').unwrap_or(fmt.len()));
            ensure!(!literal.contains('}'), "Format 包含多余的右花括号");
            parts.push(Segment::Text(literal.to_owned()));
            fmt = tail;
        }
    }
    ensure!(
        used.into_iter().all(|v| v),
        "Data_Src_List 有未使用的数据源"
    );
    Ok(parts)
}

// Concatenate places children in stable cells. Runtime values never alter
// the starting point of the next cell. Explicit Width overrides auto sizing.
pub(super) fn concatenate(
    n: Node<'_, '_>,
    pos: (i16, i16),
    width: u16,
    location: &str,
    depth: u8,
    screen: &mut Screen<'_>,
) -> Result<()> {
    let align = alignment(n)?;
    let spacing = num(n, "Spacing", 0i16)?;
    let auto = num(n, "AutoWidth_En", u8::from(width == 0))?;
    ensure!(auto <= 1, "Alignment 应为 0..2，AutoWidth_En 应为 0 或 1");
    ensure!(auto == 1 || width != 0, "固定宽度的横排需要 Width");
    ensure!(depth < 32, "控件嵌套超过 32 层");
    let mut cells = Vec::new();
    for (index, child) in n.children().filter(Node::is_element).enumerate() {
        let start = screen.page.widgets.len();
        let width = screen.parse_child(child, index, (0, 0), location, depth + 1, false)?;
        if start == screen.page.widgets.len() {
            continue;
        } // Unit declaration.
        ensure!(
            num(child, "X", 0i16)? == 0,
            "横排子项由容器计算 X，子项的 X 应为 0"
        );
        ensure!(
            !screen.page.widgets[start..]
                .iter()
                .any(|w| matches!(w.kind, Kind::Entry(_))),
            "脚本入口不能参加横排"
        );
        // A clock, formatted label or flattened container may emit many
        // layers. The parent advances by a single declared layout box.
        if matches!(parse::<u16>(required(child, "Shape")?, "Shape")?, 34 | 39) {
            ensure!(width != 0, "横排内的分组需要明确指定 Width");
        }
        cells.push((start..screen.page.widgets.len(), width));
    }
    let page = &mut *screen.page;
    ensure!(!cells.is_empty(), "横排至少需要一个子控件");
    let mut gap = 0i32;
    let mut used = 0i32;
    let mut left = vec![];
    for (cell, declared) in &cells {
        let w = &page.widgets[cell.start];
        let cell = (|| -> Result<i32> {
            if *declared != 0 {
                return Ok(i32::from(*declared));
            }
            // A needle's image moves relative to the gauge cell. Its measured
            // width stays fixed even when lowering it to a native pointer.
            if w.size.0 != 0 {
                return Ok(i32::from(w.size.0));
            }
            ensure!(
                !matches!(w.kind, Kind::Progress(_)),
                "横排中的进度控件需要明确指定 Width"
            );
            Ok(i32::from(page.measure(w, None)?.size.0))
        })()
        .with_context(|| w.location.clone())?;
        ensure!(cell > 0 && cell <= 65535, "{} 横排子项宽度无效", w.location);
        ensure!(
            used + gap >= 0 && left.last().is_none_or(|&x| x <= used + gap),
            "横排间距导致子项反向排列"
        );
        used += gap;
        left.push(used);
        used += cell;
        gap = i32::from(spacing);
    }
    let free = if auto == 1 {
        0
    } else {
        i32::from(width) - used
    };
    ensure!(free >= 0, "横排内容宽度 {used} 超过 Width={width}");
    let base = i32::from(pos.0) + align.offset(free);
    for ((cell, _), offset) in cells.into_iter().zip(left) {
        for w in &mut page.widgets[cell] {
            w.x = (base + offset + i32::from(w.x))
                .try_into()
                .context("横排子项的 X 溢出")?;
            w.y = pos.1.checked_add(w.y).context("横排子项的 Y 溢出")?;
        }
    }
    Ok(())
}
