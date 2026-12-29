//! On stock displays the dash used for "no reading" is also the minus
//! glyph. Keep the native number, make just this cell transparent, and
//! show the sign (and any unit) with ordinary selectors driven by the
//! same value. Only the number of digits changes their positions.
use super::{FrameMap, ImageRef, Kind, Page, Rule};
use crate::engine::{
    assets::Inputs,
    model::{Binding, DigitRun, Turn, Widget},
};
use anyhow::{Context, Result, ensure};
use std::collections::BTreeSet;

impl Page {
    pub(in crate::engine) fn prepare_numbers(&mut self, inputs: &Inputs) -> Result<()> {
        let mut widgets = std::mem::take(&mut self.widgets);
        self.numbers(&mut widgets, inputs)?;
        self.widgets = widgets;
        Ok(())
    }

    fn numbers(&mut self, widgets: &mut Vec<Widget>, inputs: &Inputs) -> Result<()> {
        let mut masks = false;
        for w in widgets.iter_mut() {
            match &mut w.kind {
                Kind::Group { children, .. } => self.numbers(children, inputs)?,
                Kind::Digits(run) => {
                    // Without the sign slot the native renderer can keep
                    // the previous number when a negative sample arrives.
                    // Check before replacing a missing glyph with a mask.
                    let code = run.source.code;
                    if Binding::is_temperature(code)
                        || matches!(code, [0x18, 0x31] | [0x08 | 0x60 | 0x68, 0x42])
                    {
                        ensure!(
                            run.files.len() >= 11,
                            "{} 数据源 {:02X}{:02X} 可能为负，需要第 11 张负号图（minus），否则负值可能保留上次读数",
                            w.location,
                            code[0],
                            code[1]
                        );
                    }
                    masks |= run.hide_missing;
                }
                _ => {}
            }
        }
        if !masks {
            return Ok(());
        }
        for mut w in std::mem::take(widgets) {
            let layers = match &mut w.kind {
                Kind::Digits(run) if run.hide_missing => self
                    .symbols(run, w.x, inputs)
                    .with_context(|| w.location.clone())?,
                _ => vec![],
            };
            for layer in layers {
                layer
                    .emit(&w, widgets)
                    .with_context(|| w.location.clone())?;
            }
            widgets.push(w);
        }
        Ok(())
    }

    fn symbols(&mut self, run: &mut DigitRun, x: i16, inputs: &Inputs) -> Result<Vec<Symbol>> {
        ensure!(
            run.decimals == 0 && run.source.rule == Rule::Always,
            "hide-missing 需要整数，不能与按单位隐藏组合"
        );
        ensure!(
            matches!(run.files.len(), 10 | 11),
            "隐藏无数据需要 10 张数字图片和可选的负号图"
        );
        let dimensions = |file: &ImageRef| self.dimensions(file, Some(inputs));
        let size = dimensions(&run.files[0])?;
        let unit_size = run.suffix.as_ref().map(dimensions).transpose()?;
        let unit_width = unit_size.map_or(0, |s| s.0);
        let anchor = run.anchor(x, size.0, unit_width)?;
        let rotation = Turn::from_tenths(run.angle)
            .context("hide-missing")?
            .map(|turn| (turn, anchor));
        let step = i32::from(size.0) + i32::from(run.spacing);
        ensure!(step > 0, "数字间距使负号或单位反向排列");
        let empty = self.empty_frame(size)?;
        let mut sign = if let Some(file) = run.files.get_mut(10) {
            let sign = std::mem::replace(file, empty.clone());
            Some(Symbol::new(sign, empty, run.source, size, rotation))
        } else {
            run.files.push(empty);
            None
        };
        let mut unit = if let (Some(size_unit), Some(file)) = (unit_size, &mut run.suffix) {
            ensure!(
                size.1 == size_unit.1,
                "隐藏无数据时单位应与数字等高，也可使用独立的 available 图片"
            );
            let empty = self.empty_frame(size_unit)?;
            let suffix = std::mem::replace(file, empty.clone());
            Some(Symbol::new(suffix, empty, run.source, size_unit, rotation))
        } else {
            None
        };
        // Negative runs include the sign. Leading-zero runs have one
        // fixed width. Match firmware centering even for an odd advance.
        for (start, cells) in magnitudes(run.digits) {
            let cells = if run.blanking { cells } else { run.digits };
            let advance = run.advance(cells, size.0, unit_width);
            let left = i32::from(anchor) - run.align.offset(advance);
            if let Some(sign) = &mut sign {
                sign.at(start, (start < 0).then_some(left));
            }
            if let Some(unit) = &mut unit {
                unit.at(start, Some(left + i32::from(cells) * step));
            }
        }
        Ok(sign.into_iter().chain(unit).collect())
    }
}

fn magnitudes(cells: u8) -> Vec<(i32, u8)> {
    let mut values = vec![(i32::MIN, cells.min(11))];
    for n in (2..cells.min(11)).rev() {
        values.push((1 - 10i32.pow(u32::from(n - 1)), n));
    }
    values.push((0, 1));
    for n in 1..cells.min(10) {
        values.push((10i32.pow(n.into()), n + 1));
    }
    values
}

struct Symbol {
    file: ImageRef,
    empty: ImageRef,
    binding: Binding,
    size: (u16, u16),
    rotation: Option<(Turn, i16)>,
    positions: Vec<(i32, Option<i32>)>,
}

impl Symbol {
    fn new(
        mut file: ImageRef,
        mut empty: ImageRef,
        binding: Binding,
        size: (u16, u16),
        rotation: Option<(Turn, i16)>,
    ) -> Self {
        if let Some((turn, _)) = rotation {
            file.turn(turn);
            empty.turn(turn);
        }
        Self {
            rotation,
            file,
            empty,
            binding,
            size,
            positions: vec![],
        }
    }
    fn at(&mut self, start: i32, x: Option<i32>) {
        if self
            .positions
            .last()
            .is_none_or(|&(_, previous)| x != previous)
        {
            self.positions.push((start, x));
        }
    }
    fn emit(self, owner: &Widget, out: &mut Vec<Widget>) -> Result<()> {
        let unique = self
            .positions
            .iter()
            .filter_map(|&(_, x)| x)
            .collect::<BTreeSet<_>>();
        for x in unique {
            let mut files = vec![];
            let mut starts = vec![];
            for &(start, at) in &self.positions {
                let file = if at == Some(x) {
                    &self.file
                } else {
                    &self.empty
                };
                if files.last() != Some(file) {
                    files.push(file.clone());
                    starts.push(start);
                }
            }
            let mapping = FrameMap::build(&mut files, starts, Some(self.empty.clone()))?;
            // Attached units and signs rotate around the native number's
            // alignment anchor, not around their individual cells.
            let (x, y, size) = if let Some((turn, anchor)) = self.rotation {
                let dx = i16::try_from(x - i32::from(anchor)).context("符号偏移量超出范围")?;
                let (u, v) = turn.origin((0, 0), (dx, 0), self.size)?;
                (
                    anchor.checked_add(u).context("符号 X 超出范围")?,
                    owner.y.checked_add(v).context("符号 Y 超出范围")?,
                    turn.size(self.size),
                )
            } else {
                (
                    i16::try_from(x).context("符号位置超出范围")?,
                    owner.y,
                    self.size,
                )
            };
            out.push(Widget {
                location: owner.location.clone(),
                name: String::new(),
                x,
                y,
                size,
                kind: Kind::Atlas {
                    files,
                    source: self.binding,
                    mapping,
                    rotation: None,
                },
            });
        }
        Ok(())
    }
}
