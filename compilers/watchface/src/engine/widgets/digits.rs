use super::{Builder, WIDGET, Widget, property, put16, put32};
use crate::engine::model::{Align, DigitRun};
use anyhow::Result;

impl Builder<'_> {
    pub(super) fn digit_run(&mut self, w: &Widget, run: &DigitRun) -> Result<(i16, u32)> {
        let DigitRun {
            files,
            source,
            digits,
            decimals,
            suffix,
            align,
            spacing,
            blanking,
            trailing_zero,
            angle,
            point_spacing,
            ..
        } = run;
        let atlas = self.list(files)?;
        let unit = suffix
            .as_ref()
            .map(|f| self.texture(std::slice::from_ref(f), super::TextureRole::Image))
            .transpose()?;
        let x = run.anchor(w.x, atlas.width, unit.map_or(0, |im| im.width))?;
        let mut data = property(20, source, 0x10, atlas.id);
        if self.format.extended() && source.interval == 0 {
            put16(&mut data, 6, 1000);
        }
        data[2] = *digits | (*decimals << 4);
        data[3] |= match align {
            Align::Start => 1,
            Align::Center => 2,
            Align::End => 0,
        } | if *blanking { 0 } else { 4 }
            | if *trailing_zero { 8 } else { 0 };
        if *decimals != 0 {
            data[12] = *point_spacing as u8;
        }
        data[13] = *spacing as u8;
        put16(&mut data, 14, *angle as u16);
        if let Some(image) = unit {
            put32(&mut data, 16, image.id);
            self.units += 1;
        }
        let widget = self.layout.push(WIDGET, data)?;
        Ok((x, widget))
    }
}
