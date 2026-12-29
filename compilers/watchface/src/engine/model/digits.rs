use super::{Align, Binding, ImageRef, Page};
use anyhow::{Context, Result, ensure};

/// The firmware uses slot 10 for minus and 11 for the decimal point.
/// Clocks and calendar dates also work with a digits-only subset.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::engine) enum DigitSet {
    Clock,
    Integer,
    Decimal,
}

impl DigitSet {
    pub fn select(decimal: bool, mut codes: impl Iterator<Item = [u8; 2]>) -> Self {
        if decimal {
            Self::Decimal
        } else if codes.all(|code| {
            crate::sources::clock(code)
                && crate::sources::value_type(code) == Some(crate::ValueType::Integer)
        }) {
            Self::Clock
        } else {
            Self::Integer
        }
    }

    pub fn chars(self, font: &impl ab_glyph::Font) -> &'static str {
        match self {
            Self::Decimal => "0123456789-.",
            Self::Clock if font.glyph_id('-').0 == 0 => "0123456789",
            _ => "0123456789-",
        }
    }
}

/// EasyFace anchors the maximum run's left edge, a manifest supplies
/// the alignment point directly (independent of the suffix width).
#[derive(Clone, PartialEq)]
pub(in crate::engine) enum NumberOrigin {
    LeftEdge,
    Anchor,
}

#[derive(Clone, PartialEq)]
pub(in crate::engine) struct DigitRun {
    pub files: Vec<ImageRef>,
    pub source: Binding,
    pub digits: u8,
    pub hide_missing: bool,
    pub decimals: u8,
    pub suffix: Option<ImageRef>,
    pub align: Align,
    pub spacing: i8,
    pub point_spacing: i8,
    pub blanking: bool,
    pub trailing_zero: bool,
    pub angle: i16,
    pub origin: NumberOrigin,
}

impl DigitRun {
    /// EasyFace positions the unspaced maximum run, including its unit.
    /// Other inputs have already supplied the alignment anchor.
    pub fn anchor(&self, x: i16, glyph: u16, unit: u16) -> Result<i16> {
        match self.origin {
            NumberOrigin::Anchor => Ok(x),
            NumberOrigin::LeftEdge => {
                let span = i32::from(glyph) * i32::from(self.digits) + i32::from(unit);
                i16::try_from(i32::from(x) + self.align.offset(span)).context("对齐后的 X 坐标溢出")
            }
        }
    }

    /// A single tens column need not carry glyphs that can never occur.
    pub fn check_sheet(code: [u8; 2], digits: u8, decimals: u8, count: usize) -> Result<()> {
        let min_frames = if decimals > 0 {
            12
        } else {
            1 + usize::from(crate::sources::last_index(code).unwrap_or(9).min(9))
        };
        ensure!(
            (1..=15).contains(&digits)
                && decimals <= 2
                && (decimals == 0 || digits >= decimals + 2),
            "数字格数应为 1..15，小数应保留 1 或 2 位并留出整数位和小数点"
        );
        ensure!(
            (min_frames..=12).contains(&count),
            "数字图集需要 {min_frames}..12 帧"
        );
        Ok(())
    }

    /// A suffix follows the same inter-cell gap as the digits.
    pub fn advance(&self, cells: u8, glyph: u16, unit: u16) -> i32 {
        let cells = i32::from(cells);
        let gaps = cells - 1 + i32::from(unit != 0);
        let point = if self.decimals == 0 {
            0
        } else {
            i32::from(self.point_spacing)
        };
        i32::from(glyph) * cells + i32::from(self.spacing) * gaps + i32::from(unit) + point
    }

    /// Maximum advance for the reserved cells, including inter-cell
    /// gaps and a unit. The visible number may be shorter at runtime.
    pub fn measure(&self, size: impl Fn(&ImageRef) -> Result<(u16, u16)>) -> Result<(u16, u16)> {
        let (w, h) = size(self.files.first().context("数字图集为空")?)?;
        let (sw, sh) = self
            .suffix
            .as_ref()
            .map(size)
            .transpose()?
            .unwrap_or_default();
        let full = self.advance(self.digits, w, sw);
        ensure!(
            (1..=65535).contains(&full),
            "数字宽度 {full} 超出范围，请核对位数和间距"
        );
        Ok((full as u16, h.max(sh)))
    }
}

impl Page {
    // The firmware adds this signed offset once, immediately before
    // the decimal point. For a generated glyph, use its transparent
    // margin. Imported bitmaps retain their author's original spacing.
    pub fn point_spacing(&self, files: &[ImageRef]) -> i8 {
        let Some(ImageRef::Generated(id, _)) = files.get(11) else {
            return 0;
        };
        let Some(pic) = self.rendered.get_index(*id) else {
            return 0;
        };
        let width = usize::from(pic.width);
        let margin = pic
            .rgba
            .chunks_exact(4)
            .enumerate()
            .filter(|(_, p)| p[3] != 0)
            .map(|(i, _)| (i % width).min(width - 1 - i % width))
            .min()
            .unwrap_or(0);
        -(margin.saturating_sub(1).min(i8::MAX as usize) as i8)
    }
}
