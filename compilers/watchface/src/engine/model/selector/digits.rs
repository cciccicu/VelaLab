//! Use the original glyphs as live selector frames, one track per
//! occupied horizontal position. No full strings are rasterized.
use super::{ImageRef, Part, Placement, Rule, sheet};
use crate::{engine::model::DigitRun, sources::last_index};
use anyhow::{Context, Result, ensure};

impl DigitRun {
    pub(super) fn can_select_glyphs(&self) -> bool {
        self.source.rule == Rule::Always
            && self.angle == 0
            && self.decimals == 0
            && last_index(self.source.code).is_some()
    }

    // With no sample the renderer draws up to two dashes, or a
    // single zero on a ten-frame sheet, even with padding enabled.
    fn indexes(&self, sample: Option<u8>) -> Result<Vec<usize>> {
        let Some(value) = sample else {
            return Ok(if self.files.len() > 10 {
                vec![10; usize::from(self.digits.min(2))]
            } else {
                vec![0]
            });
        };
        let width = usize::from(self.digits);
        let count = if self.blanking { 0 } else { width };
        let text = format!("{value:0count$}");
        ensure!(
            text.len() <= width,
            "数字 {value} 超过 {width} 格，固件会显示全 8，请增加位数或缩小分支范围"
        );
        Ok(text.bytes().map(|b| usize::from(b - b'0')).collect())
    }
}

impl<'a> Part<'a, '_> {
    pub(super) fn digits(
        &mut self,
        run: &'a DigitRun,
        dimensions: impl Fn(&ImageRef) -> Result<(u16, u16)>,
    ) -> Result<()> {
        let last = last_index(run.source.code).context("数据源没有有限的数字范围")?;
        DigitRun::check_sheet(run.source.code, run.digits, 0, run.files.len())?;
        let glyph = sheet(&run.files, &dimensions)?;
        let unit = run
            .suffix
            .as_ref()
            .map(dimensions)
            .transpose()?
            .unwrap_or_default();
        ensure!(
            unit.0 == 0 || glyph.1 == unit.1,
            "状态图层的单位与数字需等高"
        );
        let anchor = i32::from(run.anchor(self.owner.x, glyph.0, unit.0)?);
        let step = i32::from(glyph.0) + i32::from(run.spacing);
        ensure!(step > 0, "状态图层的数字间距使数字反向排列");
        let missing = (self.otherwise && !run.hide_missing).then_some(None);
        for sample in (0..=last).map(Some).chain(missing) {
            let value = i32::from(sample.unwrap_or(0));
            if sample.is_some()
                && !self
                    .ranges
                    .iter()
                    .any(|r| super::intersect(self.column, r, &(value..value + 1)).is_some())
            {
                continue;
            }
            let indexes = run.indexes(sample)?;
            let advance = run.advance(indexes.len() as u8, glyph.0, unit.0);
            let mut x = anchor - run.align.offset(advance);
            let cells = indexes.iter().map(|i| (&run.files[*i], glyph));
            for (file, size) in cells.chain(run.suffix.as_ref().map(|f| (f, unit))) {
                let place = Placement {
                    x: x.try_into().context("字形位置超出范围")?,
                    interval: run.source.interval,
                    ..Placement::new(self.owner, size)
                };
                self.paint(place, sample.map(|_| value..value + 1), file);
                x += step;
            }
        }
        Ok(())
    }
}
