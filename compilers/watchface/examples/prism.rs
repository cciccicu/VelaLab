//! A single-source watchface with a user-selectable complication and palette.
//! cargo run -p velalab-watchface --example prism -- ./demo xmb11 <bold.ttf>
mod common;
use ab_glyph::{Font, FontRef, ScaleFont};
use anyhow::Result;
use common::Image;
use std::fs;

const INK: u32 = 0xf5f3eaff;
const BASE: u32 = 0x0a0e18ff;
const TILE: u32 = 0x1c2638ff;
const COLORS: [u32; 3] = [0x6ae4ccff, 0xff9969ff, 0xb59bffff];

// Draw each pixel once to keep the rounded edges antialiased.
fn panel(image: &mut Image, x: i32, y: i32, w: i32, h: i32, color: u32) {
    let r = h / 4;
    for i in 0..w {
        for j in 0..h {
            let dx = i - i.clamp(r, w - 1 - r);
            let dy = j - j.clamp(r, h - 1 - r);
            let edge = r as f32 + 0.5 - ((dx * dx + dy * dy) as f32).sqrt();
            image.dot(x + i, y + j, color, edge);
        }
    }
}

fn main() -> Result<()> {
    let (root, target, bytes) = common::start("prism")?;
    let profile = target.profile;
    let font = FontRef::try_from_slice(&bytes)?;
    let images = root.join("images");
    fs::create_dir(&images)?;
    fs::write(root.join("face.ttf"), &bytes)?;
    let (w, h) = (i32::from(profile.canvas.0), i32::from(profile.canvas.1));
    let (cx, cy) = (w / 2, h / 2);
    let accent = COLORS[0];
    // A live HH:MM occupies four cells as wide as the broadest digit
    // plus the separator. Fitting just the preview string clips wider fonts.
    let size = (12..=(w * 37 / 100).min(121))
        .rev()
        .find(|&px| {
            let scaled = font.as_scaled(px as f32);
            let width = |c| scaled.h_advance(scaled.glyph_id(c)).ceil() as i32;
            let digit = "0123456789-".chars().map(width).max().unwrap_or(0);
            4 * digit + width(':') <= w - 6
        })
        .ok_or_else(|| anyhow::anyhow!("所选字体的时间数字过宽"))?;
    let clock_y = cy - 23;
    let tile_y = cy + 85;
    let tile_x = cx - 74;
    let mut cover = Image::new(w, h, BASE);
    cover.save(&images, "base.png")?;
    let mut tile = Image::new(148, 94, 0);
    panel(&mut tile, 0, 0, 148, 94, TILE);
    panel(&mut cover, tile_x, tile_y, 148, 94, TILE);
    tile.save(&images, "tile.png")?;
    let swatches = COLORS.map(|rgba| format!("{:06x}", rgba >> 8));
    for (name, rgba) in swatches.iter().zip(COLORS) {
        let folder = images.join(name);
        fs::create_dir(&folder)?;
        Image::new(116, 12, rgba).save(&folder, "trace.png")?;
    }
    let mut track = Image::new(116, 12, 0);
    for x in 5..111 {
        track.disc(x, 6, 3, TILE);
        cover.disc(cx - 79 + x, cy + 53, 3, if x < 79 { accent } else { TILE });
    }
    track.save(&images, "track.png")?;

    // Choice artwork has its own pixel size in the small firmware editor.
    // Some editors draw focus art in preview coordinates, others
    // downsample the slot along with the full-size watchface.
    let (tw, th) = match target.id {
        "xmb11" | "xmb11nfc" | "xmws541" => (148, 94),
        "xmb9" | "xmb10" | "xmb10nfc" => (94, 60),
        _ => (102, 65),
    };
    let mut slot = Image::new(tw, th, 0);
    panel(&mut slot, 0, 0, tw, th, 0x324354ff);
    let mut choices = String::new();
    for (name, zh_cn, zh_tw, route, sources, format) in [
        ("Steps", "步数", "步數", "steps", "@steps", "{0}"),
        (
            "Alarm",
            "闹钟",
            "鬧鐘",
            "alarm",
            "@alarm_hour|@alarm_minute",
            "{0:D2}:{1:D2}",
        ),
        (
            "Weather",
            "天气",
            "天氣",
            "weather",
            "@temperature",
            "{0:D2} C",
        ),
        ("Timer", "计时器", "計時器", "timer", "0", "START"),
    ] {
        let title = name.to_ascii_uppercase();
        let mut thumb = slot.clone();
        thumb.text(&font, name, th * 3 / 10, tw / 2, th / 2, accent);
        thumb.save(&images, &format!("{route}.png"))?;
        choices += &format!(
            r#"      <Widget Shape="34" Name="{name}" v:thumbnail="{route}.png" v:lang-zh-cn="{zh_cn}" v:lang-zh-tw="{zh_tw}" Width="148" Height="94" v:action="{route}">
        <Widget Shape="30" Bitmap="tile.png"/>
        <Widget Shape="33" Format="{title}" Y="8" Width="148" Height="30" Alignment="1" v:font="face.ttf" v:size="19" v:color="{{color}}"/>
        <Widget Shape="33" Format="{format}" MaxLength="5" Data_Src_List="{sources}" Y="35" Width="148" Height="48" Alignment="1" v:font="face.ttf" v:size="40" v:color="f5f3ea"/>
      </Widget>
"#
        );
    }
    // Use different images for the tappable region and the list of choices.
    slot.text(&font, "EDIT", th * 3 / 10, tw / 2, th / 2, INK);
    slot.save(&images, "edit.png")?;
    cover.text(&font, "MON   28", 28, cx, cy - 140, accent);
    cover.text(&font, "88%", 18, cx, cy - 95, INK);
    cover.text(&font, "10:08", size, cx, clock_y, INK);
    cover.text(&font, "42", 25, cx + 62, cy + 53, accent);
    cover.text(&font, "STEPS", 19, cx, tile_y + 23, accent);
    cover.text(&font, "8276", 40, cx, tile_y + 59, INK);
    cover
        .preview(profile.preview_sizes[0])
        .save(&images, "cover.png")?;

    let xml = format!(
        r#"<FaceProject DeviceType="{device}" xmlns:v="urn:velalab:watchface" v:format="i8-rle" v:colors="{colors}" v:version="73600" v:lang-zh-cn="棱镜" v:lang-zh-tw="稜鏡">
  <Screen Title="Prism" Bitmap="cover.png" v:theme="Prism">
    <Widget Shape="30" Bitmap="base.png"/>
    <Widget Shape="34" Y="{date}" Width="{w}" Height="38" v:layout="row" v:gap="10">
      <Widget Shape="33" Format="{{0}}" Data_Src_List="@weekday" v:values="0:SUN|1:MON|2:TUE|3:WED|4:THU|5:FRI|6:SAT"
        v:font="face.ttf" v:size="28" v:color="{{color}}" Height="38" Alignment="1"/>
      <Widget Shape="33" Format="{{0:D2}}" Data_Src_List="@day" v:font="face.ttf" v:size="28" v:color="{{color}}" Height="38"/>
    </Widget>
    <Widget Shape="34" Y="{period}" Width="{w}" Height="24" v:layout="row" v:gap="1">
      <Widget Shape="33" Format="{{0}}" Data_Src_List="@battery" MaxLength="3" Height="24" v:font="face.ttf" v:size="18" v:color="f5f3ea"/>
      <Widget Shape="33" Format="%" Height="24" v:font="face.ttf" v:size="18" v:color="f5f3ea"/>
    </Widget>
    <Widget Shape="33" Format="{{0:D2}}:{{1:D2}}" Data_Src_List="@hour|@minute" Width="{w}" Height="122" Alignment="1"
      Y="{time}" v:font="face.ttf" v:size="{size}" v:color="f5f3ea"/>
    <Widget Shape="42" Name="lineprogress_seconds" X="{tx}" Y="{ty}" Width="116" Height="12" Rotate_xc="5" Rotate_yc="6"
      StartAngle="110" EndAngle="6" Range_Val_Src="@second" Range_Max="59" Line_Width="6"
      Background_ImageName="track.png" Foreground_ImageName="{{color}}/trace.png"/>
    <Widget Shape="33" Format="{{0:D2}}" Data_Src_List="@second" X="{sx}" Y="{sy}" Width="40" Height="36" Alignment="1"
      v:font="face.ttf" v:size="25" v:color="{{color}}"/>
    <Widget Shape="34" v:options="1" v:focus="edit.png" X="{tile_x}" Y="{tile_y}">
{choices}    </Widget>
  </Screen>
  <Screen v:theme="Prism" v:aod="1">
    <Widget Shape="33" Format="{{0:D2}}:{{1:D2}}" Data_Src_List="@hour|@minute" Width="{w}" Height="122" Alignment="1"
      Y="{time}" v:font="face.ttf" v:size="{size}" v:color="768386"/>
    <Widget Shape="33" Format="{{0:D2}} / {{1:D2}}" Data_Src_List="@month|@day" Y="{ty}" Width="{w}" Height="36" Alignment="1"
      v:font="face.ttf" v:size="28" v:color="768386"/>
  </Screen>
</FaceProject>
"#,
        device = profile.device_type,
        colors = swatches.join("|"),
        date = cy - 159,
        period = cy - 107,
        time = clock_y - 61,
        tx = cx - 79,
        ty = cy + 47,
        sx = cx + 42,
        sy = cy + 35
    );
    let file = root.join("Prism.fprj");
    fs::write(&file, xml)?;
    println!("{}", file.display());
    Ok(())
}
