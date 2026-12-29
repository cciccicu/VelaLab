//! Turn GIF/APNG disposal and variable frame holds into a fixed-rate
//! native sequence. Every frame is independent of its predecessor.
use super::{
    assets::resolve,
    files,
    model::{ImageRef, Page},
    picture::Picture,
};
use anyhow::{Context, Result, bail, ensure};
use png::{BlendOp, DisposeOp};

#[derive(Clone, PartialEq)]
pub(super) struct Clip {
    pub files: Vec<ImageRef>,
    pub pause_frame: Option<u8>,
}

#[derive(Clone, PartialEq)]
pub(super) struct Animation {
    pub clips: Vec<Clip>,
    pub repeat: u16,
    pub delay: u16,
}

impl Animation {
    pub fn single(files: Vec<ImageRef>, repeat: u16, delay: u16) -> Self {
        Self {
            clips: vec![Clip {
                files,
                pause_frame: None,
            }],
            repeat,
            delay,
        }
    }

    pub fn first(&self) -> Result<&ImageRef> {
        self.clips
            .first()
            .and_then(|c| c.files.first())
            .context("动画缺少首帧")
    }

    pub fn needs_clips(&self) -> bool {
        self.clips.len() > 1 || self.clips.iter().any(|c| c.pause_frame.is_some())
    }

    // All clips share a single timer. Fit that timer to the original
    // boundaries together, before duplicating any source frames.
    pub fn schedule(parts: Vec<Timeline>, tolerance_ms: u16) -> Result<Self> {
        let first = parts.first().context("动画需要至少一个片段")?;
        let repeat = first.repeat;
        let margin = u64::from(tolerance_ms);
        let tick = common_tick(&parts, margin)?;
        let mut clips = Vec::with_capacity(parts.len());
        for part in parts {
            let count = frame_count(&part.ends, tick, margin).context("动画帧数越界")?;
            let steps =
                boundaries(&part.ends, tick, count, margin).context("无法分配动画帧时长")?;
            let pause_frame = part
                .pause
                .map(|i| if i == 0 { 0 } else { steps[i - 1] as u8 });
            let mut files = Vec::with_capacity(count as usize);
            for (file, end) in part.files.into_iter().zip(steps) {
                files.resize(end, file);
            }
            clips.push(Clip { files, pause_frame });
        }
        Ok(Self {
            clips,
            repeat,
            delay: tick as u16,
        })
    }
}

pub(super) struct Timeline {
    files: Vec<ImageRef>,
    ends: Vec<u64>,
    pause: Option<usize>,
    repeat: u16,
}

#[derive(Clone, Copy, Default)]
pub(super) enum Order {
    #[default]
    Forward,
    Reverse,
    PingPong,
}

impl Order {
    pub fn parse(value: &str) -> Result<Self> {
        Ok(match value {
            "forward" => Self::Forward,
            "reverse" => Self::Reverse,
            "ping-pong" => Self::PingPong,
            _ => bail!("播放顺序 {value:?} 应为 forward、reverse 或 ping-pong"),
        })
    }
}

#[derive(Default)]
pub(super) struct Playback {
    pub repeat: Option<u16>,
    pub pause_frame: Option<u8>,
    pub order: Order,
    pub tolerance_ms: u16,
}

impl Playback {
    pub fn container(
        &self,
        page: &mut Page,
        path: &str,
        interval: Option<u16>,
    ) -> Result<Timeline> {
        let bytes = files::read(&resolve(&page.image_root, path)?, files::MAX_PNG)?;
        let mut frames = vec![];
        let mut push = |pic: Picture, ms: u32| {
            ensure!(frames.len() < 255, "动画超过 255 帧");
            let ms = interval.map(u32::from).unwrap_or(ms);
            ensure!(
                ms > 0,
                "第 {} 帧时长不足 1 毫秒，请指定帧间隔",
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

        self.timeline(frames, plays)
    }

    pub fn sequence(&self, files: Vec<ImageRef>, interval: u16) -> Result<Timeline> {
        self.timeline(
            files
                .into_iter()
                .map(|file| (file, u32::from(interval)))
                .collect(),
            0,
        )
    }

    /// Preserve source-file repetition unless the author specified an override.
    pub fn timeline(&self, mut frames: Vec<(ImageRef, u32)>, plays: u32) -> Result<Timeline> {
        let repeat = u16::try_from(self.repeat.map(u32::from).unwrap_or(plays))
            .context("动画播放超过 65535 次，请指定 repeat")?;
        ensure!(
            (2..=255).contains(&frames.len()),
            "动画至少需要两帧，最多 255 帧"
        );
        ensure!(frames.iter().all(|(_, ms)| *ms > 0), "动画帧间隔必须大于 0");
        let pause = self
            .pause_frame
            .map(|n| {
                let index = usize::from(n);
                ensure!(
                    index < frames.len(),
                    "pause-frame 从 0 开始，不能超过末帧 {}",
                    frames.len() - 1
                );
                Ok(match self.order {
                    Order::Reverse => frames.len() - index - 1,
                    _ => index,
                })
            })
            .transpose()?;
        match self.order {
            Order::Forward => (),
            Order::Reverse => frames.reverse(),
            Order::PingPong => {
                for i in (1..frames.len() - 1).rev() {
                    frames.push(frames[i].clone());
                }
            }
        }
        let mut total = 0u64;
        let ends = frames
            .iter()
            .map(|(_, ms)| {
                total += u64::from(*ms);
                total
            })
            .collect::<Vec<_>>();
        Ok(Timeline {
            files: frames.into_iter().map(|(f, _)| f).collect(),
            ends,
            pause,
            repeat,
        })
    }
}

// Only test ticks that can represent the longest clip. For a fixed tick,
// choosing the earliest legal transition leaves maximal room for later
// frames. This gives both a feasibility test and the smallest atlas size.
fn frame_count(ends: &[u64], tick: u64, margin: u64) -> Option<u64> {
    let mut slots = 0;
    for &end in ends {
        slots = (slots + 1).max(end.saturating_sub(margin).div_ceil(tick));
        if slots > 255 || slots * tick > end + margin {
            return None;
        }
    }
    Some(slots)
}

fn common_tick(parts: &[Timeline], margin: u64) -> Result<u64> {
    let anchor = parts
        .iter()
        .max_by_key(|p| p.ends.last())
        .context("空动画")?;
    let total = *anchor.ends.last().context("空动画")?;
    for count in anchor.ends.len() as u64..=255 {
        let min = total.saturating_sub(margin).div_ceil(count).max(1);
        let max = ((total + margin) / count).min(u64::from(u16::MAX));
        // Smaller ticks never reduce any clip's minimum frame count.
        // Break ties by total drift at loop boundaries, then by interval.
        let best = (min..=max)
            .filter_map(|tick| {
                let mut size = 0;
                let mut drift = 0;
                for part in parts {
                    let n = frame_count(&part.ends, tick, margin)?;
                    size += n;
                    drift += part.ends.last()?.abs_diff(n * tick);
                }
                Some((size, drift, tick))
            })
            .min();
        if let Some((_, _, tick)) = best {
            return Ok(tick);
        }
    }
    bail!(
        "无法在每段 255 帧、共用间隔 1..65535 毫秒内保留所有画面（时间误差上限 {margin} 毫秒），请调整 tolerance-ms 或指定统一帧间隔"
    )
}

fn boundaries(ends: &[u64], tick: u64, count: u64, margin: u64) -> Option<Vec<usize>> {
    // Reserve one tick for each future frame, including very short
    // flashes. A greedy nearest rounding could otherwise drop them.
    let mut last = count + 1;
    let mut slots = vec![0; ends.len()];
    for (&end, slot) in ends.iter().zip(&mut slots).rev() {
        last = (last - 1).min((end + margin) / tick);
        if last == 0 {
            return None;
        }
        *slot = last as usize;
    }
    let mut prev = 0;
    for (&end, slot) in ends.iter().zip(&mut slots) {
        let nearest = (end + tick / 2) / tick;
        let at = nearest.clamp(prev + 1, *slot as u64);
        if (at * tick).abs_diff(end) > margin {
            return None;
        }
        prev = at;
        *slot = at as usize;
    }
    *slots.last_mut()? = count as usize;
    Some(slots)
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
    let anim = info.animation_control.context("动画需要动态 GIF 或 APNG")?;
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
                        let pixel = crate::engine::generated::composite(
                            s.try_into().unwrap(),
                            (&*d).try_into().unwrap(),
                            4,
                        );
                        d.copy_from_slice(&pixel);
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
