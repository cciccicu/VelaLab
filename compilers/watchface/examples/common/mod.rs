use ab_glyph::{Font, FontRef, ScaleFont, point};
use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    path::{Path, PathBuf},
};
use velalab_watchface::{resolve_target, target_capabilities};

#[derive(Clone)]
pub struct Image {
    w: i32,
    h: i32,
    pub pixels: Vec<u8>,
}

impl Image {
    pub fn new(w: i32, h: i32, color: u32) -> Self {
        Self {
            w,
            h,
            pixels: color.to_be_bytes().repeat((w * h) as usize),
        }
    }

    pub fn save(&self, dir: &Path, name: &str) -> Result<()> {
        let file = fs::File::create(dir.join(name))?;
        let mut enc = png::Encoder::new(file, self.w as u32, self.h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()?.write_image_data(&self.pixels)?;
        Ok(())
    }

    pub fn dot(&mut self, x: i32, y: i32, color: u32, alpha: f32) {
        if !(0..self.w).contains(&x) || !(0..self.h).contains(&y) {
            return;
        }
        let k = 4 * (x + y * self.w) as usize;
        let a = alpha.clamp(0., 1.);
        let dst = &mut self.pixels[k..k + 4];
        if dst[3] == 0 {
            dst.copy_from_slice(&color.to_be_bytes());
            dst[3] = (255. * a).round() as u8;
        } else {
            for (d, s) in dst.iter_mut().zip(color.to_be_bytes()) {
                *d = (f32::from(*d) * (1. - a) + f32::from(s) * a).round() as u8;
            }
        }
    }

    pub fn disc(&mut self, x: i32, y: i32, r: i32, color: u32) {
        for a in -r..=r {
            for b in -r..=r {
                self.dot(
                    x + a,
                    y + b,
                    color,
                    r as f32 + 0.5 - ((a * a + b * b) as f32).sqrt(),
                );
            }
        }
    }

    pub fn text(&mut self, font: &FontRef<'_>, label: &str, size: i32, x: i32, y: i32, color: u32) {
        let face = font.as_scaled(size as f32);
        let width: f32 = label
            .chars()
            .map(|c| face.h_advance(face.glyph_id(c)))
            .sum();
        let mut at = x as f32 - width / 2.;
        let baseline = y as f32 + face.ascent() - size as f32 / 2.;
        for c in label.chars() {
            let mut glyph = face.scaled_glyph(c);
            glyph.position = point(at, baseline);
            at += face.h_advance(glyph.id);
            if let Some(outline) = font.outline_glyph(glyph) {
                let min = outline.px_bounds().min;
                outline.draw(|u, v, a| {
                    self.dot(min.x as i32 + u as i32, min.y as i32 + v as i32, color, a)
                });
            }
        }
    }

    pub fn preview(&self, size: (u16, u16)) -> Self {
        let mut out = Self::new(size.0.into(), size.1.into(), 0);
        for y in 0..out.h {
            for x in 0..out.w {
                let src = 4 * (x * self.w / out.w + (y * self.h / out.h) * self.w) as usize;
                let dst = 4 * (x + y * out.w) as usize;
                out.pixels[dst..dst + 4].copy_from_slice(&self.pixels[src..src + 4]);
            }
        }
        out
    }
}

pub fn start(program: &str) -> Result<(PathBuf, velalab_watchface::TargetCapabilities, Vec<u8>)> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    ensure!(args.len() == 3, "{program} <新目录> <资源ID> <粗体TTF>");
    let root = PathBuf::from(&args[0]);
    let target = resolve_target(args[1].to_str().context("需要有效资源 ID")?)?;
    let capabilities = target_capabilities(target)?;
    let bytes = fs::read(&args[2]).context("读取字体")?;
    FontRef::try_from_slice(&bytes).context("解析字体")?;
    fs::create_dir(&root).context("请指定尚未创建的工程目录")?;
    Ok((root, capabilities, bytes))
}
