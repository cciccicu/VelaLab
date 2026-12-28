//! The firmware plays a fixed-rate atlas, not a GIF/APNG byte stream.
//! Compose dirty rectangles before retiming, so a repeated or reversed
//! frame is independent of the previous one.
use super::{
    Kind, Page, Picture, THEME_NAMESPACE, brackets, files, parse, resource, source, subdirectory,
};
use crate::engine::assets::resolve;
use anyhow::{Context, Result, bail, ensure};
use png::{BlendOp, DisposeOp};
use roxmltree::Node;

pub(super) fn parse_widget(
    n: Node<'_, '_>,
    name: &str,
    page: &mut Page,
    files: Vec<String>,
) -> Result<Kind> {
    let attr = |key| n.attribute((THEME_NAMESPACE, key));
    for key in ["Value_Src", "Index_Src"] {
        if let Some(value) = n.attribute(key) {
            ensure!(source(value, key)? == [0; 2], "动画不能同时由 {key} 选择帧");
        }
    }
    let (repeat, interval): (Option<u16>, Option<u16>) = if name.starts_with("anim_") {
        ensure!(
            attr("repeat").is_none() && attr("interval-ms").is_none(),
            "不能同时用 anim_ 名称和 v:repeat、v:interval-ms 设置播放参数"
        );
        let (r, d) = brackets(name)?
            .split_once('@')
            .context("动画名称应为 anim_名称[重复次数@毫秒]")?;
        (Some(parse(r, "重复次数")?), Some(parse(d, "帧间隔")?))
    } else {
        (
            attr("repeat").map(|v| parse(v, "v:repeat")).transpose()?,
            attr("interval-ms")
                .map(|v| parse(v, "v:interval-ms"))
                .transpose()?,
        )
    };
    ensure!(interval != Some(0), "动画帧间隔必须大于 0");
    let (mut frames, plays) = if let Some(path) = attr("animation") {
        let dir = subdirectory(&page.dir, "images")?.context("动画工程缺少 images 目录")?;
        let bytes = files::read(&resolve(&dir, &resource(path)?)?, files::MAX_PNG)?;
        let mut frames = vec![];
        let mut push = |pic: Picture, ms: u32| {
            ensure!(frames.len() < 255, "动画超过 255 帧");
            let ms = interval.map(u32::from).unwrap_or(ms);
            ensure!(
                ms > 0,
                "第 {} 帧时长不足 1 毫秒，请设置 v:interval-ms",
                frames.len() + 1
            );
            frames.push((page.add_picture(pic)?, ms));
            Ok(())
        };
        let plays = if bytes.starts_with(b"GIF8") {
            read_gif(&bytes, &mut push)
        } else {
            read_apng(&bytes, &mut push)
        }
        .with_context(|| format!("读取 GIF 或 APNG {path:?}"))?;
        (frames, plays)
    } else {
        let ms = u32::from(interval.context("PNG 序列动画需要 v:interval-ms")?);
        (files.into_iter().map(|file| (file, ms)).collect(), 0)
    };
    let repeat = u16::try_from(repeat.map(u32::from).unwrap_or(plays))
        .context("动画播放超过 65535 次，请指定 v:repeat")?;
    ensure!(frames.len() >= 2, "动画至少需要两帧");
    match attr("play").unwrap_or("forward") {
        "forward" => (),
        "reverse" => frames.reverse(),
        "ping-pong" => {
            for i in (1..frames.len() - 1).rev() {
                frames.push(frames[i].clone());
            }
        }
        value => bail!("v:play={value:?} 应为 forward、reverse 或 ping-pong"),
    }
    // Use the greatest common divisor to represent each hold exactly with
    // the fewest atlas entries. Never silently speed up a complex sequence.
    let delay = frames.iter().fold(0, |mut a, &(_, mut b)| {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a
    });
    let mut files = vec![];
    for (file, ms) in frames {
        let count = (ms / delay) as usize;
        ensure!(
            files.len() + count <= 255,
            "按 {delay} 毫秒展开后动画超过 255 帧，请调整原始帧时长或指定 v:interval-ms"
        );
        files.extend(std::iter::repeat_n(file, count));
    }
    Ok(Kind::Animation {
        files,
        repeat,
        delay: u16::try_from(delay).context("帧间隔超过 65535 毫秒，请指定 v:interval-ms")?,
    })
}

fn read_gif(bytes: &[u8], push: &mut impl FnMut(Picture, u32) -> Result<()>) -> Result<u32> {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    options.check_frame_consistency(true);
    let mut reader = options.read_info(bytes)?;
    let mut canvas = Canvas::new(reader.width().into(), reader.height().into())?;
    while let Some(frame) = reader.read_next_frame()? {
        let dispose = match frame.dispose {
            gif::DisposalMethod::Background => DisposeOp::Background,
            gif::DisposalMethod::Previous => DisposeOp::Previous,
            _ => DisposeOp::None,
        };
        let picture = canvas.draw(
            (frame.left.into(), frame.top.into()),
            (frame.width, frame.height),
            &frame.buffer,
            BlendOp::Over,
            dispose,
        )?;
        push(picture, u32::from(frame.delay) * 10)?;
    }
    // GIF's NETSCAPE count specifies repeats after the first showing.
    Ok(match reader.repeat() {
        gif::Repeat::Infinite => 0,
        gif::Repeat::Finite(n) => u32::from(n) + 1,
    })
}

fn read_apng(bytes: &[u8], push: &mut impl FnMut(Picture, u32) -> Result<()>) -> Result<u32> {
    let mut reader = Picture::png_reader(bytes)?;
    let info = reader.info();
    let anim = info
        .animation_control
        .context("v:animation 需要动态 GIF 或 APNG")?;
    ensure!(
        (2..=255).contains(&anim.num_frames),
        "APNG 应包含 2 至 255 帧"
    );
    let mut canvas = Canvas::new(info.width, info.height)?;
    if info.frame_control.is_none() {
        // Optional non-animated fallback. It never initializes the canvas.
        Picture::next_png(&mut reader)?;
    }
    for _ in 0..anim.num_frames {
        let p = Picture::next_png(&mut reader)?;
        let fc = reader.info().frame_control.context("缺少 APNG 帧控制块")?;
        let den = if fc.delay_den == 0 {
            100
        } else {
            u32::from(fc.delay_den)
        };
        let ms = (u32::from(fc.delay_num) * 1000 + den / 2) / den;
        let picture = canvas.draw(
            (fc.x_offset, fc.y_offset),
            (p.width, p.height),
            &p.rgba,
            fc.blend_op,
            fc.dispose_op,
        )?;
        push(picture, ms)?;
    }
    reader.finish()?;
    Ok(anim.num_plays)
}

struct Canvas(Picture);

impl Canvas {
    fn new(w: u32, h: u32) -> Result<Self> {
        let pixels = files::pixels(w, h)?;
        Ok(Self(Picture {
            width: w as u16,
            height: h as u16,
            rgba: vec![0; pixels * 4],
        }))
    }

    fn draw(
        &mut self,
        (x, y): (u32, u32),
        (w, h): (u16, u16),
        rgba: &[u8],
        blend: BlendOp,
        dispose: DisposeOp,
    ) -> Result<Picture> {
        let canvas = &mut self.0;
        ensure!(
            x <= u32::from(canvas.width.saturating_sub(w))
                && y <= u32::from(canvas.height.saturating_sub(h))
                && (1..=canvas.width).contains(&w)
                && (1..=canvas.height).contains(&h)
                && rgba.len() == 4 * w as usize * h as usize,
            "动画子帧尺寸或位置无效"
        );
        let mut output = canvas.clone();
        let stride = canvas.width as usize * 4;
        for (row, src) in rgba.chunks_exact(w as usize * 4).enumerate() {
            let begin = (y as usize + row) * stride + x as usize * 4;
            let region = begin..begin + src.len();
            let dst = &mut output.rgba[region.clone()];
            match blend {
                BlendOp::Source => dst.copy_from_slice(src),
                BlendOp::Over => {
                    for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                        over(d, s);
                    }
                }
            }
            match dispose {
                DisposeOp::None => canvas.rgba[region].copy_from_slice(dst),
                DisposeOp::Background => canvas.rgba[region].fill(0),
                DisposeOp::Previous => (),
            }
        }
        Ok(output)
    }
}

// Straight alpha, one rounding operation per output channel.
fn over(dst: &mut [u8], src: &[u8]) {
    let a = u32::from(src[3]);
    if a == 0 {
        return;
    }
    let b = u32::from(dst[3]) * (255 - a);
    let total = a * 255 + b;
    for k in 0..3 {
        dst[k] = ((u32::from(src[k]) * a * 255 + u32::from(dst[k]) * b + total / 2) / total) as u8;
    }
    dst[3] = ((total + 127) / 255) as u8;
}
