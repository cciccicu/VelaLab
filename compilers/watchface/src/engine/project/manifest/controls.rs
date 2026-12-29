use super::super::{
    super::model::{ArcMarker, Binding, Geometry, LineMarker, Pointer, Progress, Rule},
    Align, DigitRun, FrameMap, NumberOrigin, Rotation, source_code,
};
use super::*;
use crate::{
    ValueType,
    scale::{Limit, Scale},
};

// Unlike .fprj's byte string, the numeric source in a manifest is
// a 16-bit word, e.g. 1108 (hour) is stored as 08 11.
pub(super) fn code(value: &str) -> Result<[u8; 2]> {
    if let Some(entry) = crate::DATA_SOURCES
        .iter()
        .find(|e| e.manifest == Some(value) || e.name == value)
    {
        return source_code(entry.code, "source");
    }
    ensure!(
        value.len() == 4 && value.bytes().all(|c| c.is_ascii_hexdigit()),
        "无法识别数据源 {value:?}，请查 sources 的 manifest 或 name 列，或填写四位十六进制字（如 1108 表示小时）"
    );
    Ok(u16::from_str_radix(value, 16)?.to_le_bytes())
}

fn numeric(n: Element<'_>, key: &str) -> Result<[u8; 2]> {
    let value = required(n, key)?;
    let id = code(value)?;
    ensure!(
        crate::sources::value_type(id) != Some(ValueType::Text),
        "{key}={value} 是文字数据源，请用 DataItemText"
    );
    Ok(id)
}

pub(super) fn alignment(n: Element<'_>) -> Result<Align> {
    match n.attribute("align").unwrap_or("left") {
        "left" => Ok(Align::Start),
        "center" => Ok(Align::Center),
        "right" => Ok(Align::End),
        other => bail!("align={other:?} 应为 left、center 或 right"),
    }
}

pub(super) fn parameter(n: Element<'_>) -> Result<u16> {
    num(n, "parameter", 1000u16)
}

pub(super) fn degrees(n: Element<'_>, key: &str) -> Result<i16> {
    let raw = n.attribute(key).unwrap_or("0");
    let value = raw
        .parse::<f64>()
        .with_context(|| format!("{key}={raw:?} 应以度为单位"))?
        * 10.;
    ensure!(
        (-3600.0..=3600.0).contains(&value) && value.fract() == 0.0,
        "{key} 允许 -360..360 度，至多一位小数"
    );
    Ok(value as i16)
}

fn scale(n: Element<'_>) -> Result<Scale> {
    let low = if n.has_attribute("valueStartSource") {
        Limit::Source(numeric(n, "valueStartSource")?)
    } else {
        Limit::parse(n.attribute("valueStart").unwrap_or("0"), "valueStart")?
    };
    let span = if n.has_attribute("valueRangeSource") {
        Limit::Source(numeric(n, "valueRangeSource")?)
    } else {
        let Limit::Value(v) = Limit::parse(required(n, "valueRange")?, "valueRange")? else {
            unreachable!()
        };
        ensure!(v > 0, "valueRange 必须大于零");
        Limit::Span(v)
    };
    Ok(Scale(low, span))
}

impl Resources<'_> {
    pub(super) fn control(&mut self, n: Element<'_>) -> Result<Kind> {
        if n.has_tag_name("DataItemText") {
            return super::text::label(n, self.selection.profile);
        }
        let fields: &[&str] = match n.tag_name().name() {
            "DataItemImageNumber" => &[
                "totalDigits",
                "decimalDigits",
                "leadingZero",
                "trailingZero",
                "decimalOffsetX",
                "space",
                "unitIcon",
            ],
            "DataItemImageValues" => &[],
            "DataItemPointer" => &["pivotX", "pivotY", "angleStart", "angleRange"],
            "DataItemArcProgressBar" => &[
                "bg",
                "pivotX",
                "pivotY",
                "angleStart",
                "angleRange",
                "barWidth",
                "barRadius",
                "endingStyle",
                "indicatorImage",
                "indicatorRadius",
            ],
            "DataItemLineProgressBar" => &[
                "bg",
                "startX",
                "startY",
                "endX",
                "endY",
                "barWidth",
                "endingStyle",
                "indicatorImage",
                "offsetX",
                "offsetY",
            ],
            _ => bail!("不支持的控件"),
        };
        let mut keys = vec![
            "name",
            "source",
            "ref",
            "align",
            "parameter",
            "renderRule",
            "rotation",
            "supportRecolor",
        ];
        if !n.has_tag_name("DataItemImageNumber") && !n.has_tag_name("DataItemImageValues") {
            keys.extend([
                "valueStart",
                "valueRange",
                "valueStartSource",
                "valueRangeSource",
            ]);
        }
        keys.extend(fields);
        validate(
            n,
            &keys,
            if n.has_tag_name("DataItemImageValues") {
                &["Param"]
            } else {
                &[]
            },
        )?;
        let source = numeric(n, "source")?;
        let image = required(n, "ref")?;
        let align = alignment(n)?;
        let interval = parameter(n)?;
        let support = Some(flag(n, "supportRecolor")?);
        let angle = degrees(n, "rotation")?;
        let rule = match n.attribute("renderRule").unwrap_or("alwaysShow") {
            "alwaysShow" => Rule::Always,
            "hideWhenOutRange" if n.has_tag_name("DataItemPointer") => Rule::InRange,
            "hideWhenUnitMismatch"
                if matches!(
                    n.tag_name().name(),
                    "DataItemImageNumber" | "DataItemArcProgressBar" | "DataItemLineProgressBar"
                ) =>
            {
                Rule::MatchUnit
            }
            other => bail!("此控件不支持 renderRule={other:?}"),
        };
        // Numbers and hands default to one second. For other controls
        // let firmware pick the cadence unless the author requested one.
        let timed = n.has_attribute("parameter")
            || n.has_tag_name("DataItemImageNumber")
            || n.has_tag_name("DataItemPointer");
        let binding = Binding::new(source, rule, timed.then_some(interval))?;
        if n.has_tag_name("DataItemImageNumber") {
            let files = self.list(image, support)?;
            self.count += files.len();
            let digits = num(n, "totalDigits", 0u8)?;
            let decimals = num(n, "decimalDigits", 0u8)?;
            ensure!((1..=15).contains(&digits), "totalDigits 应为 1..15");
            ensure!(
                decimals == 0
                    || (decimals <= 2
                        && (decimals + 2..=15).contains(&digits)
                        && files.len() == 12
                        && crate::sources::value_type(source) != Some(ValueType::Integer)),
                "小数需要小数数据源、12 帧字形以及足够的 totalDigits"
            );
            let trailing_zero = flag(n, "trailingZero")?;
            ensure!(
                !trailing_zero || decimals != 0,
                "trailingZero 需要 decimalDigits"
            );
            return Ok(Kind::Digits(DigitRun {
                hide_missing: false,
                files,
                source: binding,
                trailing_zero,
                digits,
                decimals,
                align,
                angle,
                suffix: n.attribute("unitIcon").map(|s| self.image(s)).transpose()?,
                spacing: num(n, "space", 0)?,
                blanking: !flag(n, "leadingZero")?,
                origin: NumberOrigin::Anchor,
                point_spacing: num(n, "decimalOffsetX", 0)?,
            }));
        }
        ensure!(align == Align::Start, "此控件仅确认 align=left");
        if n.has_tag_name("DataItemImageValues") {
            let mut files = self.list(image, support)?;
            self.count += files.len();
            let mut values = vec![];
            for p in children(n, "Param") {
                validate(p, &["value"], &[])?;
                values.push(parse::<i32>(required(p, "value")?, "Param.value")?);
            }
            if !values.is_empty() {
                ensure!(
                    values.len() == files.len(),
                    "Param 数量应与图集的 {} 帧一致",
                    files.len()
                );
            }
            let mapping = FrameMap::build(&mut files, values, None)?;
            ensure!(
                angle == 0 || (angle % 10 == 0 && source != [0, 0]),
                "图集旋转需要非零数据源和整数度"
            );
            let rotation = (angle != 0).then_some(Rotation {
                degrees: angle / 10,
                pivot: Some((0, 0)),
            });
            return Ok(Kind::Atlas {
                files,
                source: binding,
                mapping,
                rotation,
            });
        }
        ensure!(angle == 0, "请使用 angleStart 而非 rotation 设置起始角度");
        let scale = scale(n)?;
        let foreground = self.single(image, support)?;
        let pivot = || Ok::<_, anyhow::Error>((num(n, "pivotX", 0)?, num(n, "pivotY", 0)?));
        let sweep = || {
            let angle = degrees(n, "angleRange")?;
            ensure!(angle != 0, "angleRange 不能为零");
            Ok::<_, anyhow::Error>(angle)
        };
        if n.has_tag_name("DataItemPointer") {
            return Ok(Kind::Pointer(
                Pointer {
                    file: foreground,
                    source: binding,
                    scale,
                    start_tenths: degrees(n, "angleStart")?,
                    sweep_tenths: sweep()?,
                    pivot: pivot()?,
                }
                .checked()?,
            ));
        }
        let thickness = num(n, "barWidth", 0)?;
        let round = match n.attribute("endingStyle").unwrap_or("normal") {
            "round" => true,
            "normal" => false,
            other => bail!("未知 endingStyle={other:?}"),
        };
        let marker = n
            .attribute("indicatorImage")
            .map(|name| self.image(name))
            .transpose()?;
        ensure!(
            marker.is_some()
                || ["indicatorRadius", "offsetX", "offsetY"]
                    .iter()
                    .all(|k| !n.has_attribute(*k)),
            "缺少 indicatorImage"
        );
        ensure!(thickness > 0 || marker.is_some(), "进度条宽度无效");
        let geometry = if n.has_tag_name("DataItemLineProgressBar") {
            let start = (num(n, "startX", 0)?, num(n, "startY", 0)?);
            let end = (num(n, "endX", 0)?, num(n, "endY", 0)?);
            ensure!(end != start, "进度线起点和终点重合");
            let offset = (num(n, "offsetX", 0)?, num(n, "offsetY", 0)?);
            Geometry::Line {
                start,
                end,
                marker: marker.map(|image| LineMarker { image, offset }),
            }
        } else {
            let radius = num(n, "barRadius", 0)?;
            ensure!(radius > 0, "圆弧半径无效");
            let indicator = num(n, "indicatorRadius", radius)?;
            Geometry::Arc {
                center: pivot()?,
                radius,
                start_tenths: degrees(n, "angleStart")?,
                sweep_tenths: sweep()?,
                marker: marker.map(|image| ArcMarker {
                    image,
                    radius: indicator,
                }),
            }
        };
        let background = n.attribute("bg").map(|s| self.image(s)).transpose()?;
        Ok(Kind::Progress(Progress {
            source: binding,
            foreground,
            background,
            scale,
            geometry,
            thickness,
            round,
        }))
    }
}
