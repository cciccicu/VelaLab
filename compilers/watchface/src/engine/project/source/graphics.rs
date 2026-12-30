//! Sprite sheets, state selectors and timed animations. Named slots
//! are separate from the numeric sequence (not an out-of-range index).
use super::{
    Node, Scene, attributes, check_attributes,
    controls::{keys, push},
    fields::{binding, flag, optional},
    layout::Rect,
    location, num, parse, required,
    style::{Style, TextStyle},
};
use crate::engine::{
    animation::{Animation, Order, Playback, Timeline},
    model::{DigitRun, ImageRef, Kind, NumberOrigin, Page, Rotation},
};
use anyhow::{Context, Result, ensure};

const PICTURE: &[&str] = &["src", "class", "style"];

// Percentages use the enclosing layout. Atlas and animation have no
// intrinsic size until the first frame has been drawn.
#[derive(Clone, Copy)]
struct FrameCanvas<'a> {
    parent: Rect,
    text: &'a TextStyle,
    depth: u8,
}

impl<'a> FrameCanvas<'a> {
    fn new(parent: Rect, style: &'a Style, depth: u8) -> Self {
        Self {
            parent,
            text: &style.text,
            depth: depth + 1,
        }
    }
}

impl Scene<'_> {
    fn frame(&self, n: Node<'_>, canvas: FrameCanvas<'_>, page: &mut Page) -> Result<ImageRef> {
        if let Some(src) = n.attribute("src") {
            self.no_children(n)?;
            ensure!(
                !n.has_attribute("class") && !n.has_attribute("style"),
                "使用 src 的帧不接受 class 或 style，请在帧内用 image 绘制"
            );
            return self.image(src);
        }
        ensure!(
            self.children(n).next().is_some(),
            "需要 src 或至少一个静态图层"
        );
        self.compose_bitmap(n, canvas.parent, canvas.text, page, canvas.depth)
    }

    fn digit_files(
        &self,
        n: Node<'_>,
        canvas: FrameCanvas<'_>,
        page: &mut Page,
    ) -> Result<Vec<ImageRef>> {
        if let Some(pattern) = n.attribute("src") {
            self.no_children(n)?;
            ensure!(
                pattern.contains("{digit}"),
                "digits src 需要 {{digit}}，或逐个写入 frame"
            );
            let mut files = (0..10)
                .map(|i| self.image(&pattern.replace("{digit}", &i.to_string())))
                .collect::<Result<Vec<_>>>()?;
            if let Some(minus) = n.attribute("minus") {
                files.push(self.image(minus)?);
            }
            if let Some(point) = n.attribute("point") {
                ensure!(files.len() == 11, "point 需要同时指定 minus");
                files.push(self.image(point)?);
            }
            return Ok(files);
        }
        ensure!(
            !n.has_attribute("minus") && !n.has_attribute("point"),
            "minus 和 point 仅用于带 {{digit}} 的 src，逐帧写法请直接列出符号"
        );
        self.children(n)
            .enumerate()
            .map(|(i, c)| {
                ensure!(i < 12, "数字最多 12 帧");
                ensure!(
                    c.has_tag_name("frame"),
                    "{} 数字只能包含 frame",
                    location(c)
                );
                check_attributes(c, &["media"], PICTURE)
                    .and_then(|()| self.frame(c, canvas, page))
                    .with_context(|| location(c))
            })
            .collect()
    }

    pub(super) fn digits(
        &self,
        n: Node<'_>,
        parent: Rect,
        style: Style,
        page: &mut Page,
        depth: u8,
    ) -> Result<Rect> {
        keys(
            n,
            &[
                "value",
                "src",
                "cells",
                "decimals",
                "leading-zero",
                "trailing-zero",
                "point-spacing",
                "unit",
                "hide-missing",
                "minus",
                "point",
                "refresh-ms",
                "match-unit",
            ],
        )?;
        let source = binding(n)?;
        let digits = parse(required(n, "cells")?, "cells")?;
        let decimals = num(n, "decimals", 0u8)?;
        ensure!(
            decimals == 0
                || crate::sources::value_type(source.code) == Some(crate::ValueType::Decimal),
            "整数数据源不支持 decimals"
        );
        let files = self.digit_files(n, FrameCanvas::new(parent, &style, depth), page)?;
        DigitRun::check_sheet(source.code, digits, decimals, files.len())?;
        let trailing_zero = flag(n, "trailing-zero", decimals != 0)?;
        ensure!(
            decimals != 0 || !trailing_zero,
            "trailing-zero 需要 decimals"
        );
        let point_spacing = num(n, "point-spacing", 0i8)?;
        ensure!(
            decimals != 0 || point_spacing == 0,
            "point-spacing 需要 decimals"
        );
        let run = DigitRun {
            hide_missing: false,
            files,
            source,
            digits,
            decimals,
            blanking: !flag(n, "leading-zero", false)?,
            trailing_zero,
            suffix: n.attribute("unit").map(|v| self.image(v)).transpose()?,
            align: style.text.align,
            spacing: style.text.spacing,
            origin: NumberOrigin::Anchor,
            point_spacing,
            angle: style.angle,
        };
        let (w, h) = run.measure(|f| page.dimensions(f, None))?;
        let rect = style.layout.place(parent, (w.into(), h.into()))?;
        let (width, height) = rect.size()?;
        ensure!(
            width >= w && height >= h,
            "数字需要 {w}×{h} 像素，当前只有 {width}×{height}"
        );
        let placed = Rect {
            x: rect.x + f64::from(run.align.offset(i32::from(width))),
            ..rect
        };
        let mut kind = Kind::Digits(run);
        if flag(n, "hide-missing", false)? {
            page.hide_missing(&mut kind)?;
        }
        push(n, page, placed, kind)?;
        Ok(rect)
    }

    pub(super) fn atlas(
        &self,
        n: Node<'_>,
        parent: Rect,
        style: Style,
        page: &mut Page,
        depth: u8,
    ) -> Result<Rect> {
        keys(n, &["value", "refresh-ms", "hide-missing", "period"])?;
        let source = binding(n)?;
        let canvas = FrameCanvas::new(parent, &style, depth);
        let (files, mapping) =
            self.states(n, source.code, PICTURE, |c| self.frame(c, canvas, page))?;
        let size = page.dimensions(&files[0], None)?;
        let rect = style.layout.original(parent, size)?;
        let rotation = if style.angle == 0 {
            ensure!(style.pivot.is_none(), "transform-origin 需要非零 rotate");
            None
        } else {
            ensure!(style.angle % 10 == 0, "图集旋转只支持整数度");
            Some(Rotation {
                degrees: style.angle / 10,
                pivot: style
                    .pivot
                    .map(|v| Rect::canvas(size).point(&v))
                    .transpose()?,
            })
        };
        let mut kind = Kind::Atlas {
            files,
            source,
            mapping,
            rotation,
        };
        if flag(n, "hide-missing", false)? {
            page.hide_missing(&mut kind)?;
        }
        push(n, page, rect, kind)
    }

    pub(super) fn animation(
        &self,
        n: Node<'_>,
        parent: Rect,
        style: Style,
        page: &mut Page,
        depth: u8,
    ) -> Result<Rect> {
        keys(
            n,
            &[
                "src",
                "interval-ms",
                "play",
                "repeat",
                "tolerance-ms",
                "pause-frame",
            ],
        )?;
        let canvas = FrameCanvas::new(parent, &style, depth);
        let mut playback = Playback {
            repeat: optional(n, "repeat")?,
            pause_frame: optional(n, "pause-frame")?,
            tolerance_ms: optional(n, "tolerance-ms")?.unwrap_or_default(),
            order: Order::parse(n.attribute("play").unwrap_or("forward"))?,
        };
        let interval = optional::<u16>(n, "interval-ms")?;
        ensure!(interval != Some(0), "interval-ms 不能为 0");
        let parts = if self.children(n).any(|c| c.has_tag_name("clip")) {
            ensure!(n.attribute("src").is_none(), "src 不能与 clip 同时使用");
            ensure!(
                playback.pause_frame.is_none(),
                "分段动画请把 pause-frame 写在各个 clip 上"
            );
            // A tap starts the next clip. Play once per tap by default.
            playback.repeat.get_or_insert(1);
            let mut parts = Vec::new();
            for c in self.children(n) {
                ensure!(
                    c.has_tag_name("clip"),
                    "{} clip 与 frame 不能并列",
                    location(c)
                );
                ensure!(parts.len() < 255, "动画最多 255 段");
                let part = (|| {
                    attributes(c, &["src", "media", "pause-frame", "play"])?;
                    let plan = Playback {
                        pause_frame: optional(c, "pause-frame")?,
                        order: c
                            .attribute("play")
                            .map(Order::parse)
                            .transpose()?
                            .unwrap_or(playback.order),
                        ..playback
                    };
                    self.animation_clip(c, page, &plan, interval, canvas)
                })()
                .with_context(|| location(c))?;
                parts.push(part);
            }
            parts
        } else {
            vec![self.animation_clip(n, page, &playback, interval, canvas)?]
        };
        let animation = Animation::schedule(parts, playback.tolerance_ms)?;
        let rect = style
            .layout
            .original(parent, page.dimensions(animation.first()?, None)?)?;
        push(n, page, rect, Kind::Animation(animation))
    }

    fn animation_clip(
        &self,
        n: Node<'_>,
        page: &mut Page,
        playback: &Playback,
        interval: Option<u16>,
        canvas: FrameCanvas<'_>,
    ) -> Result<Timeline> {
        if let Some(src) = n.attribute("src") {
            self.no_children(n)?;
            playback.container(page, &self.asset(src)?, interval)
        } else {
            let mut frames = Vec::new();
            for c in self.children(n) {
                ensure!(
                    c.has_tag_name("frame"),
                    "{} 动画只能包含 frame",
                    location(c)
                );
                ensure!(frames.len() < 255, "动画最多 255 帧");
                let file = check_attributes(c, &["media", "duration-ms"], PICTURE)
                    .and_then(|()| self.frame(c, canvas, page))
                    .with_context(|| location(c))?;
                let ms = optional(c, "duration-ms")
                    .with_context(|| location(c))?
                    .or(interval)
                    .with_context(|| {
                        format!("{} 需要 duration-ms 或父级 interval-ms", location(c))
                    })?;
                frames.push((file, u32::from(ms)));
            }
            playback.timeline(frames, 0)
        }
    }
}
