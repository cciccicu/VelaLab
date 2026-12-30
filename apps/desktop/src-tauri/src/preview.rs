use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use emulator::Session;

/// Use the firmware's installed cover without switching the active face.
pub(super) async fn load(session: &Session, id: &str) -> Result<String> {
    let files = session.files();
    let base = "/data/app/watchface";
    for group in files.list(base).await? {
        if group.kind != 4 || !matches!(group.name.as_str(), "builtin" | "market") {
            continue;
        }
        let root = format!("{base}/{}", group.name);
        if !files
            .list(&root)
            .await?
            .iter()
            .any(|e| e.kind == 4 && e.name == id)
        {
            continue;
        }
        let dir = format!("{root}/{id}");
        let entries = files.list(&dir).await?;
        let name = ["preview.png", "preview.gpu"]
            .into_iter()
            .find(|name| entries.iter().any(|e| e.kind == 8 && e.name == *name))
            .context("此表盘没有可读取的预览图")?;
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join(name);
        files.get(&format!("{dir}/{name}"), &path).await?;
        let data = std::fs::read(path)?;
        let png = if name == "preview.gpu" {
            decode(&data)?
        } else {
            data
        };
        return Ok(format!("data:image/png;base64,{}", STANDARD.encode(png)));
    }
    bail!("设备上没有此表盘的预览目录")
}

// LVGL image header followed by the 192-byte VG Lite descriptor. The GPU
// surface includes alignment padding to the right of each visible BGR row.
fn decode(data: &[u8]) -> Result<Vec<u8>> {
    const START: usize = 4 + 192;
    ensure!(data.len() >= START, "表盘预览文件不完整");
    let word = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap());
    let w = (word(0) >> 10) & 2047;
    let h = word(0) >> 21;
    let stride = word(16) as usize;
    ensure!(
        word(4) == 0x7615600d
            && word(20) == 0x770000
            && w > 0
            && h > 0
            && w <= word(8)
            && h <= word(12)
            && stride >= w as usize * 3,
        "尚不支持此设备的 GPU 预览格式"
    );
    let pixels = data
        .get(START..START + stride * h as usize)
        .context("预览像素不完整")?;
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for row in pixels.chunks_exact(stride) {
        for bgr in row[..w as usize * 3].chunks_exact(3) {
            rgb.extend_from_slice(&[bgr[2], bgr[1], bgr[0]]);
        }
    }
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, w, h);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&rgb)?;
    Ok(png)
}
