//! Color the same SVG geometry for the active VWF page. Normal palettes
//! select full images. A global device tint can change only an alpha mask.
use super::{Command, Node, Page, Picture, Rect, Source, Style, files, location, vector};
use crate::{
    engine::{
        generated::trim_transparent,
        model::{ImageRef, Shade},
        project::source::style::Paint,
    },
    profiles::TargetCapabilities,
};
use anyhow::{Context, Result, ensure};

pub(super) struct Art {
    pub paths: Vec<Vec<Command>>,
    pub base: Layer,
    pub front: Option<Layer>,
}

#[derive(Default)]
pub(super) struct Layer {
    frames: Vec<(u32, Picture)>,
    tint: bool,
}

impl Layer {
    // Test both extremes. Checking the white frame alone would also
    // recolor originally white lettering alongside the actual accent.
    fn finish(&mut self, global: bool) -> Result<()> {
        let first = &self.frames[0].1;
        if self.frames.iter().all(|(_, pic)| pic == first) {
            self.frames.truncate(1);
        } else if global {
            let dark = &self.frames[1].1;
            ensure!(
                first
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(dark.rgba.as_chunks::<4>().0)
                    .all(|(&[r, g, b, a], &[x, y, z, d])| a == d
                        && (a == 0
                            || (r == 255 && g == 255 && b == 255 && x == 0 && y == 0 && z == 0))),
                "全局配色只能改变单色 SVG，请将固定色与 currentColor 分成独立图层"
            );
            self.frames.truncate(1);
            self.tint = true;
        }
        Ok(())
    }

    pub fn store(
        mut self,
        page: &mut Page,
        rect: Rect,
        trim: bool,
    ) -> Result<Option<(Rect, ImageRef)>> {
        let rect = if trim {
            let Some((offset, size)) = trim_transparent(&mut self.frames) else {
                return Ok(None);
            };
            rect.tile(offset, size)?
        } else {
            rect
        };
        if self.frames.len() == 1 {
            let (_, pic) = self.frames.pop().unwrap();
            let shade = if self.tint {
                Shade::Palette
            } else {
                Shade::Original
            };
            return Ok(Some((rect, page.intern(pic, shade)?)));
        }
        let mut slots = Vec::with_capacity(self.frames.len());
        for (rgb, pic) in self.frames {
            slots.push((rgb, page.store_pixels(pic)?));
        }
        Ok(Some((rect, ImageRef::Swatches(slots))))
    }
}

impl Source<'_> {
    pub(super) fn paint(
        &self,
        view: &TargetCapabilities,
        page: &Page,
        n: Node<'_>,
        overlays: &[(Node<'_>, &str)],
        style: &Style,
    ) -> Result<Art> {
        let global = view.global_recolor && matches!(style.svg_color, Some(Paint::Palette));
        let colors: &[u32] = match &style.svg_color {
            None => &[0],
            Some(Paint::Solid(rgb)) => std::slice::from_ref(rgb),
            Some(Paint::Palette) => {
                ensure!(
                    !page.theme.colors.is_empty(),
                    "vector 使用 palette 需要指定配色 colors"
                );
                if global {
                    &[0xffffff, 0]
                } else {
                    &page.theme.colors
                }
            }
        };
        let mut base = Layer::default();
        let mut front = Layer::default();
        let mut paths = Vec::with_capacity(overlays.len());
        let mut bytes = 0;
        let foreground = n.attribute("foreground");
        for (index, &rgb) in colors.iter().enumerate() {
            let drawing = self.drawing(
                style.svg_color.map(|_| rgb),
                foreground.filter(|_| !overlays.is_empty()),
            )?;
            // Keep only the native paths. A color-dependent CSS selector
            // may change paint, but cannot move a shared overlay.
            for (i, &(child, id)) in overlays.iter().enumerate() {
                let commands = drawing
                    .geometry(id)
                    .with_context(|| format!("{} 引用 {id:?}", location(child)))?;
                if index == 0 {
                    paths.push(commands);
                } else {
                    ensure!(
                        paths[i] == commands,
                        "{} SVG {id:?} 的轨迹不能随配色移动",
                        location(child)
                    );
                }
            }
            let (back, over) = match foreground {
                Some(href) => drawing
                    .layers(href, !overlays.is_empty())
                    .with_context(|| format!("foreground={href:?}"))?,
                None => (drawing.render()?, None),
            };
            bytes += back.rgba.len() + over.as_ref().map_or(0, |p| p.rgba.len());
            ensure!(
                bytes <= files::MAX_FACE / 2,
                "SVG 各配色图层合计超过 128 MiB"
            );
            base.frames.push((rgb, vector::opacity(back, style.alpha)));
            if let Some(pic) = over {
                front.frames.push((rgb, vector::opacity(pic, style.alpha)));
            }
        }
        base.finish(global)?;
        let mut front = (!front.frames.is_empty()).then_some(front);
        if let Some(layer) = &mut front {
            layer.finish(global)?;
        }
        Ok(Art { paths, base, front })
    }
}
