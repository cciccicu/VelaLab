use crate::{
    profiles,
    typography::{Area, Overflow},
};
use anyhow::{Result, bail, ensure};
#[derive(Clone, Copy, PartialEq)]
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

/// Resolved in visual order, including repeated or reordered fields.
#[derive(Clone, PartialEq)]
pub(in crate::engine) enum Segment {
    Text(String),
    Value([u8; 2], FieldFormat),
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::engine) enum FieldFormat {
    Text,
    Integer,
    Padded(u8),
    Decimal(u8),
}

/// Vela's named families select firmware fonts. Some firmware builds map
/// several of them to the same fallback. Preserve the requested family.
/// Font 4 has fixed digit advances but no general alphabet.
#[derive(Clone, Copy, PartialEq)]
#[repr(u8)]
pub(in crate::engine) enum SystemFont {
    MiSansLatin = 0,
    MiSansW = 1,
    MiSansTc = 2,
    Mixed = 3,
    Digits = 4,
    NotoSans = 5,
}

impl SystemFont {
    pub fn read(id: u8) -> Result<Self> {
        Ok(match id {
            0 => Self::MiSansLatin,
            1 => Self::MiSansW,
            2 => Self::MiSansTc,
            3 => Self::Mixed,
            4 => Self::Digits,
            5 => Self::NotoSans,
            _ => bail!("未确认的系统字体编号 {id}"),
        })
    }

    pub fn named(name: &str) -> Option<Self> {
        match name {
            "misanslatin" => Some(Self::MiSansLatin),
            "misansw" => Some(Self::MiSansW),
            "misanstc" => Some(Self::MiSansTc),
            "system" | "misans" => Some(Self::Mixed),
            "system-digits" => Some(Self::Digits),
            "notosans" => Some(Self::NotoSans),
            _ => None,
        }
    }
}

/// A run shares its typeface and placement with the rest of the label.
/// An optional ink overrides the default for this run alone.
#[derive(Clone, PartialEq)]
pub(in crate::engine) struct TextRun {
    pub color: Option<u32>,
    pub parts: Vec<Segment>,
}

impl TextRun {
    pub fn plain(parts: Vec<Segment>) -> Self {
        Self { color: None, parts }
    }
}

#[derive(Clone, PartialEq)]
pub(in crate::engine) struct SystemText {
    pub font: SystemFont,
    pub interval_ms: u16,
    pub rgba: [u8; 4],
    pub size: u8,
    pub align: super::Align,
    pub area: Area,
    pub weight: Weight,
    pub spacing: i8,
    pub overflow: Overflow,
    pub runs: Vec<TextRun>,
}

impl SystemText {
    /// The renderer allocates a full line height around a curved
    /// baseline. 1358/1024, rounded to pixels, agrees with the measured
    /// bounds for sizes 12..96 on both o66 and q63, including bold.
    pub fn arc_margin(size: u16) -> u16 {
        ((u32::from(size) * 1358 + 512) / 1024) as u16
    }

    fn parts(&self) -> impl Iterator<Item = &Segment> {
        self.runs.iter().flat_map(|run| &run.parts)
    }

    pub fn sources(&self) -> impl Iterator<Item = [u8; 2]> + '_ {
        self.parts().filter_map(|s| match s {
            Segment::Value(code, _) => Some(*code),
            _ => None,
        })
    }
    pub fn checked(self, profile: &profiles::Profile) -> Result<Self> {
        ensure!(self.size != 0, "系统文字字号应为 1..255");
        // o66 and n62s consume only the low four bits of the argument count:
        // 16 prints the literal format and 17 substitutes just the first field.
        ensure!(
            self.sources().count() <= 15,
            "一条系统文字最多 15 个动态字段，重复引用也计数，请拆成多条文字"
        );
        if self.font == SystemFont::Digits {
            for part in self.parts() {
                match part {
                    Segment::Text(text) => {
                        // MiSansF contains symbols such as ℃, ‰ and ±. Its
                        // punctuation varies by firmware and font weight.
                        if let Some(ch) = text
                            .chars()
                            .find(|&c| c.is_ascii_alphabetic() || ('一'..='\u{9fff}').contains(&c))
                        {
                            bail!(
                                "system-digits 缺少字符 {ch:?}，中英文请改用 system 或单独的单位标签"
                            );
                        }
                    }
                    Segment::Value(_, FieldFormat::Text) => {
                        bail!("system-digits 不支持字符串数据源")
                    }
                    Segment::Value(..) => {}
                }
            }
        }
        match self.area {
            Area::Bounds {
                width,
                height,
                line_gap,
                ..
            } => {
                ensure!(width < 1023 && height < 1023, "系统文字宽高应小于 1023");
                ensure!(
                    self.overflow == Overflow::Dots || width > 0,
                    "指定长文字处理方式需要明确宽度"
                );
                ensure!(
                    line_gap == 0 || self.overflow == Overflow::Wrap,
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
                    "当前目标不支持可靠的系统弧形文字，请用本地字体或直排文字"
                );
                ensure!(
                    (1..=1023).contains(&radius) && sweep_tenths != 0,
                    "系统弧形文字半径应为 1..1023，角度跨度不能为零"
                );
                ensure!(self.overflow == Overflow::Dots, "弧形文字仅支持 dots");
            }
        }
        Ok(self)
    }

    pub fn check_features(&self, selection: profiles::Selection) -> Result<()> {
        use profiles::Feature;
        if self.font == SystemFont::Digits {
            selection.check(Feature::SystemDigits)?;
        }
        if let Area::Bounds { angle_tenths, .. } = self.area {
            if angle_tenths != 0 {
                selection.check(Feature::RotatedText)?;
            }
            match self.overflow {
                Overflow::Dots => {}
                Overflow::Wrap => selection.check(Feature::Wrap)?,
                _ => selection.check(Feature::Overflow)?,
            }
        }
        Ok(())
    }
}

/// Text stays in author language slots until a particular directory
/// needs a localized title or a group needs a name resource.
#[derive(Clone, PartialEq)]
pub(in crate::engine) struct Translations {
    pub values: Vec<(usize, String)>,
}
impl Translations {
    pub fn collect<'a>(
        mut value: impl FnMut(&str) -> Option<&'a str>,
        limit: usize,
    ) -> Result<Self> {
        let mut values = Vec::new();
        for (slot, code) in crate::locales::LANGUAGES.iter().enumerate() {
            if let Some(text) = value(code) {
                ensure!(
                    !text.trim().is_empty()
                        && text.len() <= limit
                        && !text.chars().any(char::is_control),
                    "lang-{code} 需要 1..{limit} 个 UTF-8 字节的单行文字"
                );
                values.push((slot, text.to_owned()));
            }
        }
        ensure!(
            values.first().is_some_and(|(slot, _)| *slot == 0),
            "缺少默认名称"
        );
        Ok(Self { values })
    }
}
