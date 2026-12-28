//! Compile editor-only inputs into ordinary, independently readable frames.
//! No scratch files are created, even for a project on a read-only volume.
use super::{
    assets::{Images, resolve},
    files,
    picture::Picture,
    project::{Kind, Page},
    raster_font,
};
use anyhow::{Context, Result, ensure};
use std::rc::Rc;

// Rasterize a color-bound sprite once as a coverage mask. Resolve RGB
// in Images::picture after the same palette substitution as PNG file names.
pub fn ink(color: &str) -> &str {
    if color == "{color}" { "ffffff" } else { color }
}

impl Page {
    pub fn add_colored(&mut self, picture: Picture, color: &str) -> Result<String> {
        let mut name = self.add_picture(picture)?;
        if color == "{color}" {
            name.push_str("@{color}");
        }
        Ok(name)
    }

    pub fn add_picture(&mut self, picture: Picture) -> Result<String> {
        // Multiple templates often produce the same digit set. Intern by
        // exact pixels (including baseline), before allocating atlas IDs.
        if let Some(name) = self.rendered.get(&picture) {
            return Ok(name.clone());
        }
        // ':' cannot occur in any accepted user resource name.
        let name = format!(":rendered:{}", self.rendered.len());
        self.rendered_bytes += picture.rgba.len();
        ensure!(
            self.rendered_bytes <= files::MAX_FACE / 2 && self.rendered.len() < 8192,
            "单页生成的图像过多或超过 128 MiB"
        );
        self.rendered.insert(Rc::new(picture), name.clone());
        Ok(name)
    }

    pub fn font_digits(
        &mut self,
        name: &str,
        size: u16,
        color: &str,
        decimal: bool,
    ) -> Result<Vec<String>> {
        let key = (name.to_string(), size, color.to_string(), decimal);
        if let Some(names) = self.font_cache.get(&key) {
            return Ok(names.clone());
        }
        let path = resolve(&self.dir, name)?;
        let chars = if decimal {
            "0123456789-."
        } else {
            "0123456789-"
        };
        let (digits, _) = raster_font::sheet(&path, size, ink(color), chars)
            .with_context(|| format!("生成数字字形 {name:?}"))?;
        let names = digits
            .into_iter()
            .map(|pic| self.add_colored(pic, color))
            .collect::<Result<Vec<_>>>()?;
        self.font_cache.insert(key, names.clone());
        Ok(names)
    }

    pub fn solid_box(&mut self, width: u16, height: u16, color: &str, alpha: u8) -> Result<String> {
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

    pub fn conditional(&mut self, file: String, source: [u8; 2]) -> Result<Kind> {
        // Derive the empty frame from the first color. The theme writer
        // checks the dimensions of every variant against this frame.
        let sample = self
            .theme
            .as_ref()
            .and_then(|theme| theme.colors.first())
            .map(|color| file.replace("{color}", &format!("{color:06x}")));
        let image = Images::for_page(self, None)?.picture(sample.as_deref().unwrap_or(&file))?;
        let empty = self.add_picture(Picture {
            width: image.width,
            height: image.height,
            rgba: vec![0; image.rgba.len()],
        })?;
        Ok(Kind::Atlas {
            files: vec![empty, file],
            source: source.into(),
            values: vec![0, 1],
            explicit_keys: true,
            rotation: None,
        })
    }
}

/// Arbitrary integer ranges and explicitly sampled rotation.
pub(super) struct Gauge {
    pub size: (u16, u16),
    pub origin: (i16, i16),
    pub pivot: (i16, i16),
    pub degrees: (i16, i16),
    pub range: crate::scale::Scale,
    pub smooth: bool,
}

impl Gauge {
    pub fn render(&self, page: &mut Page, file: &str, source: [u8; 2], step: u32) -> Result<Kind> {
        let (w, h) = self.size;
        let pixels = files::pixels(w.into(), h.into())?;
        let (min, max) = self.range.fixed()?;
        let span = f64::from(max) - f64::from(min);
        let values = self.range.samples(step)?;
        ensure!(
            pixels * values.len() * 4 <= files::MAX_FACE / 2,
            "仪表盘生成的图集超过 128 MiB"
        );
        let img = Images::new(&page.dir)?
            .picture(file)
            .context("读取 Pointer_Bitmap")?;
        let (a, b) = (f64::from(self.degrees.0), f64::from(self.degrees.1));
        let mut frames = vec![];
        for &value in &values {
            let angle = a + (b - a) * (f64::from(value) - f64::from(min)) / span;
            let (sin, cos) = angle.to_radians().sin_cos();
            let mut rgba = vec![0; pixels * 4];
            // Inverse-mapping the pixel centers keeps the pointer anchor
            // fixed. The y axis points down, positive angles turn clockwise.
            for (index, px) in rgba.chunks_exact_mut(4).enumerate() {
                let x = (index % usize::from(w)) as f64 - f64::from(self.origin.0);
                let y = (index / usize::from(w)) as f64 - f64::from(self.origin.1);
                let u = x * cos + y * sin + f64::from(self.pivot.0);
                let v = y * cos - x * sin + f64::from(self.pivot.1);
                let color = if self.smooth {
                    bilinear(&img, u, v)
                } else {
                    sample(&img, u.round() as i32, v.round() as i32)
                };
                px.copy_from_slice(&color);
            }
            frames.push(page.add_picture(Picture {
                width: w,
                height: h,
                rgba,
            })?);
        }
        Ok(Kind::Atlas {
            files: frames,
            source: source.into(),
            values,
            explicit_keys: true,
            rotation: None,
        })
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
