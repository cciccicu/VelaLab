//! A page-local image declaration draws in the same coordinate system as
//! a group. Validate the lowered layers before painting, so new controls
//! cannot accidentally lose a subscription, action or layout at this step.
use super::{Kind, Node, Page, Rect, Scene, TextStyle, controls::keys, required};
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
        let style = self.sheet.resolve(n, &TextStyle::default())?;
        let rect = style.layout.explicit(parent)?;
        let (width, height) = rect.size()?;
        let len = files::pixels(width.into(), height.into())?;
        let start = page.widgets.len();
        self.draw(n, rect.local(), &style.text, page, 1, false)?;
        let layers = page.widgets.split_off(start);
        let mut canvas = Picture {
            width,
            height,
            rgba: vec![0; len * 4],
        };
        let images = Images::for_page(page, None);
        for w in layers {
            let Kind::Static { file, button: None } = w.kind else {
                bail!(
                    "{} bitmap 只接受静态图层，请使用无动作的 rect、path、image 或本地字体静态文字，不能包含固件控件",
                    w.location
                );
            };
            ensure!(!file.varies(), "{} bitmap 内不能随配色变化", w.location);
            let layer = images.picture(&file).context(w.location)?;
            paint(&mut canvas, &layer, w.x, w.y);
        }
        self.bitmaps
            .insert(id.to_owned(), page.add_picture(canvas)?);
        Ok(())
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
