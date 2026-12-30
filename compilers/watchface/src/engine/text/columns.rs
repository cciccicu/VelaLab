//! On a circle or a tilted baseline, place all fields before transforming
//! the outlines. Each changing column uses only its own ink rectangle.
use super::{
    Area, Cell, Field, Fields, FrameMap, Kind, Label, LocalFont, Page, Typesetting, raster,
};
use ab_glyph::{Font, Glyph, OutlinedGlyph, PxScale, Rect, ScaleFont};
use anyhow::{Context, Result, ensure};

struct Column {
    source: Option<[u8; 2]>,
    words: Vec<String>,
}

impl Column {
    fn literal(s: String) -> Self {
        Self {
            source: None,
            words: vec![s],
        }
    }

    fn number(code: [u8; 2], width: u8) -> Result<Self> {
        let last = crate::sources::last_index(code).with_context(|| {
            format!(
                "{:02X}{:02X} 没有可用的独立数字位，请用系统文字或列举状态",
                code[0], code[1]
            )
        })?;
        ensure!(
            last.to_string().len() <= usize::from(width),
            "分列文字 D{width} 无法完整显示 {last}"
        );
        let width = usize::from(width);
        Ok(Self {
            source: Some(code),
            words: (0..=last).map(|i| format!("{i:0width$}")).collect(),
        })
    }
}

fn columns(fields: Fields) -> Result<Vec<Column>> {
    let mut out = Vec::new();
    for field in fields.parts {
        let (code, width) = match field {
            Field::Words { code, range } => {
                out.push(Column {
                    source: Some(code),
                    words: fields.strings[range].to_vec(),
                });
                continue;
            }
            Field::Literal(i) => {
                out.push(Column::literal(fields.strings[i].clone()));
                continue;
            }
            Field::Number { code, digits, .. } => (code, digits),
        };
        if let Some(count) = crate::sources::digits(code) {
            ensure!(
                width >= count,
                "{:02X}{:02X} 的分列排版至少需要 D{count}",
                code[0],
                code[1]
            );
            if width > count {
                out.push(Column::literal("0".repeat(usize::from(width - count))));
            }
            for place in (1..=count).rev() {
                out.push(Column::number([code[0] + place, code[1]], 1)?);
            }
        } else {
            out.push(Column::number(code, width)?);
        }
    }
    Ok(out)
}

struct Span {
    source: Option<[u8; 2]>,
    variants: Vec<Vec<Glyph>>,
}

impl Column {
    fn position<F: Font>(
        self,
        face: &impl ScaleFont<F>,
        spacing: i8,
        pen: &mut f32,
    ) -> Result<Span> {
        let mut shaped = Vec::new();
        let mut step = 0f32;
        for word in self.words {
            let (advance, glyphs) = raster::shape(face, &word, spacing)?;
            step = step.max(advance);
            shaped.push((advance, glyphs));
        }
        ensure!(
            step > 0. && step + f32::from(spacing) > 0.,
            "弧形文字的间距导致笔画倒置"
        );
        let variants = shaped
            .into_iter()
            .map(|(advance, run)| {
                run.into_iter()
                    .map(|(_, mut glyph)| {
                        glyph.position.x += *pen + (step - advance) * 0.5;
                        glyph
                    })
                    .collect()
            })
            .collect();
        *pen += step;
        Ok(Span {
            source: self.source,
            variants,
        })
    }
}

fn union(a: Rect, b: Rect) -> Rect {
    Rect {
        min: ab_glyph::point(a.min.x.min(b.min.x), a.min.y.min(b.min.y)),
        max: ab_glyph::point(a.max.x.max(b.max.x), a.max.y.max(b.max.y)),
    }
}

fn place(style: Typesetting, size: u16, bounds: Rect, cells: &mut [Cell]) -> Result<u16> {
    let (w, h) = match style.area {
        Area::Box(w, h) => (w, h),
        Area::Arc { radius, .. } => {
            let width = 2 * (radius + size);
            ensure!(
                bounds.min.x >= 0.
                    && bounds.min.y >= 0.
                    && bounds.max.x <= f32::from(width)
                    && bounds.max.y <= f32::from(width),
                "弧形文字轮廓超出画布"
            );
            return Ok(width);
        }
    };
    let (ink_w, ink_h) = (bounds.width() as i32, bounds.height() as i32);
    let width = if w == 0 { ink_w } else { i32::from(w) };
    let height = if h == 0 { ink_h } else { i32::from(h) };
    ensure!(
        width >= ink_w && height >= ink_h,
        "旋转文字至少需要 {ink_w}×{ink_h}，当前为 {width}×{height}，拒绝截断"
    );
    let dx = style.align.offset(width - ink_w) - bounds.min.x as i32;
    let dy = (height - ink_h) / 2 - bounds.min.y as i32;
    for cell in cells {
        cell.x = (i32::from(cell.x) + dx).try_into().context("文字 X 溢出")?;
        cell.y = (i32::from(cell.y) + dy).try_into().context("文字 Y 溢出")?;
    }
    width.try_into().context("旋转文字过宽")
}

impl LocalFont {
    pub(super) fn transformed_fields(
        &self,
        page: &mut Page,
        style: Typesetting,
        fields: Fields,
        font: &ab_glyph::FontVec,
    ) -> Result<Label> {
        let face = font.as_scaled(PxScale::from(f32::from(self.size)));
        let mut pen = 0.;
        let mut spans = Vec::new();
        for column in columns(fields)? {
            if !spans.is_empty() {
                pen += f32::from(style.spacing);
            }
            spans.push(column.position(&face, style.spacing, &mut pen)?);
        }
        let arc = style.area.baseline(
            self.size,
            pen,
            (face.ascent() + face.descent()) * 0.5,
            style.align,
        )?;
        let mut cells = Vec::new();
        let mut bounds: Option<Rect> = None;
        for span in spans {
            let frames = span
                .variants
                .into_iter()
                .map(|glyphs| {
                    glyphs
                        .into_iter()
                        .map(|g| match &arc {
                            Some(a) => a.glyph(font, g, face.scale_factor()),
                            None => super::curve::straight(
                                font,
                                g,
                                face.scale_factor(),
                                pen,
                                style.angle,
                            ),
                        })
                        .collect::<Result<Vec<_>>>()
                })
                .collect::<Result<Vec<_>>>()?;
            // A space contributes to advance but has no bitmap.
            let Some(area) = frames
                .iter()
                .flatten()
                .map(OutlinedGlyph::px_bounds)
                .reduce(union)
            else {
                continue;
            };
            bounds = Some(bounds.map_or(area, |r| union(r, area)));
            cells.push(self.column(page, area, span.source, frames)?);
        }
        let bounds = bounds.context("动态文字缺少可见字形")?;
        let width = place(style, self.size, bounds, &mut cells)?;
        Ok(Label {
            width,
            cells,
            flow: None,
        })
    }

    fn column(
        &self,
        page: &mut Page,
        area: Rect,
        source: Option<[u8; 2]>,
        frames: Vec<Vec<OutlinedGlyph>>,
    ) -> Result<Cell> {
        let x = i16::try_from(area.min.x as i32).context("文字 X 溢出")?;
        let y = i16::try_from(area.min.y as i32).context("文字 Y 溢出")?;
        let size = (area.width() as u16, area.height() as u16);
        let mut files = Vec::with_capacity(frames.len());
        for glyphs in frames {
            let pic = raster::paint(size, (-i32::from(x), -i32::from(y)), self.color, glyphs)?;
            files.push(page.intern(pic, self.shade)?);
        }
        let kind = if let Some(source) = source {
            Kind::Atlas {
                source: source.into(),
                files,
                mapping: FrameMap::Ordinal,
                rotation: None,
            }
        } else {
            Kind::Static {
                file: files.remove(0),
                button: None,
            }
        };
        Ok(Cell { x, y, kind })
    }
}
