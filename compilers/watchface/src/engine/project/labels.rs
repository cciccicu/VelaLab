//! A local face yields image cells. A system label keeps one live string
//! with typed substitutions and uses the firmware's fonts instead.
mod curve;
mod system;
use super::{Kind, Page, THEME_NAMESPACE, num, parse, parse_child, required, resource, source};
use crate::engine::{
    assets::{Images, resolve},
    files,
    picture::Picture,
    raster_font,
};
use ab_glyph::{Font, FontRef, OutlinedGlyph, PxScale, ScaleFont, point};
use anyhow::{Context, Result, bail, ensure};
use curve::Area;
use roxmltree::Node;
pub(in crate::engine) use system::{SystemText, Weight};

pub(super) struct Label {
    pub width: u16,
    pub cells: Vec<(i16, Kind)>,
}

#[derive(Clone, Copy)]
struct Typesetting {
    area: Area,
    align: u8,
    angle: i16,
    spacing: i8,
}

pub(super) fn label(
    n: Node<'_, '_>,
    size: (u16, u16),
    angle: i16,
    page: &mut Page,
) -> Result<Label> {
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
    let alignment = num(n, "Alignment", 0u8)?;
    ensure!(alignment <= 2, "Alignment 应为 0、1 或 2");
    let fmt = required(n, "Format")?;
    ensure!(fmt.len() <= 1024, "Format 长度超过限制");
    let src = n.attribute("Data_Src_List").unwrap_or("0").trim();
    let area = Area::parse(n, size)?;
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
    if font == "system" {
        ensure!(
            max == 0 && ext("values").is_none(),
            "系统文字不使用 MaxLength 或 v:values"
        );
        ensure!(
            ink != "{color}",
            "系统文字需要固定颜色，配色字形请用本地字体"
        );
        let text = SystemText::new(n, style, page.device, px, color, template(src, fmt)?)?;
        return Ok(Label {
            width: size.0,
            cells: vec![(0, Kind::SystemText(text))],
        });
    }
    ensure!(
        ["weight", "overflow", "line-gap", "radial"]
            .iter()
            .all(|&key| ext(key).is_none()),
        "v:weight、v:overflow、v:line-gap 和 v:radial 只用于系统文字"
    );
    let path = resolve(&page.dir, &resource(font)?)?;
    let bytes = files::read(&path, 64 * 1024 * 1024)?;
    let font =
        FontRef::try_from_slice(&bytes).with_context(|| format!("字体无效 {}", path.display()))?;
    if src != "0" && !src.is_empty() && ext("values").is_none() {
        ensure!(
            matches!(area, Area::Box(..)),
            "本地弧形动态文字请用 v:values 指定所有状态"
        );
        let fields = Fields::parse(src, fmt, max)?;
        ensure!(
            angle == 0 || fields.parts.len() == 1,
            "本地字体的多字段动态文字不能整体旋转，请用系统文字、单个数值或 v:values"
        );
        let sprites = render(
            &font,
            px,
            color,
            &fields.strings,
            Typesetting {
                area: Area::Box(0, size.1),
                align: 1,
                angle: 0,
                spacing,
            },
            fields.glyph_count(),
        )?;
        return fields.place(page, sprites, ink, size.0, style);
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
        super::finish_mapping(
            &mut labels,
            &mut values,
            missing.map(|s| format!("{left}{s}{right}")),
        )?;
        Some(code)
    };
    for label in &labels {
        ensure!(
            !label.is_empty() && !label.chars().any(char::is_control),
            "文字控件需要单行、非空文字"
        );
        let len = label.encode_utf16().count();
        ensure!(
            len <= 255 && (max == 0 || len <= usize::from(max)),
            "文字长度 {len} 超过 MaxLength 或 255 字符上限"
        );
    }
    ensure!(
        labels.iter().map(String::len).sum::<usize>() <= 16384,
        "文字图集内容过长"
    );
    let sprites = render(&font, px, color, &labels, style, labels.len())?;
    let width = sprites[0].width;
    let mut paths = Vec::new();
    for pic in sprites {
        paths.push(page.add_colored(pic, ink)?);
    }
    let single = if let Some(source) = binding {
        Kind::Atlas {
            source: source.into(),
            files: paths,
            values,
            explicit_keys: true,
            rotation: None,
        }
    } else {
        Kind::Static {
            file: paths.remove(0),
            button: None,
        }
    };
    Ok(Label {
        width,
        cells: vec![(0, single)],
    })
}

enum Segment<'a> {
    Text(&'a str),
    Value([u8; 2], Option<&'a str>),
}

fn template<'a>(src: &str, mut fmt: &'a str) -> Result<Vec<Segment<'a>>> {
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
            parts.push(Segment::Value(code, spec));
            fmt = tail;
        } else {
            let (literal, tail) = fmt.split_at(fmt.find('{').unwrap_or(fmt.len()));
            ensure!(!literal.contains('}'), "Format 包含多余的右花括号");
            parts.push(Segment::Text(literal));
            fmt = tail;
        }
    }
    ensure!(
        used.into_iter().all(|v| v),
        "Data_Src_List 有未使用的数据源"
    );
    Ok(parts)
}

fn digits(spec: &str) -> Result<u8> {
    let width = spec
        .strip_prefix('D')
        .context("数字占位符应为 {序号:D位数}，例如 {0:D2}")?;
    let n = parse(width, "Format 位数")?;
    ensure!((1..=10).contains(&n), "Format 位数应为 1..10");
    Ok(n)
}

const DIGITS: &str = "0123456789-";
enum Field {
    Number([u8; 2], u8),
    Literal(usize),
}

// Each numeric slot advances by its full cell width, so 09:59 -> 10:00
// never moves the punctuation. A variable value with an optional unit
// uses a single firmware widget so that alignment includes the suffix.
struct Fields {
    decimals: u8,
    suffix: Option<usize>,
    blanking: bool,
    strings: Vec<String>,
    parts: Vec<Field>,
}

impl Fields {
    fn parse(src: &str, fmt: &str, max: u16) -> Result<Self> {
        let fields = template(src, fmt)?;
        let mut strings: Vec<_> = DIGITS.chars().map(|c| c.to_string()).collect();
        if let [Segment::Value(code, spec), tail @ ..] = fields.as_slice()
            && matches!(spec, None | Some("F1" | "F2"))
            && matches!(tail, [] | [Segment::Text(_)])
        {
            let kind = crate::sources::value_type(*code);
            ensure!(
                kind != Some(crate::ValueType::Text),
                "字符串数据源请用 v:font=\"system\""
            );
            let decimals = match spec {
                Some("F1") => 1,
                Some("F2") => 2,
                _ => 0,
            };
            if decimals != 0 {
                ensure!(
                    kind == Some(crate::ValueType::Decimal),
                    "F1、F2 需要小数数据源"
                );
                strings.push(".".into());
            }
            let mut cells = usize::from(max);
            let mut suffix = None;
            if let [Segment::Text(unit)] = tail {
                cells = cells
                    .checked_sub(unit.encode_utf16().count())
                    .context("MaxLength 不足以容纳单位")?;
                suffix = Some(strings.len());
                strings.push(unit.to_string());
            }
            let minimum = if decimals == 0 {
                1
            } else {
                decimals as usize + 2
            };
            ensure!(
                (minimum..=10).contains(&cells),
                "用 MaxLength 给数字预留 {minimum}..10 个字符，另加单位长度"
            );
            return Ok(Self {
                strings,
                parts: vec![Field::Number(*code, cells as u8)],
                decimals,
                suffix,
                blanking: true,
            });
        }
        let mut parts = Vec::new();
        let mut length = 0;
        for item in fields {
            match item {
                Segment::Value(code, spec) => {
                    ensure!(
                        crate::sources::value_type(code) != Some(crate::ValueType::Text),
                        "字符串数据源请用 v:font=\"system\""
                    );
                    let width = digits(spec.context(
                        "多段数字需要 {序号:D位数}，可变位数和小数请拆分到 v:layout 或使用系统字体",
                    )?)?;
                    parts.push(Field::Number(code, width));
                    length += usize::from(width);
                }
                Segment::Text(literal) => {
                    length += literal.encode_utf16().count();
                    parts.push(Field::Literal(strings.len()));
                    strings.push(literal.to_owned());
                }
            }
        }
        ensure!(
            length <= 255 && (max == 0 || length <= max as usize),
            "格式化文字长度 {length} 超过 MaxLength 或 255 字符上限"
        );
        Ok(Self {
            strings,
            parts,
            blanking: false,
            decimals: 0,
            suffix: None,
        })
    }

    fn glyph_count(&self) -> usize {
        DIGITS.len() + usize::from(self.decimals != 0)
    }

    fn place(
        self,
        page: &mut Page,
        sprites: Vec<Picture>,
        ink: &str,
        width: u16,
        style: Typesetting,
    ) -> Result<Label> {
        let Typesetting {
            align,
            spacing,
            angle,
            ..
        } = style;
        let widths: Vec<_> = sprites.iter().map(|p| i32::from(p.width)).collect();
        let paths = sprites
            .into_iter()
            .map(|p| page.add_colored(p, ink))
            .collect::<Result<Vec<_>>>()?;
        let count = self.glyph_count();
        let mut runs = Vec::new();
        let mut x = 0;
        let gap = i32::from(spacing);
        ensure!(widths[0] + gap > 0, "Spacing 导致数字重叠或反向排列");
        for part in self.parts {
            if !runs.is_empty() {
                x += gap;
                ensure!(x >= 0, "Spacing 导致文字反向排列");
            }
            let (advance, kind) = match part {
                Field::Literal(i) => (
                    widths[i],
                    Kind::Static {
                        file: paths[i].clone(),
                        button: None,
                    },
                ),
                Field::Number(source, digits) => (
                    widths[0] * i32::from(digits)
                        + (i32::from(digits) - 1) * gap
                        + self.suffix.map_or(0, |i| widths[i]),
                    Kind::Digits {
                        files: paths[..count].to_vec(),
                        decimals: self.decimals,
                        suffix: self.suffix.map(|i| paths[i].clone()),
                        source: source.into(),
                        trailing_zero: self.decimals != 0,
                        digits,
                        align: if self.blanking { align } else { 0 },
                        spacing,
                        blanking: self.blanking,
                        origin: super::NumberOrigin::LeftEdge,
                        angle,
                    },
                ),
            };
            runs.push((x, kind));
            x += advance;
        }
        let width = if width == 0 {
            x.try_into().context("格式化文字过宽")?
        } else {
            width
        };
        let free = i32::from(width) - x;
        ensure!(
            free >= 0,
            "格式化文字需要 {x} 像素，超过 Width={width}，拒绝截断"
        );
        let base = free * i32::from(align) / 2;
        let cells = runs
            .into_iter()
            .map(|(x, kind)| Ok(((base + x).try_into().context("格式化文字位置溢出")?, kind)))
            .collect::<Result<_>>()?;
        Ok(Label { width, cells })
    }
}

struct Line {
    glyphs: Vec<OutlinedGlyph>,
    left: i32,
    width: i32,
}

// Measure all states together, giving them the same baseline and canvas.
// Use actual glyph bearings as well as advance widths, including spaces.
fn render(
    font: &FontRef<'_>,
    size: u16,
    color: [u8; 4],
    labels: &[String],
    style: Typesetting,
    uniform: usize,
) -> Result<Vec<Picture>> {
    let Typesetting {
        area,
        align,
        angle,
        spacing,
    } = style;
    let face = font.as_scaled(PxScale::from(f32::from(size)));
    let (width, height) = match area {
        Area::Box(w, h) => (w, h),
        Area::Arc { radius, .. } => ((radius + size) * 2, (radius + size) * 2),
    };
    let (mut top, mut bottom, mut longest) = (0, 0, 0);
    let mut lines = Vec::with_capacity(labels.len());
    for text in labels {
        let mut pen = 0f32;
        let mut previous = None;
        let (mut left, mut right) = (0, 0);
        let mut run = Vec::new();
        for ch in text.chars() {
            let mut glyph = face.scaled_glyph(ch);
            let id = glyph.id;
            ensure!(id.0 != 0, "字体缺少字符 {ch:?}");
            if let Some(prev) = previous {
                pen += face.kern(prev, id) + f32::from(spacing);
                ensure!(pen >= 0., "Spacing 导致文字反向排列");
            }
            glyph.position = point(pen, 0.);
            previous = Some(id);
            pen += face.h_advance(id);
            ensure!(
                pen.is_finite() && pen.abs() <= 65535.,
                "文字过宽或字体度量无效"
            );
            if !ch.is_whitespace() {
                run.push((ch, glyph));
            }
        }
        let arc = area.baseline(size, pen, (face.ascent() + face.descent()) * 0.5, align)?;
        if let Some(a) = &arc {
            right = (2. * a.center) as i32;
            bottom = right;
        }
        let mut glyphs = Vec::with_capacity(run.len());
        for (ch, glyph) in run {
            let g = if let Some(a) = &arc {
                a.glyph(font, glyph, face.scale_factor())?
            } else if angle != 0 {
                curve::straight(font, glyph, face.scale_factor(), pen, angle)?
            } else {
                font.outline_glyph(glyph)
                    .with_context(|| format!("字符 {ch:?} 没有可用轮廓"))?
            };
            let r = g.px_bounds();
            ensure!(
                [r.min.x, r.max.x, r.min.y, r.max.y]
                    .iter()
                    .all(|v| v.is_finite() && v.abs() <= 65535.),
                "字符 {ch:?} 边界无效"
            );
            left = left.min(r.min.x as i32);
            right = right.max(r.max.x as i32);
            top = top.min(r.min.y as i32);
            bottom = bottom.max(r.max.y as i32);
            glyphs.push(g);
        }
        if arc.is_none() && angle == 0 {
            right = right.max(pen.ceil() as i32);
        }
        let width = right - left;
        if lines.len() < uniform {
            longest = longest.max(width);
        }
        lines.push(Line {
            glyphs,
            left,
            width,
        });
    }
    let w = if width == 0 {
        longest
    } else {
        i32::from(width)
    };
    let h = if height == 0 {
        bottom - top
    } else {
        i32::from(height)
    };
    ensure!(
        w >= longest && h >= bottom - top,
        "文字至少需要 {longest}×{}，当前为 {w}×{h}，拒绝截断",
        bottom - top
    );
    let height = h.try_into().context("文字高度溢出")?;
    let mut allocated = 0;
    let baseline = (h - (bottom - top)) / 2 - top;
    let mut result = vec![];
    for (i, line) in lines.into_iter().enumerate() {
        let w = if i < uniform { w } else { line.width };
        let width = w.try_into().context("文字宽度溢出")?;
        let pixels = files::pixels(u32::from(width), u32::from(height))?;
        allocated += pixels * 4;
        ensure!(
            allocated <= files::MAX_FACE / 2,
            "生成的文字图集超过 128 MiB"
        );
        let x0 = (w - line.width) * i32::from(align) / 2 - line.left;
        let mut rgba = vec![0; pixels * 4];
        for g in line.glyphs {
            let bounds = g.px_bounds();
            let left = x0 + bounds.min.x as i32;
            let start = baseline + bounds.min.y as i32;
            ensure!(
                left >= 0
                    && start >= 0
                    && x0 + bounds.max.x as i32 <= w
                    && baseline + bounds.max.y as i32 <= h,
                "文字轮廓超出画布"
            );
            g.draw(|x, y, c| {
                let index =
                    ((start as usize + y as usize) * w as usize + left as usize + x as usize) * 4;
                let pixel = &mut rgba[index..index + 4];
                let alpha = (c * f32::from(color[3])).round() as u8;
                if alpha != 0 {
                    pixel[..3].copy_from_slice(&color[..3]);
                    let old = u16::from(pixel[3]);
                    pixel[3] = alpha + ((old * (255 - u16::from(alpha)) + 127) / 255) as u8;
                }
            });
        }
        result.push(Picture {
            width,
            height,
            rgba,
        });
    }
    Ok(result)
}

// Concatenate places children in stable cells. Runtime values never alter
// the starting point of the next cell. Explicit Width overrides auto sizing.
pub(super) fn concatenate(
    n: Node<'_, '_>,
    pos: (i16, i16),
    width: u16,
    location: &str,
    depth: u8,
    page: &mut Page,
) -> Result<()> {
    let align = num(n, "Alignment", 0u8)?;
    let spacing = num(n, "Spacing", 0i16)?;
    let auto = num(n, "AutoWidth_En", u8::from(width == 0))?;
    ensure!(
        align <= 2 && auto <= 1,
        "Alignment 应为 0..2，AutoWidth_En 应为 0 或 1"
    );
    ensure!(auto == 1 || width != 0, "固定宽度的横排需要 Width");
    ensure!(depth < 32, "控件嵌套超过 32 层");
    let mut cells = Vec::new();
    for (index, child) in n.children().filter(Node::is_element).enumerate() {
        ensure!(
            matches!(
                child.attribute("Shape"),
                Some(
                    "29" | "30" | "31" | "32" | "33" | "41" | "42" | "43" | "44" | "1000" | "1001"
                )
            ),
            "横排子项仅支持图片、矩形、文字、数字、图集、进度和仪表盘"
        );
        ensure!(
            num(child, "X", 0i16)? == 0,
            "横排子项由容器计算 X，子项的 X 应为 0"
        );
        let start = page.widgets.len();
        parse_child(child, index, (0, 0), location, depth + 1, page)?;
        ensure!(start < page.widgets.len(), "横排子项没有可见内容");
        cells.push(start..page.widgets.len());
    }
    let images = Images::for_page(page, None)?;
    ensure!(!cells.is_empty(), "横排至少需要一个子控件");
    let mut gap = 0i32;
    let mut used = 0i32;
    let mut left = vec![];
    for cell in &cells {
        let w = &page.widgets[cell.start];
        let cell = (|| -> Result<i32> {
            let read = |f: &str| -> Result<i32> {
                ensure!(!f.contains("{color}"), "含可变配色的横排子项请给出 Width");
                Ok(i32::from(images.picture(f)?.width))
            };
            match &w.kind {
                Kind::Static { .. }
                | Kind::SystemText(_)
                | Kind::Atlas { .. }
                | Kind::Animation { .. }
                | Kind::Progress { .. }
                | Kind::Digits { .. }
                    if w.size.0 != 0 =>
                {
                    Ok(i32::from(w.size.0))
                }
                Kind::Static { file, .. } => read(file),
                Kind::Atlas { files, .. } | Kind::Animation { files, .. } => read(&files[0]),
                Kind::Digits {
                    files,
                    digits,
                    spacing,
                    suffix,
                    ..
                } => {
                    let n = i32::from(*digits);
                    Ok(n * read(&files[0])?
                        + (n - 1) * i32::from(*spacing)
                        + suffix.as_deref().map(read).transpose()?.unwrap_or(0))
                }
                Kind::Progress { .. } => bail!("横排中的进度控件需要明确指定 Width"),
                _ => bail!("不支持的横排子项"),
            }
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
    let base = i32::from(pos.0) + free * i32::from(align) / 2;
    for (cell, offset) in cells.into_iter().zip(left) {
        for w in &mut page.widgets[cell] {
            w.x = (base + offset + i32::from(w.x))
                .try_into()
                .context("横排子项的 X 溢出")?;
            w.y = pos.1.checked_add(w.y).context("横排子项的 Y 溢出")?;
        }
    }
    Ok(())
}
