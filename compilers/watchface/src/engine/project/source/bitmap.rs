//! A page-local image declaration draws in the same coordinate system as
//! a group. Validate the lowered layers before painting, so new controls
//! cannot accidentally lose a subscription, action or layout at this step.
use super::{ImageRef, Kind, Node, Page, Rect, Scene, TextStyle, controls::keys, required};
use crate::{
    engine::{assets::Images, generated::composite},
    files,
    picture::Picture,
};
use anyhow::{Context, Result, bail, ensure};

impl Scene<'_> {
    pub(super) fn bitmap(&mut self, n: Node<'_>, parent: Rect, page: &mut Page) -> Result<()> {
        keys(n, &[])?;
        let id = required(n, "id")?;
        let file = self.compose_bitmap(n, parent, &TextStyle::default(), page, 1)?;
        self.bitmaps.insert(id.to_owned(), file);
        Ok(())
    }

    // Inline frames and named pictures have the same static-only contract.
    // Keep the caller's nesting depth when entering an anonymous canvas.
    pub(super) fn compose_bitmap(
        &self,
        n: Node<'_>,
        parent: Rect,
        text: &TextStyle,
        page: &mut Page,
        depth: u8,
    ) -> Result<ImageRef> {
        let style = self.sheet.resolve(n, text)?;
        let rect = style.layout.explicit(parent)?;
        let (width, height) = rect.size()?;
        let len = files::pixels(width.into(), height.into())?;
        let start = page.widgets.len();
        self.draw(n, rect.local(), &style.text, page, depth, false)?;
        let layers = page.widgets.split_off(start);
        let mut canvas = Picture {
            width,
            height,
            rgba: vec![0; len * 4],
        };
        let images = Images::for_page(page, None);
        let owner = n.tag_name().name();
        for w in layers {
            let Kind::Static { file, button: None } = w.kind else {
                bail!(
                    "{} {owner} 只接受静态图层，请移除动作和实时绑定，文字用本地字体，固定进度用 progress，固定指针用 angle",
                    w.location
                );
            };
            ensure!(!file.varies(), "{} {owner} 内不能随配色变化", w.location);
            let layer = images.picture(&file).context(w.location)?;
            paint(&mut canvas, &layer, w.x, w.y);
        }
        page.add_picture(canvas)
    }
}

fn paint(canvas: &mut Picture, layer: &Picture, x: i16, y: i16) {
    let (x, y) = (i32::from(x), i32::from(y));
    let (w, h) = (i32::from(canvas.width), i32::from(canvas.height));
    let stride = i32::from(layer.width);
    for row in y.max(0)..h.min(y + i32::from(layer.height)) {
        for col in x.max(0)..w.min(x + stride) {
            let src = ((row - y) * stride + col - x) as usize * 4;
            let dst = (row * w + col) as usize * 4;
            let top = layer.rgba[src..src + 4].try_into().unwrap();
            let bottom = &mut canvas.rgba[dst..dst + 4];
            let rgba = composite(top, (&*bottom).try_into().unwrap(), 4);
            bottom.copy_from_slice(&rgba);
        }
    }
}
