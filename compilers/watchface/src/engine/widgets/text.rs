use crate::{
    engine::{
        layout::{put16, put32},
        model::{FieldFormat, Segment, SystemText, TextRun, Weight},
    },
    profiles,
    typography::Area,
};
use anyhow::{Context, Result, ensure};
impl SystemText {
    pub(in crate::engine) fn encode(&self, weights: Option<profiles::Weights>) -> Result<Vec<u8>> {
        let mut data = vec![0; 48];
        put16(&mut data, 6, self.interval_ms);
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
        // Four weight bits cross a byte boundary. Signed tracking starts at bit 10.
        let style = u32::from(self.font as u8)
            | u32::from(weight) << 6
            | u32::from(self.spacing as u8) << 10;
        put32(&mut data, 13, style);
        data[16] = (self.overflow.unwrap_or_default() as u8) << 3 | self.align as u8;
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
        let args: Vec<_> = self.sources().collect();
        let mut format = String::new();
        for run in &self.runs {
            run.append_to(&mut format, !args.is_empty());
        }
        ensure!(
            (1..=255).contains(&format.len()) && args.len() <= 16,
            "系统文字格式应为 1..255 个 UTF-8 字节，最多 16 个替换位置"
        );
        data[44] = format.len() as u8;
        data[45] = args.len() as u8;
        data.extend_from_slice(format.as_bytes());
        data.extend_from_slice(args.as_flattened());
        Ok(data)
    }
}

impl TextRun {
    /// Only curved labels consume the native #RRGGBB ...# syntax.
    fn append_to(&self, format: &mut String, dynamic: bool) {
        if let Some(color) = self.color {
            format.push_str(&format!("#{color:06x} "));
        }
        for part in &self.parts {
            match part {
                Segment::Text(s) if dynamic => format.push_str(&s.replace('%', "%%")),
                Segment::Text(s) => format.push_str(s),
                Segment::Value(_, spec) => match spec {
                    FieldFormat::Text => format.push_str("%s"),
                    FieldFormat::Integer => format.push_str("%d"),
                    FieldFormat::Padded(n) => format.push_str(&format!("%0{n}d")),
                    FieldFormat::Decimal(n) => format.push_str(&format!("%.{n}f")),
                },
            }
        }
        if self.color.is_some() {
            format.push('#');
        }
    }
}

/// A length for each enabled locale followed by concatenated UTF-8,
/// without terminators or padding. Slot order is independent of XML order.
impl crate::engine::model::Translations {
    pub(in crate::engine) fn encode(&self) -> Vec<u8> {
        let mask = self
            .values
            .iter()
            .fold(0u64, |mask, (slot, _)| mask | (1 << slot));
        let mut out = mask.to_le_bytes().to_vec();
        for (_, text) in &self.values {
            out.extend_from_slice(&(text.len() as u32).to_le_bytes());
        }
        for (_, text) in &self.values {
            out.extend_from_slice(text.as_bytes());
        }
        out
    }
}
