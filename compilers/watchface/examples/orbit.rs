//! Standalone authoring example. The clock and battery in preview.png
//! illustrate a fixed instant. Runtime widgets use actual source IDs.
use anyhow::{Context, Result, ensure};
use std::{
    env,
    f32::consts::TAU,
    fs,
    path::{Path, PathBuf},
};
use velalab_watchface::{CompileRequest, compile, inspect};

type Ink = [u8; 3];
type Point = (f32, f32);
const PAPER: Ink = [243, 239, 222];
const ORANGE: Ink = [255, 105, 46];
const MUTED: Ink = [106, 128, 148];
const NIGHT: Ink = [7, 16, 26];

struct Bitmap {
    w: usize,
    h: usize,
    rgba: Vec<u8>,
}

impl Bitmap {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            rgba: vec![0; w * h * 4],
        }
    }

    fn write(&self, dir: &Path, name: &str) -> Result<()> {
        let mut png = png::Encoder::new(
            fs::File::create(dir.join(name))?,
            self.w as u32,
            self.h as u32,
        );
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        let mut writer = png.write_header()?;
        writer.write_image_data(&self.rgba)?;
        writer.finish()?;
        Ok(())
    }

    // A rounded segment, including subpixel coverage at each edge.
    fn stroke(&mut self, a: Point, b: Point, radius: f32, color: Ink) {
        let (u, v) = (b.0 - a.0, b.1 - a.1);
        let left = (a.0.min(b.0) - radius - 1.) as usize;
        let top = (a.1.min(b.1) - radius - 1.) as usize;
        let right = (a.0.max(b.0) + radius + 2.) as usize;
        let bottom = (a.1.max(b.1) + radius + 2.) as usize;
        for y in top..bottom.min(self.h) {
            for x in left..right.min(self.w) {
                let (dx, dy) = (x as f32 - a.0, y as f32 - a.1);
                let t = ((u * dx + v * dy) / (u * u + v * v).max(0.001)).clamp(0., 1.);
                let alpha = (radius + 0.5 - (dx - t * u).hypot(dy - t * v)).clamp(0., 1.);
                if alpha == 0. {
                    continue;
                }
                let i = 4 * (y * self.w + x);
                let old = self.rgba[i + 3] as f32 / 255. * (1. - alpha);
                for (c, value) in color.into_iter().enumerate() {
                    self.rgba[i + c] = ((value as f32 * alpha + self.rgba[i + c] as f32 * old)
                        / (old + alpha))
                        .round() as u8;
                }
                self.rgba[i + 3] = (255. * (old + alpha)).round() as u8;
            }
        }
    }
}

fn radial(center: Point, minute: f32, distance: f32) -> Point {
    let angle = TAU * minute / 60.;
    (
        center.0 + angle.sin() * distance,
        center.1 - angle.cos() * distance,
    )
}

fn digit(img: &mut Bitmap, x: f32, y: f32, n: usize, ink: Ink) {
    let mask = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f][n];
    let points = [
        (10., 8.),
        (57., 8.),
        (57., 43.),
        (57., 78.),
        (10., 78.),
        (10., 43.),
    ];
    for (i, (p, q)) in [(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 0), (5, 2)]
        .into_iter()
        .enumerate()
    {
        if mask & (1 << i) != 0 {
            let add = |(a, b): (f32, f32)| (a + x, b + y);
            img.stroke(add(points[p]), add(points[q]), 5.5, ink);
        }
    }
}

fn project(dir: &Path, aod: bool) -> Result<PathBuf> {
    let images = dir.join("images");
    fs::create_dir_all(&images)?;
    let mut preview = Bitmap::new(212, 520);
    let mut widgets = vec![];
    let center = (106., 124.);
    if !aod {
        preview.rgba = [NIGHT[0], NIGHT[1], NIGHT[2], 255].repeat(212 * 520);
        for i in 0..60 {
            let p = |length| radial(center, i as f32, length);
            let (length, width, ink) = match i % 15 {
                0 => (73., 3., ORANGE),
                5 | 10 => (76., 2.1, PAPER),
                _ => (81., 0.85, MUTED),
            };
            preview.stroke(p(length), p(85.), width, ink);
        }
        preview.write(&images, "dial.png")?;
        widgets
            .push(r#"<Widget Shape="30" Name="dial" X="0" Y="0" Bitmap="dial.png"/>"#.to_owned());
        for (name, len, width, ink, tick) in [
            ("hour", 41., 5., PAPER, 50. + 8. / 12.),
            ("minute", 62., 3., PAPER, 8.),
            ("second", 70., 1., ORANGE, 23.),
        ] {
            let draw = |img: &mut Bitmap, c: Point, t: f32| {
                img.stroke(radial(c, t, -12.), radial(c, t, len), width, ink);
                img.stroke(c, c, 5., ink);
            };
            let mut hand = Bitmap::new(25, 102);
            draw(&mut hand, (12., 82.), 0.);
            hand.write(&images, &format!("{name}.png"))?;
            draw(&mut preview, center, tick);
        }
        widgets.push(
            r#"<Widget Shape="27" Name="dial_smooth[45]" X="14" Y="32" Width="184" Height="184"
        HourHand_ImageName="hour.png" HourImage_rotate_xc="12" HourImage_rotate_yc="82"
        MinuteHand_Image="minute.png" MinuteImage_rotate_xc="12" MinuteImage_rotate_yc="82"
        SecondHand_Image="second.png" SecondImage_rotate_xc="12" SecondImage_rotate_yc="82"/>"#
                .to_owned(),
        );
    }
    for (name, source, value, y, ink) in [
        ("hours", "0811", 10, 232, PAPER),
        ("minutes", "1011", 8, 329, ORANGE),
    ] {
        let ink = if aod { [58, 75, 90] } else { ink };
        let mut files = Vec::new();
        for n in 0..10 {
            let mut glyph = Bitmap::new(68, 87);
            digit(&mut glyph, 0., 0., n, ink);
            let file = format!("{name}-{n}.png");
            glyph.write(&images, &file)?;
            files.push(file);
        }
        let y = if aod { y - 62 } else { y };
        digit(&mut preview, 36., y as f32, value / 10, ink);
        digit(&mut preview, 108., y as f32, value % 10, ink);
        widgets.push(format!(
            r#"<Widget Shape="32" Name="{name}" X="36" Y="{y}" Width="140" Height="87" Digits="2"
        Value_Src="{source}" Alignment="0" Spacing="4" Blanking="0" BitmapList="{}"/>"#,
            files.join("|")
        ));
    }
    if !aod {
        let dots = |img: &mut Bitmap, x: f32, y: f32, count| {
            for i in 0..10 {
                let p = (x + 6. + 12. * i as f32, y + 5.);
                img.stroke(p, p, 3.25, if i < count { ORANGE } else { MUTED });
            }
        };
        for n in 0..=10 {
            let mut row = Bitmap::new(120, 11);
            dots(&mut row, 0., 0., n);
            row.write(&images, &format!("power-{n}.png"))?;
        }
        let list = (0..=100)
            .map(|n| format!("({n}):power-{}.png", n / 10))
            .collect::<Vec<_>>()
            .join("|");
        widgets.push(format!(r#"<Widget Shape="31" Name="battery" X="46" Y="450" Width="120" Height="11" Index_Src="0841" DefaultIndex="70" BitmapList="{list}"/>"#));
        dots(&mut preview, 46., 450., 7);
    }
    preview.write(&images, "preview.png")?;
    let file = dir.join("Orbit.fprj");
    fs::write(
        &file,
        format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<FaceProject DeviceType="466">
  <Screen Title="轨道" Bitmap="preview.png">
    {}
  </Screen>
</FaceProject>
"#,
            widgets.join("\n    ")
        ),
    )?;
    Ok(file)
}

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let folder = std::path::absolute(args.next().context("请给出全新示例目录和十进制 ID")?)?;
    let watchface_id = args
        .next()
        .and_then(|s| s.into_string().ok())
        .context("缺少十进制 ID")?;
    ensure!(
        args.next().is_none()
            && (1..=10).contains(&watchface_id.len())
            && watchface_id.bytes().all(|b| b.is_ascii_digit()),
        "需要新目录和 1 到 10 位十进制 ID"
    );
    fs::create_dir(&folder)
        .with_context(|| format!("请给出尚不存在的目录 {}", folder.display()))?;
    let src = folder.join("src");
    let project = project(&src, false)?;
    self::project(&src.join("AOD"), true)?;
    let req = CompileRequest {
        project,
        output: folder.join("out/Orbit.face"),
        watchface_id,
    };
    let artifact = compile(&req)?;
    let info = inspect(&artifact.path)?;
    ensure!(
        info.watchface_id == req.watchface_id && info.title.as_deref() == Some("轨道"),
        "示例回读不一致"
    );
    println!(
        "{}",
        serde_json::json!({"project":req.project,"artifact":artifact,"inspection":info})
    );
    Ok(())
}
