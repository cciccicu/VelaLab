//! A firmware label has no atlas reference. Its source order follows the
//! placeholders after expansion, including repeated or reordered values.
use super::{Area, Segment, THEME_NAMESPACE, Typesetting};
use crate::{
    engine::model::{SystemFont, SystemText, TextRun, Weight},
    profiles::Profile,
    typography::{Overflow, Radial},
};
use anyhow::{Context, Result, ensure};
use roxmltree::Node;

pub(super) fn parse(
    n: Node<'_, '_>,
    style: Typesetting,
    profile: &Profile,
    font: SystemFont,
    px: u16,
    rgba: [u8; 4],
    parts: Vec<Segment>,
) -> Result<SystemText> {
    let ext = |k| n.attribute((THEME_NAMESPACE, k));
    let weight = Weight::parse(ext("weight"))?;
    let overflow = ext("overflow").map(Overflow::parse).transpose()?;
    match style.area {
        Area::Box(..) => ensure!(ext("radial").is_none(), "v:radial 只用于弧形文字"),
        Area::Arc { .. } => ensure!(ext("line-gap").is_none(), "弧形文字不能指定行距"),
    }
    let area = style.system_area(
        super::parse(ext("line-gap").unwrap_or("0"), "v:line-gap")?,
        Radial::parse(ext("radial"))?,
    )?;
    SystemText {
        font,
        interval_ms: 0,
        rgba,
        size: u8::try_from(px).context("系统文字字号 v:size 应为 1..255")?,
        align: style.align,
        area,
        weight,
        spacing: style.spacing,
        overflow: overflow.unwrap_or_default(),
        runs: vec![TextRun::plain(parts)],
    }
    .checked(profile)
}
