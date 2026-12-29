//! Digit sheets, threshold maps and timed sequences happen to share
//! BitmapList syntax. Only a numeric sheet has a cell count or spacing.
use super::{
    THEME_NAMESPACE, angle, animation, binding, controls::Item, image_ref, num, parse, required,
    resource, source,
};
use crate::engine::model::{
    Binding, DigitRun, DigitSet, FrameMap, ImageRef, Kind, NumberOrigin, Page, Rotation,
};
use anyhow::{Context, Result, bail, ensure};
use roxmltree::Node;

pub(super) fn number(item: &Item<'_>, page: &mut Page) -> Result<Kind> {
    item.expect(
        "FaceWidgetDigitalNum",
        &[
            "BitmapList",
            "DefaultIndex",
            "Alignment",
            "Spacing",
            "Blanking",
            "Value_Src",
            "Digits",
        ],
        &[
            "decimals",
            "suffix",
            "trailing-zero",
            "point-spacing",
            "match-unit",
            "refresh-ms",
            "font",
            "size",
            "color",
        ],
    )?;
    let n = item.n;
    let align = super::labels::alignment(n)?;
    let spacing = num(n, "Spacing", 0i8)?;
    let blanking = num(n, "Blanking", 0u8)?;
    ensure!(blanking <= 1, "Blanking 应为 0 或 1");

    let mut digits = parse::<u8>(required(n, "Digits")?, "Digits")?;
    let mut decimals = match n.attribute((THEME_NAMESPACE, "decimals")) {
        None => 0,
        Some("1") => 1,
        Some("2") => 2,
        _ => bail!("v:decimals 应为 1 或 2"),
    };
    // Older editors pack the precision into the high nibble. The
    // alignment anchor must still be computed in visible cells.
    let code = source(required(n, "Value_Src")?, "Value_Src")?;
    let kind = crate::sources::value_type(code);
    if digits >= 16 && kind == Some(crate::ValueType::Decimal) {
        ensure!(decimals == 0, "Digits 已编码小数位，不能再指定 v:decimals");
        decimals = digits >> 4;
        digits &= 15;
    }
    ensure!((1..=15).contains(&digits), "Digits 必须大于 0 且不超过 15");
    if decimals != 0 {
        ensure!(
            kind != Some(crate::ValueType::Integer),
            "整数数据源不能指定 v:decimals"
        );
        ensure!(
            decimals <= 2 && (decimals + 2..=15).contains(&digits),
            "小数只能保留 1 或 2 位，Digits 应包含整数位、小数点和小数位且不超过 15"
        );
    }

    let set = DigitSet::select(decimals != 0, std::iter::once(code));
    let files = digit_images(n, page, set)?;
    default_index(n, files.len(), &[])?;
    ensure!(
        decimals == 0 || files.len() == 12,
        "小数图集需要 12 帧，依次为 0..9、减号和小数点"
    );
    let angle = angle(&item.name)?;
    let trailing_zero = binding::bit(n, "trailing-zero", decimals != 0)?;
    ensure!(!trailing_zero || decimals != 0, "只有小数可以补末尾的零");
    let point_spacing = match n.attribute((THEME_NAMESPACE, "point-spacing")) {
        None => page.point_spacing(&files),
        Some(raw) => parse(raw, "v:point-spacing")?,
    };
    ensure!(
        point_spacing == 0 || decimals != 0,
        "v:point-spacing 需要小数位"
    );
    Ok(Kind::Digits(DigitRun {
        hide_missing: false,
        files,
        trailing_zero,
        source: Binding::project(n, code)?,
        digits,
        decimals,
        suffix: n
            .attribute((THEME_NAMESPACE, "suffix"))
            .map(image_ref)
            .transpose()?,
        align,
        spacing,
        blanking: blanking != 0,
        angle,
        origin: NumberOrigin::LeftEdge,
        point_spacing,
    }))
}

fn digit_images(n: Node<'_, '_>, page: &mut Page, set: DigitSet) -> Result<Vec<ImageRef>> {
    let font = n.attribute((THEME_NAMESPACE, "font"));
    let size = n.attribute((THEME_NAMESPACE, "size"));
    let color = n.attribute((THEME_NAMESPACE, "color"));

    if let Some(path) = font {
        ensure!(
            !n.has_attribute("BitmapList"),
            "v:font 与 BitmapList 只能指定一项"
        );
        return page.font_digits(
            &resource(path)?,
            parse(size.context("v:font 缺少 v:size")?, "v:size")?,
            color.unwrap_or("ffffff"),
            set,
        );
    }
    ensure!(
        size.is_none() && color.is_none(),
        "v:size、v:color 需要配合 v:font"
    );
    let list = required(n, "BitmapList")?;
    list.split('|')
        .enumerate()
        .map(|(i, path)| {
            ensure!(i < 255, "BitmapList 最多 255 帧");
            image_ref(path.trim()).with_context(|| format!("BitmapList 第 {} 帧", i + 1))
        })
        .collect()
}

pub(super) fn images(item: &Item<'_>, page: &mut Page) -> Result<Kind> {
    const FIELDS: &[&str] = &[
        "BitmapList",
        "DefaultIndex",
        "Alignment",
        "Spacing",
        "Blanking",
        "Value_Src",
        "Index_Src",
    ];
    const ATLAS: &[&str] = &["missing", "pivot", "refresh-ms"];
    const PLAYBACK: &[&str] = &["animation", "repeat", "interval-ms", "play", "tolerance-ms"];
    let n = item.n;
    let shape = item.shape;
    let name = &item.name;
    let animated = name.starts_with("anim_")
        || PLAYBACK
            .iter()
            .any(|&key| n.has_attribute((THEME_NAMESPACE, key)));
    match shape {
        31 | 41 => {
            let class = if shape == 31 {
                "FaceWidgetImageList"
            } else {
                "FaceWidgetImageCacheList"
            };
            if animated {
                item.expect(class, FIELDS, &[ATLAS, PLAYBACK].concat())?;
            } else {
                item.expect(class, FIELDS, ATLAS)?;
            }
        }
        1000 => item.expect("FaceWidgetWeatherIcon", FIELDS, ATLAS)?,
        1001 => item.expect("FaceWidgetWeekIcon", FIELDS, ATLAS)?,
        _ => unreachable!(),
    }
    let missing = n.attribute((THEME_NAMESPACE, "missing"));
    ensure!(
        !animated || !n.has_attribute((THEME_NAMESPACE, "refresh-ms")),
        "动画使用 v:interval-ms 控制帧间隔"
    );
    ensure!(!animated || missing.is_none(), "动画不支持 v:missing");
    ensure!(
        !animated || (!name.contains("_angle[") && !n.has_attribute((THEME_NAMESPACE, "pivot"))),
        "动画不能使用图集的 _angle 或 v:pivot"
    );
    if n.has_attribute((THEME_NAMESPACE, "animation")) {
        ensure!(
            !n.has_attribute("BitmapList") && !n.has_attribute("DefaultIndex"),
            "v:animation 不能和 BitmapList、DefaultIndex 同时使用"
        );
        return animation::parse_widget(n, name, page, Vec::new());
    }

    // Alignment, Spacing and Blanking are editor-only fields on image
    // selectors. They do not describe digit cells or change the anchor.
    let raw = required(n, "BitmapList")?;
    let expanded = if shape == 41 {
        cache_pattern(raw)?.map(|items| items.join("|"))
    } else {
        None
    };
    let Frames {
        mut files,
        values,
        keyed,
    } = frames(expanded.as_deref().unwrap_or(raw), shape != 41 && !animated)?;
    default_index(n, files.len(), &values)?;
    if animated {
        ensure!(
            values.iter().copied().eq(0..files.len() as i32),
            "动画应按播放顺序提供连续的帧，从 0 开始"
        );
        return animation::parse_widget(n, name, page, files);
    }

    let source = atlas_source(n, shape, &values)?;
    let mapping = FrameMap::build(
        &mut files,
        if keyed { values } else { Vec::new() },
        missing.map(image_ref).transpose()?,
    )?;
    Ok(Kind::Atlas {
        files,
        mapping,
        source: Binding::project(n, source)?,
        rotation: Rotation::atlas(n, angle(name)?, source)?,
    })
}

// The binary stores thresholds, not an editor sample. An author can
// preview e.g. pulse 100 between thresholds 95 and 102.
fn default_index(n: Node<'_, '_>, len: usize, values: &[i32]) -> Result<()> {
    let Some(value) = n.attribute("DefaultIndex") else {
        return Ok(());
    };
    let index = parse::<i32>(value, "DefaultIndex")?;
    ensure!(
        (0..len as i32).contains(&index)
            || values.contains(&index)
            || (values.is_sorted_by(|a, b| a < b)
                && values.windows(2).any(|p| p[0] < index && index < p[1])),
        "DefaultIndex={index} 不在图集映射范围或 {len} 个帧序号内"
    );
    Ok(())
}

fn atlas_source(n: Node<'_, '_>, shape: u16, values: &[i32]) -> Result<[u8; 2]> {
    // Some exporters include a zero Value_Src alongside the real Index_Src.
    let fixed = match shape {
        1000 => Some("3031"),
        1001 => {
            ensure!(
                values.len() == 7 && values.iter().copied().eq(0..7),
                "星期图标需要周日到周六的 7 帧，索引应为 0..6"
            );
            Some("2012")
        }
        _ => None,
    };
    let mut src = fixed.map(|v| source(v, "Index_Src")).transpose()?;
    for key in ["Index_Src", "Value_Src"] {
        if let Some(v) = n.attribute(key) {
            let code = source(v, key)?;
            if code != [0, 0] {
                ensure!(
                    src.is_none_or(|p| p == [0, 0] || p == code),
                    "Index_Src 和 Value_Src 或固定图标数据源冲突"
                );
                src = Some(code);
            } else if src.is_none() {
                src = Some(code);
            }
        }
    }

    src.context("缺少图集数据源 Index_Src")
}

struct Frames {
    files: Vec<ImageRef>,
    values: Vec<i32>,
    keyed: bool,
}

fn frames(list: &str, allow_groups: bool) -> Result<Frames> {
    let mut keys = Vec::new();
    let mut keyed = None;
    let mut grouped = false;
    for (i, item) in list.split('|').enumerate() {
        ensure!(keys.len() < 255, "BitmapList 最多 255 帧");
        let item = item.trim();
        ensure!(!item.is_empty(), "BitmapList 第 {} 帧为空", i + 1);
        let pair = item.split_once(':');
        ensure!(
            *keyed.get_or_insert(pair.is_some()) == pair.is_some(),
            "BitmapList 不能混用带索引与不带索引的帧"
        );
        let (key, path) = pair.map_or((None, item), |(k, v)| (Some(k.trim()), v.trim()));
        let file = image_ref(path).with_context(|| format!("BitmapList 第 {} 帧", i + 1))?;
        let value = match key {
            None => i as i32,
            Some(value) if value.starts_with('(') => {
                let v = value[1..].strip_suffix(')').context("图集索引括号不配对")?;
                if v.contains([',', '/']) {
                    ensure!(allow_groups, "分组索引仅支持按数值选择的普通图集和图标");
                    ensure!(path.len() <= 1024, "图集分组的文件路径过长");
                    let values = group_keys(v, 255 - keys.len())
                        .with_context(|| format!("BitmapList 第 {} 组，最多 255 帧", i + 1))?;
                    keys.extend(values.into_iter().map(|v| (v, file.clone())));
                    grouped = true;
                    continue;
                }
                parse(v, "图集索引")?
            }
            Some(value) => parse(value, "图集索引")?,
        };
        keys.push((value, file));
    }
    if grouped {
        // One icon can cover non-adjacent weather codes. Preserve author
        // order for ordinary thresholds so an inverted pair stays an error.
        keys.sort_by_key(|p| p.0);
        for pair in keys.windows(2) {
            ensure!(pair[0].0 != pair[1].0, "分组图集索引 {} 重复", pair[0].0);
        }
    }
    let (values, files) = keys.into_iter().unzip();
    Ok(Frames {
        files,
        values,
        keyed: keyed.unwrap_or(false),
    })
}

/// Expand inclusive signed intervals only after checking the total number
/// of generated keys. A range spanning i32::MIN..=i32::MAX must not wrap.
fn group_keys(expression: &str, room: usize) -> Result<Vec<i32>> {
    let mut keys = Vec::new();
    for part in expression.split(',') {
        let (low, high) = part.split_once('/').unwrap_or((part, part));
        let begin = parse::<i32>(low.trim(), "索引起点")?;
        let end = parse::<i32>(high.trim(), "索引终点")?;
        ensure!(begin <= end, "图集区间 {part:?} 方向错误");
        let width = i64::from(end) - i64::from(begin) + 1;
        ensure!(width <= (room - keys.len()) as i64, "展开后图集帧数超限");
        keys.extend(begin..=end);
    }
    Ok(keys)
}

/// The cache pattern is a closed decimal interval. Newer watch profiles
/// use the same file order for the corresponding atlas or animation.
fn cache_pattern(pattern: &str) -> Result<Option<Vec<String>>> {
    // Skip the palette placeholder, which is expanded after the frame
    // sequence. Explicit lists may contain it in every individual name.
    let mut fields = pattern
        .match_indices('{')
        .filter(|(i, _)| !pattern[*i..].starts_with("{color}"));
    let Some((begin, _)) = fields.next() else {
        ensure!(
            !pattern.replace("{color}", "").contains('}'),
            "缓存图片序列缺少左花括号"
        );
        return Ok(None);
    };
    let prefix = &pattern[..begin];
    let (span, suffix) = pattern[begin + 1..]
        .split_once('}')
        .context("缓存图片序列缺少右花括号")?;
    ensure!(
        fields.next().is_none()
            && !pattern.contains(['|', ':'])
            && !prefix.replace("{color}", "").contains('}')
            && !suffix.replace("{color}", "").contains('}')
            && prefix.len() + suffix.len() <= 1024,
        "缓存图片需要单个文件名模式"
    );
    let (a, b) = span
        .split_once(',')
        .context("缓存图片序列需要起点和终点，例如 run{0,7}.png")?;
    let a = a.trim();
    let pad = if a.starts_with('0') { a.len() } else { 0 };
    ensure!(pad <= 10, "缓存图片序号过长");
    let start = parse::<u32>(a, "缓存图片起点")?;
    let end = parse::<u32>(b.trim(), "缓存图片终点")?;
    ensure!(
        end >= start && end - start < 255,
        "缓存图片序列应为递增的 1..255 帧"
    );
    Ok(Some(
        (start..=end)
            .map(|n| format!("{prefix}{n:0pad$}{suffix}"))
            .collect(),
    ))
}
