//! Local typefaces are rasterized into constant images, equal-width
//! firmware digits and mapped states, all sharing a measured baseline.
mod columns;
mod curve;
mod raster;
use super::{
    assets::resolve,
    model::{
        Align, Binding, DigitRun, DigitSet, Direction, FieldFormat, Flow, FrameMap, Kind,
        NumberOrigin, Page, Segment, Shade, Visibility,
    },
    raster_font,
};
use ab_glyph::FontVec;
use anyhow::{Context, Result, bail, ensure};
pub(super) use curve::Area;
use indexmap::IndexSet;
use std::ops::Range;

// Budget the expanded text to be shaped, including each atlas variant.
const MAX_TEXT_BYTES: usize = 16 * 1024;

/// A list of words is a separate ordinal atlas. It never goes through
/// the firmware's printf formatter or multiplies the states of a neighbour.
pub(super) enum Fragment {
    Plain(Segment),
    Words([u8; 2], &'static [&'static str]),
}

impl From<Segment> for Fragment {
    fn from(segment: Segment) -> Self {
        Self::Plain(segment)
    }
}

pub(super) struct Label {
    pub width: u16,
    pub cells: Vec<Cell>,
    pub flow: Option<Flow>,
}

pub(super) struct Cell {
    pub x: i16,
    pub y: i16,
    pub kind: Kind,
}

impl Label {
    /// A label can lower to ordinary numbers, rotated digit columns,
    /// or a state atlas. Leave separators and other constant cells alone.
    pub fn refresh(&mut self, ms: u16) -> Result<()> {
        let mut live = false;
        for cell in &mut self.cells {
            let source = match &mut cell.kind {
                Kind::SystemText(label) => {
                    label.interval_ms = ms;
                    live = true;
                    continue;
                }
                Kind::Digits(DigitRun { source, .. }) | Kind::Atlas { source, .. } => source,
                _ => continue,
            };
            *source = Binding::new(source.code, source.rule, Some(ms))?;
            live = true;
        }
        ensure!(live, "refresh-ms 需要系统文字、动态数字或状态图集");
        Ok(())
    }

    /// In a padded expression the prefix, digits and suffix are separate
    /// cells. Drive all fixed ink from the same signal as the number.
    pub fn hide_missing(&mut self, page: &mut Page) -> Result<()> {
        let mut readings = self.cells.iter().filter_map(|cell| match &cell.kind {
            Kind::Digits(run) => Some(run.source.code),
            Kind::Atlas { source, .. } => Some(source.code),
            _ => None,
        });
        let code = readings.next().context("hide-missing 需要数字或状态图集")?;
        ensure!(
            readings.all(|id| id == code),
            "hide-missing 只能绑定同一个数据源，请将不同读数分开排版"
        );
        for cell in &mut self.cells {
            if let Kind::Static { file, button: None } = &cell.kind {
                cell.kind = page.conditional(file.clone(), Visibility::Available(code))?;
            } else {
                page.hide_missing(&mut cell.kind)?;
            }
        }
        Ok(())
    }

    pub fn single(width: u16, kind: Kind) -> Self {
        Self {
            width,
            cells: vec![Cell { x: 0, y: 0, kind }],
            flow: None,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Typesetting {
    pub area: Area,
    pub align: Align,
    pub angle: i16,
    pub spacing: i8,
}

impl Typesetting {
    pub fn system_area(
        self,
        line_gap: u8,
        radial: crate::typography::Radial,
    ) -> Result<crate::typography::Area> {
        use crate::typography::Area as Native;
        Ok(match self.area {
            Area::Box(width, height) => Native::Bounds {
                width,
                height,
                line_gap,
                angle_tenths: self.angle,
            },
            Area::Arc {
                radius,
                start_tenths,
                sweep_tenths,
            } => {
                ensure!(
                    line_gap == 0 && self.angle == 0,
                    "弧形文字不能同时指定行距或旋转"
                );
                Native::Arc {
                    radius,
                    start_tenths,
                    sweep_tenths,
                    vertical_align: radial,
                }
            }
        })
    }
}

pub(super) struct LocalFont {
    pub path: String,
    pub size: u16,
    pub color: [u8; 4],
    pub shade: Shade,
}

impl LocalFont {
    fn open(&self, page: &Page) -> Result<FontVec> {
        let path = resolve(&page.dir, &self.path)?;
        raster_font::open(&path, self.size)
    }

    pub fn text(
        &self,
        page: &mut Page,
        style: Typesetting,
        parts: Vec<impl Into<Fragment>>,
        cells: &[u16],
    ) -> Result<Label> {
        let parts: Vec<Fragment> = parts.into_iter().map(Into::into).collect();
        if let [Fragment::Plain(Segment::Text(text))] = parts.as_slice() {
            ensure!(cells.is_empty(), "固定文字不使用 cells");
            return self.states(page, style, vec![text.clone()], None);
        }
        if matches!(style.area, Area::Arc { .. }) {
            ensure!(cells.is_empty(), "弧形数字需要固定的 D 位数，不使用 cells");
        }
        let font = self.open(page)?;
        let fields = Fields::parse(parts, cells, &font)?;
        let Area::Box(width, height) = style.area else {
            return self.transformed_fields(page, style, fields, &font);
        };
        // A single number can rotate as one native widget. For a full
        // line the punctuation and all values must share a single axis.
        if style.angle != 0 && !matches!(fields.parts.as_slice(), [Field::Number { .. }]) {
            ensure!(
                !fields.variable,
                "包含变长数字的多段文字不能旋转，请改用固定 D 位数"
            );
            return self.transformed_fields(page, style, fields, &font);
        }
        let sprites = raster::render(
            &font,
            self.size,
            self.color,
            &fields.strings,
            Typesetting {
                area: Area::Box(0, height),
                align: Align::Center,
                angle: 0,
                spacing: style.spacing,
            },
            fields
                .parts
                .iter()
                .filter_map(|f| match f {
                    Field::Words { range, .. } => Some(range.clone()),
                    _ => None,
                })
                .chain(std::iter::once(0..fields.glyph_count)),
        )?;
        fields.place(page, sprites, self.shade, width, style)
    }
    pub fn states(
        &self,
        page: &mut Page,
        style: Typesetting,
        labels: Vec<String>,
        binding: Option<(Binding, FrameMap)>,
    ) -> Result<Label> {
        ensure!(
            !labels.is_empty() && labels.len() <= 255,
            "文字图集需要 1..255 帧"
        );
        // Exact matches, periodic frames and missing states can reuse a
        // word many times. Measure the unique words on one common baseline.
        let mut unique = IndexSet::new();
        let order: Vec<_> = labels
            .into_iter()
            .map(|s| unique.insert_full(s).0)
            .collect();
        let labels: Vec<_> = unique.into_iter().collect();
        for label in &labels {
            ensure!(
                !label.is_empty() && !label.chars().any(char::is_control),
                "文字控件需要单行、非空文字"
            );
        }
        ensure!(
            labels.iter().map(String::len).sum::<usize>() <= MAX_TEXT_BYTES,
            "文字图集内容过长"
        );
        let sprites = raster::render(
            &self.open(page)?,
            self.size,
            self.color,
            &labels,
            style,
            std::iter::once(0..labels.len()),
        )?;
        let mut paths = Vec::new();
        for pic in sprites.frames {
            paths.push(page.intern(pic, self.shade)?);
        }
        let single = if let Some((source, mapping)) = binding {
            Kind::Atlas {
                source,
                files: order.into_iter().map(|i| paths[i].clone()).collect(),
                mapping,
                rotation: None,
            }
        } else {
            Kind::Static {
                file: paths.remove(0),
                button: None,
            }
        };
        let (x, y) = sprites.offset;
        Ok(Label {
            width: sprites.width,
            cells: vec![Cell { x, y, kind: single }],
            flow: None,
        })
    }
}

enum Field {
    Number {
        code: [u8; 2],
        digits: u8,
        format: FieldFormat,
        suffix: Option<usize>,
    },
    Words {
        code: [u8; 2],
        range: Range<usize>,
    },
    Literal(usize),
}

// Render punctuation, units and digits against the same baseline. A
// variable number owns its trailing literal so the unit moves with it.
struct Fields {
    glyph_count: usize,
    variable: bool,
    strings: Vec<String>,
    parts: Vec<Field>,
}

impl Fields {
    fn parse(fields: Vec<Fragment>, cells: &[u16], font: &FontVec) -> Result<Self> {
        let mut numbers = fields
            .iter()
            .filter_map(|field| match field {
                Fragment::Plain(Segment::Value(code, fmt)) => Some((*code, *fmt)),
                _ => None,
            })
            .peekable();
        // An all-word label doesn't require any numeral glyphs.
        let chars = if numbers.peek().is_some() {
            let decimal = numbers
                .clone()
                .any(|(_, fmt)| matches!(fmt, FieldFormat::Decimal(_)));
            DigitSet::select(decimal, numbers.map(|(code, _)| code)).chars(font)
        } else {
            ""
        };
        let mut strings: Vec<_> = chars.chars().map(|c| c.to_string()).collect();
        let mut slots = cells.iter();
        let mut parts = Vec::new();
        let mut bytes = 0;
        for item in fields {
            match item {
                Fragment::Words(code, words) => {
                    bytes += words.iter().map(|s| s.len()).sum::<usize>();
                    let start = strings.len();
                    strings.extend(words.iter().map(|s| (*s).to_owned()));
                    parts.push(Field::Words {
                        code,
                        range: start..strings.len(),
                    });
                }
                Fragment::Plain(Segment::Value(code, format)) => {
                    let digits = match format {
                        FieldFormat::Padded(n) => {
                            ensure!(n <= 15, "本地数字格数应为 1..15");
                            n
                        }
                        FieldFormat::Text => bail!("字符串数据源请用系统字体"),
                        FieldFormat::Integer | FieldFormat::Decimal(_) => {
                            let min = match format {
                                FieldFormat::Decimal(n) => u16::from(n) + 2,
                                _ => 1,
                            };
                            let count = slots.next().context(
                                "请按出现顺序为每个变长数字指定 cells，D 位数不占 cells",
                            )?;
                            ensure!(
                                (min..=15).contains(count),
                                "第 {} 个变长数字需要 {min}..15 个 cells，单位另算",
                                cells.len() - slots.len()
                            );
                            *count as u8
                        }
                    };
                    parts.push(Field::Number {
                        code,
                        digits,
                        format,
                        suffix: None,
                    });
                    bytes += usize::from(digits);
                }
                Fragment::Plain(Segment::Text(literal)) => {
                    bytes += literal.len();
                    if let Some(Field::Number {
                        format: FieldFormat::Integer | FieldFormat::Decimal(_),
                        suffix,
                        ..
                    }) = parts.last_mut()
                    {
                        *suffix = Some(strings.len());
                    } else {
                        parts.push(Field::Literal(strings.len()));
                    }
                    strings.push(literal);
                }
            }
            // Check while expanding, before more ordinal tables get copied.
            ensure!(bytes <= MAX_TEXT_BYTES, "格式化文字展开后超过 16 KiB");
        }
        ensure!(
            slots.len() == 0,
            "cells 多于变长数字的个数，D 位数不占 cells"
        );
        Ok(Self {
            glyph_count: chars.len(),
            strings,
            parts,
            variable: !cells.is_empty(),
        })
    }

    fn place(
        self,
        page: &mut Page,
        sprites: raster::Sheet,
        shade: Shade,
        width: u16,
        style: Typesetting,
    ) -> Result<Label> {
        let Typesetting {
            align,
            spacing,
            angle,
            ..
        } = style;
        let widths: Vec<_> = sprites.frames.iter().map(|p| p.width).collect();
        let paths = sprites
            .frames
            .into_iter()
            .map(|p| page.intern(p, shade))
            .collect::<Result<Vec<_>>>()?;
        let mut runs = Vec::new();
        let mut x = 0;
        let gap = i32::from(spacing);
        ensure!(
            self.glyph_count == 0 || i32::from(widths[0]) + gap > 0,
            "Spacing 导致数字重叠或反向排列"
        );
        let single = self.variable && self.parts.len() == 1;
        let reflow = self.variable && !single;
        for part in self.parts {
            if !runs.is_empty() {
                x += gap;
                ensure!(x >= 0, "Spacing 导致文字反向排列");
            }
            let (advance, kind) = match part {
                Field::Words { code, range } => (
                    i32::from(widths[range.start]),
                    Kind::Atlas {
                        source: code.into(),
                        files: paths[range].to_vec(),
                        mapping: FrameMap::Ordinal,
                        rotation: None,
                    },
                ),
                Field::Literal(i) => (
                    i32::from(widths[i]),
                    Kind::Static {
                        file: paths[i].clone(),
                        button: None,
                    },
                ),
                Field::Number {
                    code,
                    digits,
                    format,
                    suffix,
                } => {
                    let decimals = match format {
                        FieldFormat::Decimal(n) => n,
                        _ => 0,
                    };
                    let run = DigitRun {
                        hide_missing: false,
                        files: paths[..self.glyph_count].to_vec(),
                        decimals,
                        suffix: suffix.map(|i| paths[i].clone()),
                        source: code.into(),
                        trailing_zero: decimals != 0,
                        digits,
                        align: if single { align } else { Align::Start },
                        spacing,
                        blanking: !matches!(format, FieldFormat::Padded(_)),
                        origin: NumberOrigin::Anchor,
                        point_spacing: page.point_spacing(&paths[..self.glyph_count]),
                        angle,
                    };
                    let advance = run.advance(digits, widths[0], suffix.map_or(0, |i| widths[i]));
                    (advance, Kind::Digits(run))
                }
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
        // Fixed clocks never move their punctuation. A lone variable
        // uses its native anchor, a mixed line lets LVGL align the ink.
        let flow = reflow.then_some(Flow {
            direction: Direction::Row,
            main: align,
            cross: Align::Center,
            items: Align::Center,
            gap: i16::from(spacing),
        });
        let base = align.offset(if single { width.into() } else { free });
        let cells = runs
            .into_iter()
            .map(|(x, kind)| {
                Ok(Cell {
                    x: (if reflow { 0 } else { base + x })
                        .try_into()
                        .context("格式化文字位置溢出")?,
                    y: if reflow { 0 } else { sprites.offset.1 },
                    kind,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Label { width, cells, flow })
    }
}
