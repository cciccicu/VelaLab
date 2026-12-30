//! Local SDK artwork surrounds the framebuffer. Firmware pixels and input
//! coordinates always stay in the model's own coordinate system.

use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use emulator::Model;
use std::{env, fs};

#[derive(serde::Serialize)]
pub struct Skin {
    pub body: String,
    pub width: u32,
    pub height: u32,
    pub x: u32,
    pub y: u32,
}

#[tauri::command]
pub async fn skin(model: String) -> Result<Option<Skin>, String> {
    load(Model::find(&model).map_err(crate::message)?).map_err(crate::message)
}

fn load(model: &Model) -> Result<Option<Skin>> {
    let name = match model.screen {
        [192, 490] => "xiaomi_band",
        [212, 520] => "xiaomi_band_10",
        [336, 480] => "xiaomi_band_pro",
        [432, 514] => "redmi_watch",
        [466, 466] | [480, 480] => match model.astrobox_id {
            "xmws3" => "xiaomi_watch",
            "xmws441" | "xmws541" => "xiaomi_s4_41",
            _ => "xiaomi_s4",
        },
        _ => return Ok(None),
    };
    let Some(home) = env::home_dir() else {
        return Ok(None);
    };
    let dir = home.join(".vela/sdk/skins/builtin").join(name);
    if !dir.try_exists()? {
        return Ok(None);
    }
    let path = dir.join("layout");
    let layout = fs::read_to_string(&path).with_context(|| path.display().to_string())?;
    let [w, h] = pair(&layout, "display", ["width", "height"])?;
    let [x, mut y] = pair(&layout, "part2", ["x", "y"])?;

    // The Band 10 long artwork adds straps above and below the short layout.
    let long = name == "xiaomi_band_10" && dir.join("background_l.png").try_exists()?;
    let path = dir.join(if long {
        "background_l.png"
    } else {
        "background.png"
    });
    let data = fs::read(&path).with_context(|| path.display().to_string())?;
    let mut decoder = png::Decoder::new(std::io::Cursor::new(&data));
    let size = decoder.read_header_info()?;
    let body = format!("data:image/png;base64,{}", STANDARD.encode(&data));
    if long {
        y = size.height.saturating_sub(h) / 2;
    }

    // The 480px round display uses the same proportions as the SDK's 466px bezel.
    let [width, height] = model.screen.map(u32::from);
    ensure!(
        w > 0 && w * height == h * width && x + w <= size.width && y + h <= size.height,
        "外观 {name} 的屏幕区域与设备不符"
    );
    let scale = |v: u32| (v * width + w / 2) / w;
    Ok(Some(Skin {
        body,
        width: scale(size.width),
        height: scale(size.height),
        x: scale(x),
        y: scale(y),
    }))
}

// Only the two flat blocks describing the display and its placement are needed.
fn pair(layout: &str, section: &str, keys: [&str; 2]) -> Result<[u32; 2]> {
    let fields = layout
        .split_once(section)
        .and_then(|(_, tail)| tail.split_once('{'))
        .and_then(|(_, tail)| tail.split_once('}'))
        .map(|(fields, _)| fields)
        .with_context(|| format!("外观布局缺少 {section}"))?;
    let number = |key: &str| {
        let mut words = fields.split_whitespace();
        words
            .find(|word| *word == key)
            .and_then(|_| words.next())
            .and_then(|n| n.parse().ok())
            .with_context(|| format!("外观布局 {section}.{key} 无效"))
    };
    Ok([number(keys[0])?, number(keys[1])?])
}
