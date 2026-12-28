//! Generate a modern watch project with live hours and minutes.
//! The preview illustrates a fixed instant.
//! cargo run --example meridian -p velalab-watchface -- ./sunset 565 00170620
use anyhow::{Context, Result, ensure};
use std::{env, fs, path::Path};
use velalab_watchface::{CompileRequest, compile, inspect};

type Rgba = [u8; 4];
fn draw(w: usize, h: usize, pixel: impl Fn(usize, usize) -> Rgba) -> Vec<u8> {
    let mut buf = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            buf.extend(pixel(x, y));
        }
    }
    buf
}
fn save(dir: &Path, name: &str, w: usize, h: usize, pixels: &[u8]) -> Result<()> {
    let mut enc = png::Encoder::new(fs::File::create(dir.join(name))?, w as u32, h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header()?;
    writer.write_image_data(pixels)?;
    writer.finish()?;
    Ok(())
}

fn blend(a: Rgba, b: Rgba, k: usize) -> Rgba {
    std::array::from_fn(|c| ((usize::from(a[c]) * (32 - k) + usize::from(b[c]) * k) / 32) as u8)
}

fn sky(x: usize, y: usize, w: usize, h: usize) -> Rgba {
    let u = x * 1000 / w;
    let v = y * 1000 / h;
    let horizon = 736;
    let radius = 128;
    let distance = u.abs_diff(500);
    let line = 640 + ((u + 140) % 320).abs_diff(160) / 3 + ((u + 10) % 76).abs_diff(38) / 2;
    let front = 628 + 122 * distance.abs_diff(500) / 500 + ((u + 59) % 110).abs_diff(55) / 2;
    if v >= horizon {
        let band = (v - horizon) / 12;
        let width = (174usize.saturating_sub(band * 10)) * (3 + (band * 7) % 11) / 16;
        if distance < width && (v - horizon) % 12 < 5 && band < 15 {
            return blend([255, 153, 94, 255], [64, 56, 100, 255], band * 2);
        }
        return blend(
            [50, 52, 101, 255],
            [5, 14, 35, 255],
            ((v - horizon) * 32 / 245).min(32),
        );
    }
    if v > front {
        return [23, 26, 58, 255];
    }
    if v > line {
        return [81, 46, 93, 255];
    }
    let dy = v.abs_diff(682) * h / w;
    if distance * distance + dy * dy < radius * radius && (v < 615 || v % 24 < 18) {
        return blend(
            [255, 236, 154, 255],
            [255, 92, 77, 255],
            v.saturating_sub(550).min(192) / 6,
        );
    }
    for (sx, sy) in [
        (438, 111),
        (319, 177),
        (570, 149),
        (683, 205),
        (199, 296),
        (793, 165),
        (92, 259),
        (736, 80),
    ] {
        let (dx, dy) = (u.abs_diff(sx), v.abs_diff(sy) * h / w);
        if dx + dy < 9 && dx.min(dy) < 2 {
            return [144, 190, 218, 255];
        }
    }
    if v < 440 {
        return blend([6, 16, 36, 255], [24, 35, 74, 255], v * 32 / 440);
    }
    blend([24, 35, 74, 255], [207, 81, 104, 255], (v - 440) * 32 / 296)
}

// Seven strokes with clipped corners. The last cell is the minus sign.
fn digit(index: usize, unit: usize, ink: Rgba) -> Vec<u8> {
    let strokes = [
        0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f, 0x40,
    ][index];
    draw(6 * unit, 9 * unit, |x, y| {
        let px = (2 * x + 1) as isize - 5 * unit as isize;
        let py = (2 * y + 1) as isize - 9 * unit as isize;
        let u = unit as isize;
        let lit = [(0, -8), (4, -4), (4, 4), (0, 8), (-4, 4), (-4, -4), (0, 0)]
            .iter()
            .enumerate()
            .any(|(i, &(cx, cy))| {
                let (dx, dy) = ((px - cx * u).abs(), (py - cy * u).abs());
                let (across, along) = if cx == 0 { (dy, dx) } else { (dx, dy) };
                strokes & (1 << i) != 0 && across < u && across + along < 4 * u
            });
        if lit { ink } else { [0; 4] }
    })
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    ensure!(
        args.len() == 3,
        "用法：meridian <新目录> <DeviceType> <表盘ID>"
    );
    let root = std::path::absolute(&args[0])?;
    let model = args[1]
        .to_str()
        .context("设备编号应为十进制")?
        .parse::<u32>()?;
    let id = args[2].to_str().context("ID 应为十进制")?.to_owned();
    let profile = velalab_watchface::profile(model)?;
    let (w, h) = profile.canvas;
    let (pw, ph) = profile.preview_sizes[0];
    let [w, h, pw, ph] = [w, h, pw, ph].map(usize::from);
    let src = root.join("src");
    let images = src.join("images");
    fs::create_dir(&root).context("需要尚不存在的新目录")?;
    fs::create_dir_all(&images)?;
    let mut canvas = draw(w, h, |x, y| sky(x, y, w, h));
    save(&images, "horizon.png", w, h, &canvas)?;
    let cover_file = "dusk.png";
    let mut xml = format!(
        r#"<FaceProject DeviceType="{model}">
 <Screen Bitmap="{cover_file}" Title="Meridian">
  <Widget Shape="30" Name="landscape" X="0" Y="0" Width="{w}" Height="{h}" Bitmap="horizon.png"/>
"#
    );
    let tall = h * 10 > w * 17;
    let unit = if tall {
        (w / 16).min(h * 44 / 2000)
    } else {
        w / 32
    };
    let (gw, gh) = (6 * unit, 9 * unit);
    let x0 = if tall {
        (w - 11 * unit) / 2
    } else {
        (w - 25 * unit) / 2
    };
    let y0 = if tall {
        (h * 56 / 100).saturating_sub(20 * unit)
    } else {
        h * 36 / 100 - gh / 2
    };
    let mut paint = |x: usize, y: usize, width: usize, pixels: &[u8]| {
        for (i, c) in pixels.chunks_exact(4).enumerate() {
            if c[3] > 0 {
                let k = ((y + i / width) * w + x + i % width) * 4;
                canvas[k..k + 4].copy_from_slice(c);
            }
        }
    };
    for (j, ink) in [[244, 247, 244, 255], [255, 192, 122, 255]]
        .into_iter()
        .enumerate()
    {
        let x = x0 + if tall { 0 } else { j * 14 * unit };
        let y = y0 + if tall { j * 11 * unit } else { 0 };
        let mut list = vec![];
        for i in 0..=10 {
            let name = format!("d{j}_{i}.png");
            let pixels = digit(i, unit, ink);
            save(&images, &name, gw, gh, &pixels)?;
            for k in 0..2 {
                if [1, 9, 2, 8][2 * j + k] == i {
                    paint(x + k * gw, y, gw, &pixels);
                }
            }
            list.push(name);
        }
        let files = list.join("|");
        let (source, name) = if j == 0 {
            ("0811", "hours")
        } else {
            ("1011", "minutes")
        };
        let width = gw * 2;
        xml += &format!(
            r#"  <Widget Name="{name}" Shape="32" X="{x}" Y="{y}" Width="{width}" Height="{gh}" Alpha="255" Visible_Src="0" Value_Src="{source}" Digits="2" Alignment="0" Spacing="0" Blanking="0" BitmapList="{files}"/>
"#
        );
    }
    if !tall {
        let x = x0 + 12 * unit;
        let dots = draw(unit, gh, |_, y| {
            if matches!(y / unit, 2 | 6) {
                [249, 117, 106, 255]
            } else {
                [0; 4]
            }
        });
        save(&images, "dots.png", unit, gh, &dots)?;
        paint(x, y0, unit, &dots);
        xml += &format!(
            r#"  <Widget Shape="30" Name="3A_delimiter" X="{x}" Y="{y0}" Width="{unit}" Height="{gh}" Bitmap="dots.png"/>
"#
        );
    }
    xml += " </Screen>\n</FaceProject>\n";
    let cover = draw(pw, ph, |x, y| {
        let p = 4 * ((y * h / ph) * w + x * w / pw);
        [canvas[p], canvas[p + 1], canvas[p + 2], 255]
    });
    save(&images, cover_file, pw, ph, &cover)?;
    let project = src.join("Meridian.fprj");
    fs::write(&project, xml)?;
    let artifact = compile(&CompileRequest {
        project,
        output: root.join("out/Meridian.face"),
        watchface_id: id,
    })?;
    let checked = inspect(&artifact.path)?;
    ensure!(
        checked.bytes == artifact.bytes && checked.watchface_id == artifact.watchface_id,
        "回读元数据不一致"
    );
    println!(
        "{}",
        serde_json::json!({"device":model,"id":artifact.watchface_id,"path":artifact.path,"bytes":artifact.bytes})
    );
    Ok(())
}
