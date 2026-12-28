//! An editable, two-style chronograph with a low-power page. Generate the
//! project for a catalogue target, then compile the .fprj with either CLI.
//! cargo run -p velalab-watchface --example relay -- ./demo xmb10p <bold.ttf>
mod common;
use ab_glyph::{Font, FontRef, ScaleFont};
use anyhow::Result;
use common::Image;
use std::fs;

fn main() -> Result<()> {
    let (root, target, bytes) = common::start("relay")?;
    let profile = target.profile;
    let font = FontRef::try_from_slice(&bytes)?;
    let (w, h) = (i32::from(profile.canvas.0), i32::from(profile.canvas.1));
    let device = profile.device_type;
    let x = w / 2;
    let y = h / 2;
    let time_size = (w * 2 / 5).min(117);
    let clock_y = y + 20;
    let dial_y = y - 129;
    for (i, (name, ink, accent, base, muted)) in [
        (
            "Relay",
            0xfaf1dcff_u32,
            0x64efd2ff_u32,
            0x101c23ff,
            0x34454fff,
        ),
        ("Ember", 0xffedd7ff, 0xff935bff, 0x25171eff, 0x573c43ff),
        ("Night", 0x889c9eff, 0x889c9eff, 0x000000ff, 0x000000ff),
    ]
    .into_iter()
    .enumerate()
    {
        let aod = i == 2;
        let dir = if aod {
            root.join("AOD")
        } else {
            root.to_owned()
        };
        let media = dir.join("images");
        fs::create_dir_all(media.join(name))?;
        fs::write(dir.join("digits.ttf"), &bytes)?;
        let mut bg = Image::new(w, h, base);
        let mut body = format!(
            r#"    <Widget Shape="30" Bitmap="{name}/face.png"/>
"#
        );
        let digits = |label: &str, src: &str, center: i32, cy: i32, size: i32, color: u32| {
            format!(
                r#"    <Widget Shape="32" Name="{label}" X="{center}" Y="{top}" Digits="{n}" Alignment="1" Blanking="{blank}" Value_Src="{src}" v:font="digits.ttf" v:size="{size}" v:color="{rgb:06x}"/>
"#,
                top = cy - (size * 33 / 100),
                n = if label == "battery" { 3 } else { 2 },
                blank = u8::from(label == "battery"),
                rgb = color >> 8
            )
        };
        // A centered numeric widget takes its editor X on the left.
        let number = |label: &str, src: &str, cx: i32, cy: i32, size: i32, color: u32| {
            let face = font.as_scaled(size as f32);
            let width = "0123456789-"
                .chars()
                .filter_map(|c| font.outline_glyph(face.scaled_glyph(c)))
                .map(|g| g.px_bounds().width() as i32)
                .max()
                .unwrap_or(0);
            digits(
                label,
                src,
                cx - width * (if label == "battery" { 3 } else { 2 }) / 2,
                cy,
                size,
                color,
            )
        };
        let delta = time_size * 58 / 100;
        body += &number("hour", "0811", x - delta, clock_y, time_size, ink);
        body += &number("minute", "1011", x + delta, clock_y, time_size, accent);
        for cy in [clock_y - time_size / 7, clock_y + time_size / 7] {
            bg.disc(x, cy, (time_size / 24).max(3), accent);
        }
        if !aod {
            let save = |img: &Image, file: &str| img.save(&media.join(name), file);
            bg.disc(x, dial_y, 69, muted);
            bg.disc(x, dial_y, 63, base);
            for tick in 0..60 {
                let (sin, cos) = (std::f32::consts::TAU * tick as f32 / 60.).sin_cos();
                let u = x + (sin * 55.).round() as i32;
                let v = dial_y - (cos * 55.).round() as i32;
                let strong = tick % 5 == 0;
                bg.disc(
                    u,
                    v,
                    if strong { 2 } else { 1 },
                    if strong { ink } else { muted },
                );
            }
            bg.text(&font, "S E C", 15, x, dial_y + 23, accent);
            body += &number("second", "1811", x, dial_y - 6, 50, ink);
            body += &number("day", "1812", x + 32, y - 36, 24, ink);
            body += &number("battery", "0841", x - 6, y + 111, 27, ink);
            bg.text(&font, "%", 20, x + 26, y + 111, accent);
            for (j, label) in ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"]
                .iter()
                .enumerate()
            {
                let mut weekday = Image::new(64, 28, 0);
                weekday.text(&font, label, 24, 32, 14, accent);
                save(&weekday, &format!("day{j}.png"))?;
            }
            let days = (0..7)
                .map(|j| format!("{name}/day{j}.png"))
                .collect::<Vec<_>>()
                .join("|");
            save(&Image::new(144, 144, accent), "arc.png")?;
            save(&Image::new(148, 14, accent), "level.png")?;
            let mut point = Image::new(10, 62, 0);
            point.disc(5, 5, 4, 0xff6346ff);
            save(&point, "needle.png")?;
            for j in 0..148 {
                bg.disc(x - 74 + j, y + 80, 4, muted);
            }
            // A single APNG is enough for both the editor and the compiler.
            let file = fs::File::create(media.join(name).join("pulse.png"))?;
            let mut encoder = png::Encoder::new(file, 40, 26);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_animated(8, 0)?;
            encoder.set_frame_delay(1, 5)?;
            let mut strip = encoder.write_header()?;
            for frame in 0..8 {
                let mut pulse = Image::new(40, 26, 0);
                for j in 0..5 {
                    let r = 2 + (frame + j * 2) % 8;
                    for v in 13 - r..=13 + r {
                        pulse.disc(4 + 8 * j, v, 2, accent);
                    }
                }
                strip.write_image_data(&pulse.pixels)?;
            }
            strip.finish()?;
            let mut button = Image::new(104, 42, 0);
            for j in 20..84 {
                button.disc(j, 21, 19, accent);
            }
            button.text(&font, "TIMER", 20, 52, 21, base);
            save(&button, "timer.png")?;
            body += &format!(
                r#"    <Widget Shape="1001" Name="weekday" X="{week}" Y="{wy}" BitmapList="{days}"/>
    <Widget Shape="29" Name="seconds" X="{dx}" Y="{dy}" Width="144" Height="144" Rotate_xc="72" Rotate_yc="72" Radius="66" Line_Width="5" Range_Val_Src="1811" Range_Min="0" Range_Max="60" StartAngle="0" EndAngle="360" Foreground_ImageName="{name}/arc.png"/>
    <Widget Shape="27" Name="sweep" X="{dx}" Y="{dy}" Width="144" Height="144" SecondHand_Image="{name}/needle.png" SecondImage_rotate_xc="5" SecondImage_rotate_yc="60"/>
    <Widget Shape="42" Name="lineprogress_battery" X="{lx}" Y="{ly}" Width="148" Height="14" Rotate_xc="3" Rotate_yc="7" StartAngle="145" EndAngle="7" Range_Val_Src="0841" Range_Max="100" Line_Width="7" Foreground_ImageName="{name}/level.png"/>
    <Widget Shape="41" Name="wave" X="{ax}" Y="{ay}" v:animation="{name}/pulse.png"/>
    <Widget Shape="30" Name="btn_[timer]" X="{tx}" Y="{ty}" Width="104" Height="42" Bitmap="{name}/timer.png"/>
"#,
                week = x - 55,
                wy = y - 50,
                dx = x - 72,
                dy = dial_y - 72,
                lx = x - 74,
                ly = y + 73,
                ax = x - 78,
                ay = y + 98,
                tx = x - 52,
                ty = y + 133
            );
        }
        bg.save(&media.join(name), "face.png")?;
        let options = if i == 0 {
            r#" v:format="i8-rle" v:themes="Ember.fprj" v:version="68097""#
        } else {
            ""
        };
        let cover = if !aod {
            bg.text(&font, "10", time_size, x - delta, clock_y, ink);
            bg.text(&font, "08", time_size, x + delta, clock_y, accent);
            bg.text(&font, "32", 50, x, dial_y - 6, ink);
            bg.text(&font, "MON   28", 24, x, y - 36, accent);
            bg.text(&font, "86 %", 24, x, y + 111, accent);
            bg.text(&font, "TIMER", 20, x, y + 155, accent);
            bg.preview(profile.preview_sizes[0])
                .save(&media.join(name), "cover.png")?;
            format!(r#" Bitmap="{name}/cover.png""#)
        } else {
            String::new()
        };
        fs::write(
            dir.join(format!("{name}.fprj")),
            format!(
                r#"<FaceProject DeviceType="{device}" xmlns:v="urn:velalab:watchface"{options}>
  <Screen Title="{name}"{cover}>
{body}  </Screen>
</FaceProject>
"#
            ),
        )?;
    }
    println!("{}", root.join("Relay.fprj").display());
    Ok(())
}
