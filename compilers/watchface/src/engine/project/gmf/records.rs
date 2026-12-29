//! The extraProp7 table describes controls with no editable top-level
//! counterpart. Never copy source record numbers into a new watchface.
use super::{
    tables::{Reader, bytes},
    *,
};
use crate::{
    engine::model::Rule,
    runtime::property::{self, Property, Storage},
};

pub(super) fn live(code: [u8; 2], interval: u16, match_unit: bool) -> Result<Binding> {
    let rule = if match_unit {
        Rule::MatchUnit
    } else {
        Rule::Always
    };
    Binding::new(code, rule, (interval != 0).then_some(interval))
}

impl Element {
    // The structured maxValue exported by Mi8WfBinTool is byte 17,
    // not the upper endpoint. For example, 0..10000 appears as 16.
    // Use the full scale only while the author hasn't changed that byte.
    pub fn pointer_scale(&self, source: &mut Binding, maximum: i32) -> Result<Scale> {
        if let Some(data) = self.cache_bytes()
            && let Ok(Property::Pointer {
                range,
                hide_outside,
                ..
            }) = property::decode(&data, Storage::Indexed, |_| bail!("指针没有图集"))
        {
            if hide_outside {
                source.rule = Rule::InRange;
            }
            if maximum == i32::from(data[17]) {
                return Ok(range);
            }
        }
        ensure!(maximum > 0, "指针 maxValue 应大于零");
        Ok(Scale(Limit::integer(0), Limit::integer(maximum)))
    }

    // Auxiliary values only. Incomplete caches must not invalidate a
    // control whose editable fields already describe it in full.
    fn cache_bytes(&self) -> Option<Vec<u8>> {
        bytes(self.prop7_raw.as_deref()?, self.prop7_length, 16 + 255 * 4).ok()
    }

    pub(super) fn cached(&self, frames: usize) -> Option<Property> {
        let data = self.cache_bytes()?;
        property::decode(&data, Storage::Indexed, |_| Ok(frames.try_into()?)).ok()
    }
}

impl Reader<'_, '_> {
    pub fn property(&mut self, index: u32) -> Result<Kind> {
        if let Some(control) = self.tables.controls.get(&index) {
            return self.control(control);
        }
        let raw = self
            .tables
            .props
            .get(&index)
            .with_context(|| format!("缺少 extraProp7[{index}]"))?;
        let data = bytes(raw, None, 16 + 255 * 4)?;
        if data.get(3) == Some(&0) {
            return self.label(&data);
        }
        let record = property::decode(&data, Storage::Indexed, |id| {
            Ok(self.atlas(id)?.len().try_into()?)
        })?;
        Ok(match record {
            Property::Digits {
                source,
                atlas,
                digits,
                decimals,
                alignment,
                spacing,
                point_spacing,
                match_unit,
                blanking,
                trailing_zero,
                attachment,
                angle,
                interval_ms,
            } => {
                let files = self.atlas(atlas)?.to_vec();
                DigitRun::check_sheet(source, digits, decimals, files.len())?;
                Kind::Digits(DigitRun {
                    hide_missing: false,
                    files,
                    source: live(source, interval_ms, match_unit)?,
                    align: alignment,
                    digits,
                    decimals,
                    spacing,
                    angle,
                    blanking,
                    trailing_zero,
                    origin: NumberOrigin::Anchor,
                    point_spacing,
                    suffix: attachment.map(|id| self.image(id)).transpose()?,
                })
            }
            Property::Selection {
                source,
                atlas,
                interval_ms,
                values,
                angle_degrees,
                missing_frame,
            } => lists::selection(
                live(source, interval_ms, false)?,
                self.atlas(atlas)?.to_vec(),
                values,
                angle_degrees,
                missing_frame.is_some(),
            )?,
            Property::Pointer {
                source,
                interval_ms,
                range,
                image,
                pivot,
                start_tenths,
                sweep_tenths,
                hide_outside,
            } => Kind::Pointer(
                Pointer {
                    source: Binding {
                        code: source,
                        interval: interval_ms,
                        rule: if hide_outside {
                            Rule::InRange
                        } else {
                            Rule::Always
                        },
                    },
                    file: self.image(image)?,
                    scale: range,
                    pivot: pivot.into(),
                    start_tenths,
                    sweep_tenths,
                }
                .checked()?,
            ),
            prop @ Property::Progress { .. } => self.bar(prop, None)?,
        })
    }

    pub fn label(&self, data: &[u8]) -> Result<Kind> {
        use crate::{
            engine::model::{SystemFont, SystemText, TextRun, Weight},
            typography::{Area, Overflow},
        };
        let label = crate::runtime::label::read(data)?;
        let selection = self.res.selection;
        let font = SystemFont::read(label.font_id)?;
        let weight = if label.weight_code == 1 {
            Weight::Default
        } else {
            let weights = selection.weights()?;
            match label.weight_code {
                n if n == weights.normal => Weight::Normal,
                n if n == weights.medium => Weight::Medium,
                n if n == weights.bold => Weight::Bold,
                n => bail!("目标未确认的系统字重编号 {n}"),
            }
        };
        let mut area = label.area;
        if let Area::Bounds { width, height, .. } = &mut area {
            // Native 1023 means the size is determined from the glyphs.
            if *width == 1023 {
                *width = 0;
            }
            if *height == 1023 {
                *height = 0;
            }
        }
        let [r, g, b] = label.color;
        let text = SystemText {
            font,
            interval_ms: label.interval_ms,
            rgba: [r, g, b, label.alpha],
            size: label.size,
            align: label.alignment,
            area,
            weight,
            spacing: label.spacing,
            overflow: (label.overflow != Overflow::Dots).then_some(label.overflow),
            runs: vec![TextRun::plain(super::super::fields::printf(
                &label.format,
                label.sources,
            )?)],
        };
        Ok(Kind::SystemText(text.checked(selection.profile)?))
    }

    // Mi8WfBinTool's widge_process exposes only the current source and
    // foreground. Its shape, limits, track and moving tip live in prop7Raw.
    pub fn exported_bar(&mut self, data: &[u8], code: [u8; 2], image: &str) -> Result<Kind> {
        let record = property::decode(data, Storage::Indexed, |_| bail!("进度记录不应引用图集"))?;
        let foreground = self.res.image(self.dir, image)?;
        self.bar(record, Some((code, foreground)))
    }

    fn bar(&mut self, record: Property, edited: Option<([u8; 2], ImageRef)>) -> Result<Kind> {
        let Property::Progress {
            source,
            interval_ms,
            match_unit,
            image,
            background,
            geometry,
            range,
            thickness,
            round,
        } = record
        else {
            bail!("widge_process 需要直线或圆弧进度记录")
        };
        let (source, foreground) = match edited {
            Some(pair) => pair,
            None => (source, self.image(image)?),
        };
        Ok(Kind::Progress(Progress {
            source: live(source, interval_ms, match_unit)?,
            foreground,
            background: background.map(|id| self.image(id)).transpose()?,
            scale: range,
            geometry: geometry.resolve(|id| self.image(id))?,
            round,
            thickness,
        }))
    }
}
