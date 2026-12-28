//! A firmware label has no atlas reference. Its source order follows the
//! placeholders after expansion, including repeated or reordered values.
use super::{Area as ProjectArea, Segment, THEME_NAMESPACE, Typesetting, digits};
use crate::{
    ValueType,
    engine::layout::{put16, put32},
    profiles, sources,
    typography::{Area, Overflow, Radial},
};
use anyhow::{Context, Result, bail, ensure};
use roxmltree::Node;

#[derive(Clone, Copy)]
pub(in crate::engine) enum Weight {
    Default,
    Normal,
    Medium,
    Bold,
}

impl Weight {
    pub fn parse(value: Option<&str>) -> Result<Self> {
        match value {
            None => Ok(Self::Default),
            Some("normal" | "regular") => Ok(Self::Normal),
            Some("medium") => Ok(Self::Medium),
            Some("bold" | "semibold" | "demibold") => Ok(Self::Bold),
            Some(other) => bail!("系统字重 {other:?} 未确认，请用 normal、medium 或 bold"),
        }
    }
}

pub(in crate::engine) struct SystemText {
    pub rgba: [u8; 4],
    pub size: u8,
    pub align: u8,
    pub area: Area,
    pub weight: Weight,
    pub spacing: i8,
    pub overflow: Option<Overflow>,
    pub format: String,
    pub args: Vec<[u8; 2]>,
}

impl SystemText {
    pub(super) fn new(
        n: Node<'_, '_>,
        style: Typesetting,
        device: u32,
        px: u16,
        rgba: [u8; 4],
        parts: Vec<Segment<'_>>,
    ) -> Result<Self> {
        let Typesetting {
            area,
            align,
            angle,
            spacing,
        } = style;
        let ext = |k| n.attribute((THEME_NAMESPACE, k));
        let weight = Weight::parse(ext("weight"))?;
        let overflow = ext("overflow").map(Overflow::parse).transpose()?;
        let area = match area {
            ProjectArea::Box(width, height) => {
                ensure!(ext("radial").is_none(), "v:radial 只用于弧形文字");
                let line_gap = super::parse(ext("line-gap").unwrap_or("0"), "v:line-gap")?;
                Area::Bounds {
                    width,
                    height,
                    angle_tenths: angle,
                    line_gap,
                }
            }
            ProjectArea::Arc {
                radius,
                start,
                sweep,
            } => {
                ensure!(ext("line-gap").is_none(), "弧形文字不能指定行距");
                Area::Arc {
                    radius,
                    start_tenths: start * 10,
                    sweep_tenths: sweep * 10,
                    vertical_align: Radial::parse(ext("radial"))?,
                }
            }
        };
        let mut format = String::new();
        let mut args = vec![];
        let dynamic = parts.iter().any(|s| matches!(s, Segment::Value(..)));
        for part in parts {
            match part {
                Segment::Text(literal) => {
                    if dynamic {
                        format.push_str(&literal.replace('%', "%%"));
                    } else {
                        format.push_str(literal);
                    }
                }
                Segment::Value(code, spec) => {
                    let kind = sources::value_type(code).with_context(|| {
                        format!(
                            "系统文字无法确认 {:02X}{:02X} 的数据类型，请用 sources 中的数据源",
                            code[0], code[1]
                        )
                    })?;
                    match (kind, spec) {
                        (ValueType::Text, None) => format.push_str("%s"),
                        (ValueType::Decimal, None | Some("F1")) => format.push_str("%.1f"),
                        (ValueType::Decimal, Some("F2")) => format.push_str("%.2f"),
                        (ValueType::Integer, None) => format.push_str("%d"),
                        (ValueType::Integer, Some(s)) => {
                            format.push_str(&format!("%0{}d", digits(s)?))
                        }
                        _ => bail!(
                            "此数据源不支持指定的格式。文字请用 {{0}}，小数请用 {{0:F1}} 或 {{0:F2}}"
                        ),
                    }
                    args.push(code);
                }
            }
        }
        Self {
            rgba,
            size: u8::try_from(px).context("系统文字字号 v:size 应为 12..96")?,
            align,
            area,
            weight,
            spacing,
            overflow,
            format,
            args,
        }
        .checked(profiles::profile(device)?)
    }

    pub fn checked(self, profile: &profiles::Profile) -> Result<Self> {
        ensure!((12..=96).contains(&self.size), "系统文字字号应为 12..96");
        match self.area {
            Area::Bounds {
                width,
                height,
                line_gap,
                ..
            } => {
                ensure!(width < 1023 && height < 1023, "系统文字宽高应小于 1023");
                ensure!(
                    self.overflow.is_none() || width > 0,
                    "指定长文字处理方式需要明确宽度"
                );
                ensure!(
                    line_gap == 0 || self.overflow == Some(Overflow::Wrap),
                    "行距需要 wrap 自动折行"
                );
            }
            Area::Arc {
                radius,
                sweep_tenths,
                ..
            } => {
                ensure!(
                    profile.system_arc_text,
                    "DeviceType={} 不支持可靠的系统弧形文字，请用本地字体或直排文字",
                    profile.device_type
                );
                ensure!(
                    (1..=512).contains(&radius) && sweep_tenths != 0,
                    "弧形文字半径应为 1..512，角度跨度不能为零"
                );
                ensure!(
                    self.overflow.is_none_or(|m| m == Overflow::Dots),
                    "弧形文字仅支持 dots"
                );
            }
        }
        ensure!(
            (1..=255).contains(&self.format.len()) && self.args.len() <= 16,
            "系统文字格式应为 1..255 个 UTF-8 字节，最多 16 个替换位置"
        );
        Ok(self)
    }

    pub fn features(&self, used: &mut profiles::Features) {
        used.rotated_text |= matches!(self.area,Area::Bounds{angle_tenths,..} if angle_tenths!=0);
        used.named_weight |= !matches!(self.weight, Weight::Default);
        if let (Area::Bounds { .. }, Some(mode)) = (self.area, self.overflow) {
            used.wrap |= mode == Overflow::Wrap;
            used.overflow |= mode != Overflow::Wrap;
        }
    }

    pub(in crate::engine) fn encode(&self, weights: Option<profiles::Weights>) -> Result<Vec<u8>> {
        let mut data = vec![0; 48];
        let [r, g, b, a] = self.rgba;
        // Measured on all seven renderers: 0 is opaque, 255 transparent.
        data[8..12].copy_from_slice(&[b, g, r, 255 - a]);
        data[12] = self.size;
        let weight = match self.weight {
            Weight::Default => 1,
            Weight::Normal => weights.context("未选择系统字重表")?.normal,
            Weight::Medium => weights.context("未选择系统字重表")?.medium,
            Weight::Bold => weights.context("未选择系统字重表")?.bold,
        };
        // Face #3 has both CJK and Latin glyphs. The four weight bits
        // cross a byte boundary; signed tracking starts at bit 10.
        let style = 3 | u32::from(weight) << 6 | u32::from(self.spacing as u8) << 10;
        put32(&mut data, 13, style);
        data[16] = (self.overflow.unwrap_or_default() as u8) << 3 | self.align;
        match self.area {
            Area::Bounds {
                width,
                height,
                angle_tenths,
                line_gap,
            } => {
                put16(&mut data, 24, angle_tenths as u16);
                let length = |v| if v == 0 { 1023 } else { u32::from(v) };
                put32(
                    &mut data,
                    20,
                    u32::from(line_gap) | (length(width) << 8) | (length(height) << 18),
                );
            }
            Area::Arc {
                radius,
                start_tenths,
                sweep_tenths,
                vertical_align,
            } => {
                data[16] |= 0x40;
                put16(&mut data, 20, radius | (vertical_align as u16) << 10);
                put16(&mut data, 24, start_tenths as u16);
                put16(&mut data, 26, sweep_tenths as u16);
            }
        }
        data[44] = self.format.len() as u8;
        data[45] = self.args.len() as u8;
        data.extend_from_slice(self.format.as_bytes());
        data.extend_from_slice(self.args.as_flattened());
        Ok(data)
    }
}
