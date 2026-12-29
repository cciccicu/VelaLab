//! EasyFace playback directives. The shared timeline handles composition
//! and retiming after the input has supplied its paths and defaults.
use super::{ImageRef, Kind, Page, THEME_NAMESPACE, brackets, parse, resource, source};
use crate::engine::animation::{Animation, Order, Playback};
use anyhow::{Context, Result, ensure};
use roxmltree::Node;
pub(super) fn parse_widget(
    n: Node<'_, '_>,
    name: &str,
    page: &mut Page,
    files: Vec<ImageRef>,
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
    let playback = Playback {
        order: Order::parse(attr("play").unwrap_or("forward")).context("v:play")?,
        repeat,
        pause_frame: None,
        tolerance_ms: attr("tolerance-ms")
            .map(|s| parse(s, "v:tolerance-ms"))
            .transpose()?
            .unwrap_or_default(),
    };
    let timeline = if let Some(path) = attr("animation") {
        playback.container(page, &resource(path)?, interval)
    } else {
        playback.sequence(files, interval.context("图片序列动画需要 v:interval-ms")?)
    }?;
    Ok(Kind::Animation(Animation::schedule(
        vec![timeline],
        playback.tolerance_ms,
    )?))
}
