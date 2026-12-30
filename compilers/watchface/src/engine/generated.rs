//! Compile editor-only inputs into ordinary, independently readable frames.
//! No scratch files are created, even for a project on a read-only volume.
use super::{
    assets::{Images, resolve},
    files,
    model::{DigitSet, FrameMap, ImageRef, Kind, Page, Pointer, Rule, Shade},
    picture::Picture,
    raster_font,
};
use anyhow::{Context, Result, ensure};

mod availability;
mod missing_digits;
pub(super) mod progress;
mod sampling;
pub(super) use sampling::{Grid, Sampling, Tiles, trim_transparent};

/// Straight RGBA, coverage in quarters. One rounding for both
/// fractional strokes and full-coverage frames/markers.
pub(super) fn composite(top: [u8; 4], bottom: [u8; 4], samples: u32) -> [u8; 4] {
    let a = u32::from(top[3]) * samples;
    if a == 0 {
        return bottom;
    }
    let b = u32::from(bottom[3]) * (1020 - a);
    let alpha = a * 255 + b;
    let mut color = [0u8; 4];
    for i in 0..3 {
        color[i] =
            ((u32::from(top[i]) * a * 255 + u32::from(bottom[i]) * b + alpha / 2) / alpha) as u8;
    }
    color[3] = ((alpha + 510) / 1020) as u8;
    color
}

// Rasterize a color-bound sprite once as a coverage mask. Resolve RGB
// in Images::picture after the same palette substitution as PNG file names.
pub fn ink(color: &str) -> &str {
    if color == "{color}" { "ffffff" } else { color }
}

impl Page {
    pub fn add_colored(&mut self, picture: Picture, color: &str) -> Result<ImageRef> {
        let shade = if color == "{color}" {
            Shade::Palette
        } else {
            Shade::Original
        };
        self.intern(picture, shade)
    }

    pub fn add_picture(&mut self, picture: Picture) -> Result<ImageRef> {
        self.intern(picture, Shade::Original)
    }
    pub(super) fn intern(&mut self, picture: Picture, shade: Shade) -> Result<ImageRef> {
        Ok(ImageRef::Generated(self.store_pixels(picture)?, shade))
    }

    pub(super) fn store_pixels(&mut self, picture: Picture) -> Result<usize> {
        // Intern exact pixels (including baselines) separately from color.
        let bytes = picture.rgba.len();
        let (slot, inserted) = self.rendered.insert_full(picture);
        if inserted {
            self.rendered_bytes += bytes;
            ensure!(
                self.rendered_bytes <= files::MAX_FACE / 2 && self.rendered.len() <= 8192,
                "单页生成的图像过多或超过 128 MiB"
            );
        }
        Ok(slot)
    }

    pub fn font_digits(
        &mut self,
        name: &str,
        size: u16,
        color: &str,
        set: DigitSet,
    ) -> Result<Vec<ImageRef>> {
        let key = (name.to_string(), size, color.to_string(), set);
        if let Some(names) = self.font_cache.get(&key) {
            return Ok(names.clone());
        }
        let path = resolve(&self.dir, name)?;
        let font = raster_font::open(&path, size)?;
        let (digits, _) = raster_font::sheet(&font, size, ink(color), set.chars(&font))
            .with_context(|| format!("生成数字字形 {name:?}"))?;
        let names = digits
            .into_iter()
            .map(|pic| self.add_colored(pic, color))
            .collect::<Result<Vec<_>>>()?;
        self.font_cache.insert(key, names.clone());
        Ok(names)
    }

    pub fn solid_box(
        &mut self,
        width: u16,
        height: u16,
        color: &str,
        alpha: u8,
    ) -> Result<ImageRef> {
        let pixels =
            files::pixels(width.into(), height.into()).context("Box 需要有效 Width 和 Height")?;
        let mut rgba = raster_font::rgba(ink(color)).context("Box 的 Color 无效")?;
        rgba[3] = ((u16::from(rgba[3]) * u16::from(alpha) + 127) / 255) as u8;
        self.add_colored(
            Picture {
                width,
                height,
                rgba: rgba.repeat(pixels),
            },
            color,
        )
    }

    /// Some renderers follow the first member of a tap group even when
    /// the hit rectangle is invisible. Its bounds are stored separately.
    pub fn hit_area(&mut self, action: super::model::Action) -> Result<Kind> {
        Ok(Kind::Static {
            file: self.solid_box(4, 4, "000000", 0)?,
            button: Some(action),
        })
    }
}

/// Prepare the bitmap and pivot once for a fixed pose or a whole series.
/// The closure owns its pixels so sampling can intern frames in the page.
pub(super) fn pointer_renderer(
    page: &Page,
    file: &ImageRef,
    (width, height): (u16, u16),
    origin: (i16, i16),
    pivot: (i16, i16),
    smooth: bool,
) -> Result<impl Fn(f64) -> Picture + use<>> {
    ensure!(!file.varies(), "配色指针需使用原生旋转");
    let pixels = files::pixels(width.into(), height.into())?;
    let img = Images::for_page(page, None)
        .picture(file)
        .context("读取指针图片")?;
    let origin = (f64::from(origin.0), f64::from(origin.1));
    let pivot = (f64::from(pivot.0), f64::from(pivot.1));
    Ok(move |angle| {
        let mut frame = Picture {
            width,
            height,
            rgba: vec![0; pixels * 4],
        };
        rotate_onto(&mut frame, &img, origin, pivot, angle, smooth);
        frame
    })
}

impl Pointer {
    /// Explicit integer samples of the same motion as the native hand.
    pub fn sampled(
        self,
        page: &mut Page,
        size: (u16, u16),
        origin: (i16, i16),
        sampling: Sampling,
        smooth: bool,
    ) -> Result<Tiles> {
        ensure!(self.source.rule == Rule::Always, "隐藏规则需要使用原生指针");
        let render = pointer_renderer(page, &self.file, size, origin, self.pivot, smooth)?;
        let start = f64::from(self.start_tenths) / 10.;
        let sweep = f64::from(self.sweep_tenths) / 10.;
        sampling.paint(
            page,
            size,
            self.scale,
            self.source,
            Shade::Original,
            |fraction| render(start + sweep * fraction),
        )
    }
}

/// Inverse-map pixel centers to keep the anchor fixed. Positive angles
/// turn clockwise. Only sample pixels inside the transformed sprite bounds.
pub(super) fn rotate_onto(
    canvas: &mut Picture,
    sprite: &Picture,
    (cx, cy): (f64, f64),
    (px, py): (f64, f64),
    degrees: f64,
    smooth: bool,
) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (w, h) = (f64::from(sprite.width), f64::from(sprite.height));
    let (tx, ty) = (w * 0.5 - px, h * 0.5 - py);
    let bounds = |center: f64, extent: f64, limit: u16| {
        (center - extent - 1.).floor().max(0.) as usize
            ..(center + extent + 1.).ceil().min(f64::from(limit)) as usize
    };
    let columns = bounds(
        cx + tx * cos - ty * sin,
        (cos.abs() * w + sin.abs() * h) * 0.5,
        canvas.width,
    );
    let rows = bounds(
        cy + tx * sin + ty * cos,
        (cos.abs() * h + sin.abs() * w) * 0.5,
        canvas.height,
    );
    for row in rows {
        for col in columns.clone() {
            let (x, y) = (col as f64 - cx, row as f64 - cy);
            let u = x * cos + y * sin + px;
            let v = y * cos - x * sin + py;
            let color = if smooth {
                bilinear(sprite, u, v)
            } else {
                sample(sprite, u.round() as i32, v.round() as i32)
            };
            if color[3] != 0 {
                let offset = (row * usize::from(canvas.width) + col) * 4;
                let target = &mut canvas.rgba[offset..offset + 4];
                let result = composite(color, (&*target).try_into().unwrap(), 4);
                target.copy_from_slice(&result);
            }
        }
    }
}

fn sample(image: &Picture, x: i32, y: i32) -> [u8; 4] {
    if x < 0 || y < 0 || x >= i32::from(image.width) || y >= i32::from(image.height) {
        return [0; 4];
    }
    let i = 4 * (y as usize * usize::from(image.width) + x as usize);
    image.rgba[i..i + 4].try_into().expect("pixel size")
}

/// Interpolate in associated alpha to avoid colored fringes at the tip.
fn bilinear(image: &Picture, u: f64, v: f64) -> [u8; 4] {
    let (left, top) = (u.floor(), v.floor());
    let (x, y) = (u - left, v - top);
    let mut rgba = [0f64; 4];
    for (dx, dy, weight) in [
        (0, 0, (1. - x) * (1. - y)),
        (1, 0, x * (1. - y)),
        (0, 1, (1. - x) * y),
        (1, 1, x * y),
    ] {
        let p = sample(image, left as i32 + dx, top as i32 + dy);
        let alpha = f64::from(p[3]) * weight;
        for k in 0..3 {
            rgba[k] += f64::from(p[k]) * alpha;
        }
        rgba[3] += alpha;
    }
    let mut result = [0; 4];
    if rgba[3] >= 0.5 {
        for k in 0..3 {
            result[k] = (rgba[k] / rgba[3]).round() as u8;
        }
        result[3] = rgba[3].round() as u8;
    }
    result
}
