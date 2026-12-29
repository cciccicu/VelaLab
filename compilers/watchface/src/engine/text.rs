//! Local typefaces are rasterized into constant images, equal-width
//! firmware digits and mapped states, all sharing a measured baseline.
mod columns;
mod curve;
mod raster;
use super::{
    assets::resolve,
    model::{
        Align, Binding, DigitRun, DigitSet, FieldFormat, FrameMap, Kind, NumberOrigin, Page,
        Segment, Shade, Visibility,
    },
    picture::Picture,
    raster_font,
};
use ab_glyph::FontVec;
use anyhow::{Context, Result, bail, ensure};
pub(super) use curve::Area;
use indexmap::IndexSet;

pub(super) struct Label {
    pub width: u16,
    pub cells: Vec<Cell>,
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
                Kind::Digits(DigitRun { source, .. }) | Kind::Atlas { source, .. } => source,
                _ => continue,
            };
            *source = Binding::new(source.code, source.rule, Some(ms))?;
            live = true;
        }
        ensure!(live, "refresh-ms 只适用于本地字体的动态数字或状态图集");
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
        parts: Vec<Segment>,
        cells: Option<u16>,
    ) -> Result<Label> {
        if let [Segment::Text(text)] = parts.as_slice() {
            ensure!(cells.is_none(), "固定文字不使用 cells");
            return self.states(page, style, vec![text.clone()], None);
        }
        if matches!(style.area, Area::Arc { .. }) {
            ensure!(cells.is_none(), "弧形数字需要固定的 D 位数，不使用 cells");
        }
        let font = self.open(page)?;
        let fields = Fields::parse(parts, cells, &font)?;
        let Area::Box(width, height) = style.area else {
            return self.transformed_fields(page, style, fields, &font);
        };
        // A single number can rotate as one native widget. For a full
        // line the punctuation and all values must share a single axis.
        if style.angle != 0 && fields.parts.len() > 1 {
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
            fields.glyph_count,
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
            let len = label.encode_utf16().count();
            ensure!(len <= 255, "文字长度 {len} 超过 255 字符上限");
        }
        ensure!(
            labels.iter().map(String::len).sum::<usize>() <= 16384,
            "文字图集内容过长"
        );
        let sprites = raster::render(
            &self.open(page)?,
            self.size,
            self.color,
            &labels,
            style,
            labels.len(),
        )?;
        let width = sprites[0].width;
        let mut paths = Vec::new();
        for pic in sprites {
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
        Ok(Label::single(width, single))
    }
}

enum Field {
    Number([u8; 2], u8),
    Literal(usize),
}

// Each numeric slot advances by its full cell width, so 09:59 -> 10:00
// never moves the punctuation. A variable value with an optional unit
// uses a single firmware widget so that alignment includes the suffix.
struct Fields {
    glyph_count: usize,
    decimals: u8,
    suffix: Option<usize>,
    blanking: bool,
    strings: Vec<String>,
    parts: Vec<Field>,
}

impl Fields {
    fn parse(fields: Vec<Segment>, cells: Option<u16>, font: &FontVec) -> Result<Self> {
        let decimal = matches!(
            fields.first(),
            Some(Segment::Value(_, FieldFormat::Decimal(_)))
        );
        let codes = fields.iter().filter_map(|field| match field {
            Segment::Value(code, _) => Some(*code),
            Segment::Text(_) => None,
        });
        let chars = DigitSet::select(decimal, codes).chars(font);
        let mut strings: Vec<_> = chars.chars().map(|c| c.to_string()).collect();
        if let [Segment::Value(code, spec), tail @ ..] = fields.as_slice()
            && matches!(spec, FieldFormat::Integer | FieldFormat::Decimal(_))
            && matches!(tail, [] | [Segment::Text(_)])
        {
            let decimals = match spec {
                FieldFormat::Decimal(n) => *n,
                _ => 0,
            };
            let cells = usize::from(cells.unwrap_or(0));
            let mut suffix = None;
            if let [Segment::Text(unit)] = tail {
                suffix = Some(strings.len());
                strings.push(unit.to_string());
            }
            let minimum = if decimals == 0 {
                1
            } else {
                decimals as usize + 2
            };
            ensure!(
                (minimum..=10).contains(&cells),
                "请给变长数字预留 {minimum}..10 个 cells，单位另算"
            );
            return Ok(Self {
                glyph_count: chars.len(),
                strings,
                parts: vec![Field::Number(*code, cells as u8)],
                decimals,
                suffix,
                blanking: true,
            });
        }
        ensure!(cells.is_none(), "cells 仅用于单个变长数字");
        let mut parts = Vec::new();
        let mut length = 0;
        for item in fields {
            match item {
                Segment::Value(code, spec) => {
                    let width = match spec {
                        FieldFormat::Padded(n) => n,
                        FieldFormat::Text => bail!("字符串数据源请用系统字体"),
                        _ => bail!("多段数字需要 D 位数，可变位数和小数请拆分排版或使用系统字体"),
                    };
                    parts.push(Field::Number(code, width));
                    length += usize::from(width);
                }
                Segment::Text(literal) => {
                    length += literal.encode_utf16().count();
                    parts.push(Field::Literal(strings.len()));
                    strings.push(literal.to_owned());
                }
            }
        }
        ensure!(length <= 255, "格式化文字长度 {length} 超过 255 字符上限");
        Ok(Self {
            glyph_count: chars.len(),
            strings,
            parts,
            blanking: false,
            decimals: 0,
            suffix: None,
        })
    }

    fn place(
        self,
        page: &mut Page,
        sprites: Vec<Picture>,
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
        let widths: Vec<_> = sprites.iter().map(|p| p.width).collect();
        let paths = sprites
            .into_iter()
            .map(|p| page.intern(p, shade))
            .collect::<Result<Vec<_>>>()?;
        let mut runs = Vec::new();
        let mut x = 0;
        let gap = i32::from(spacing);
        ensure!(
            i32::from(widths[0]) + gap > 0,
            "Spacing 导致数字重叠或反向排列"
        );
        for part in self.parts {
            if !runs.is_empty() {
                x += gap;
                ensure!(x >= 0, "Spacing 导致文字反向排列");
            }
            let (advance, kind) = match part {
                Field::Literal(i) => (
                    i32::from(widths[i]),
                    Kind::Static {
                        file: paths[i].clone(),
                        button: None,
                    },
                ),
                Field::Number(source, digits) => {
                    let run = DigitRun {
                        hide_missing: false,
                        files: paths[..self.glyph_count].to_vec(),
                        decimals: self.decimals,
                        suffix: self.suffix.map(|i| paths[i].clone()),
                        source: source.into(),
                        trailing_zero: self.decimals != 0,
                        digits,
                        align: if self.blanking { align } else { Align::Start },
                        spacing,
                        blanking: self.blanking,
                        origin: NumberOrigin::Anchor,
                        point_spacing: page.point_spacing(&paths[..self.glyph_count]),
                        angle,
                    };
                    let advance =
                        run.advance(digits, widths[0], self.suffix.map_or(0, |i| widths[i]));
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
        ensure!(
            free >= 0,
            "格式化文字需要 {x} 像素，超过 Width={width}，拒绝截断"
        );
        // Only a variable field is aligned by firmware. Fixed-width
        // fields and punctuation are laid out together from the left.
        let base = align.offset(if self.blanking { width.into() } else { free });
        let cells = runs
            .into_iter()
            .map(|(x, kind)| {
                Ok(Cell {
                    x: (base + x).try_into().context("格式化文字位置溢出")?,
                    y: 0,
                    kind,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Label { width, cells })
    }
}
