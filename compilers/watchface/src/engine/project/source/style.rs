//! Small, typed authoring vocabulary. Geometry is local to each box.
//! Text attributes are the only inherited properties.
use super::dial::{Dial, DialProperty};
use super::gradient::Gradient;
use super::rect::Border;
use super::vector::{Brush, PathStyle};
use super::{
    layout::Layout,
    length::{Length, Viewport},
};
use crate::{
    engine::model::{Align as Alignment, Direction, Shade, Weight},
    typography::Overflow,
};
use anyhow::{Context, Result, bail, ensure};

#[derive(Clone, Copy)]
pub(super) enum Paint {
    Solid(u32),
    Palette,
}

impl Paint {
    pub fn parse(s: &str) -> Result<Self> {
        if s == "palette" {
            return Ok(Self::Palette);
        }
        Ok(Self::Solid(rgb(s)?))
    }
    pub fn ink(self) -> String {
        match self {
            Self::Solid(rgb) => format!("{rgb:06x}"),
            Self::Palette => "{color}".into(),
        }
    }
    pub fn rgba(self, alpha: u8) -> [u8; 4] {
        let color = match self {
            Self::Solid(c) => c,
            Self::Palette => 0xffffff,
        };
        let [_, r, g, b] = color.to_be_bytes();
        [r, g, b, alpha]
    }
    pub fn shade(self) -> Shade {
        match self {
            Self::Solid(_) => Shade::Original,
            Self::Palette => Shade::Palette,
        }
    }
}

pub(super) fn rgb(s: &str) -> Result<u32> {
    let raw = s
        .strip_prefix('#')
        .filter(|r| matches!(r.len(), 3 | 6) && r.bytes().all(|c| c.is_ascii_hexdigit()))
        .with_context(|| format!("颜色 {s:?} 应为 #RRGGBB 或 #RGB，透明度请单独设置 opacity"))?;
    if raw.len() == 3 {
        let expanded: String = raw.chars().flat_map(|c| [c, c]).collect();
        Ok(u32::from_str_radix(&expanded, 16)?)
    } else {
        Ok(u32::from_str_radix(raw, 16)?)
    }
}

#[derive(Clone)]
pub(super) struct TextStyle {
    pub family: String,
    pub size: u16,
    pub spacing: i8,
    pub align: Alignment,
    pub color: Paint,
    pub weight: Weight,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            family: "system".into(),
            size: 24,
            spacing: 0,
            align: Alignment::Start,
            color: Paint::Solid(0xffffff),
            weight: Weight::Default,
        }
    }
}

pub(super) struct Style {
    pub dial: Dial,
    pub path: PathStyle,
    pub layout: Layout,
    pub packing: super::groups::Packing,
    pub text: TextStyle,
    // SVG currentColor is opt-in on the wrapper. An enclosing VWF text
    // color, including the default white, never leaks into a document.
    pub svg_color: Option<Paint>,
    pub gradient: Option<Gradient>,
    pub background: Option<Paint>,
    pub border: Option<Border>,
    pub radius: Length,
    pub alpha: u8,
    pub angle: i16,
    pub pivot: Option<[Length; 2]>,
    pub overflow: Option<Overflow>,
    pub line_gap: u8,
}

impl Style {
    pub fn inherit(text: &TextStyle) -> Self {
        Self {
            layout: Layout::default(),
            packing: Default::default(),
            dial: Dial::default(),
            path: PathStyle::default(),
            text: text.clone(),
            svg_color: None,
            gradient: None,
            background: None,
            border: None,
            radius: Length::default(),
            alpha: 255,
            angle: 0,
            pivot: None,
            overflow: None,
            line_gap: 0,
        }
    }
}

pub(super) enum Property {
    Dial(DialProperty),
    Direction(Direction),
    Main(Alignment),
    Cross(Alignment),
    Items(Alignment),
    Gap(i16),
    Left(Length),
    Top(Length),
    Width(Length),
    Height(Length),
    Translate([Length; 2]),
    Pivot([Length; 2]),
    Family(String),
    Size(u16),
    Spacing(i8),
    Align(Alignment),
    Color(Paint),
    Weight(Weight),
    Background(Paint),
    BackgroundImage(Option<Gradient>),
    Fill(Option<Brush>),
    Stroke(Option<Brush>),
    FillRule(zeno::Fill),
    Join(zeno::Join),
    Dashes(Vec<Length>),
    DashOffset(Length),
    Border(Option<Border>),
    Radius(Length),
    Opacity(u8),
    Rotate(i16),
    Overflow(Overflow),
    LineGap(u8),
}

pub(super) fn name(text: &str) -> Result<&str> {
    let value = if let Some(quote) = text.chars().next().filter(|&c| matches!(c, '\'' | '"')) {
        text[1..]
            .strip_suffix(quote)
            .filter(|s| !s.contains(quote))
            .context("名称的引号不匹配")?
    } else {
        text
    };
    ensure!(
        !value.trim().is_empty() && !value.chars().any(char::is_control),
        "名称无效"
    );
    Ok(value)
}

pub(super) fn angle(s: &str) -> Result<i16> {
    let n = s
        .strip_suffix("deg")
        .or_else(|| (s == "0").then_some(s))
        .context("角度需要 deg 单位")?;
    let tenths = n.parse::<f64>()? * 10.;
    ensure!(
        tenths.fract() == 0. && tenths.abs() <= 3600.,
        "角度 {s:?} 应在 -360..360 度，最多一位小数"
    );
    Ok(tenths as i16)
}

fn alignment(s: &str) -> Result<Alignment> {
    Ok(match s {
        "start" => Alignment::Start,
        "center" => Alignment::Center,
        "end" => Alignment::End,
        _ => bail!("{s:?} 应为 start、center 或 end"),
    })
}

impl Property {
    pub fn parse(key: &str, s: &str, viewport: Viewport) -> Result<Self> {
        Ok(match key {
            "flex-direction" => Self::Direction(match s {
                "row" => Direction::Row,
                "column" => Direction::Column,
                _ => bail!("flex-direction 应为 row 或 column"),
            }),
            "justify-content" => Self::Main(alignment(s)?),
            "align-content" => Self::Cross(alignment(s)?),
            "align-items" => Self::Items(alignment(s)?),
            "gap" => Self::Gap(viewport.pixels(s)?),
            "left" => Self::Left(viewport.length(s)?),
            "top" => Self::Top(viewport.length(s)?),
            "width" => Self::Width(viewport.length(s)?),
            "height" => Self::Height(viewport.length(s)?),
            "translate" => Self::Translate(viewport.pair(s)?),
            "transform-origin" => Self::Pivot(viewport.pair(s)?),
            "font-family" => Self::Family(name(s)?.to_owned()),
            "font-size" => {
                let n = viewport.pixels(s)?;
                ensure!((1..=1024).contains(&n), "字号应为 1..1024 像素");
                Self::Size(n)
            }
            "letter-spacing" => Self::Spacing(viewport.pixels(s)?),
            "text-align" => Self::Align(match s {
                "left" => Alignment::Start,
                "center" => Alignment::Center,
                "right" => Alignment::End,
                _ => bail!("text-align 应为 left、center 或 right"),
            }),
            "color" => Self::Color(Paint::parse(s)?),
            "font-weight" => Self::Weight(Weight::parse(Some(s))?),
            "background-color" => Self::Background(Paint::parse(s)?),
            "background-image" => Self::BackgroundImage(Gradient::parse(s)?),
            "fill" => Self::Fill(Brush::parse(s)?),
            "stroke" => Self::Stroke(Brush::parse(s)?),
            "fill-rule" => Self::FillRule(match s {
                "nonzero" => zeno::Fill::NonZero,
                "evenodd" => zeno::Fill::EvenOdd,
                _ => bail!("fill-rule 应为 nonzero 或 evenodd"),
            }),
            "stroke-linejoin" => Self::Join(match s {
                "miter" => zeno::Join::Miter,
                "round" => zeno::Join::Round,
                "bevel" => zeno::Join::Bevel,
                _ => bail!("stroke-linejoin 应为 miter、round 或 bevel"),
            }),
            "stroke-dasharray" => Self::Dashes(if s == "none" {
                Vec::new()
            } else {
                viewport.dash_list(s)?
            }),
            "stroke-dashoffset" => {
                let [offset]: [Length; 1] = viewport
                    .dash_list(s)?
                    .try_into()
                    .map_err(|_| anyhow::anyhow!("stroke-dashoffset 需要一个长度"))?;
                Self::DashOffset(offset)
            }
            "border" => Self::Border(if s == "none" {
                None
            } else {
                Some(Border::parse(s, viewport)?)
            }),
            "border-radius" => Self::Radius(viewport.length(s)?),
            "opacity" => {
                let value = s.parse::<f64>()?;
                ensure!((0.0..=1.).contains(&value), "opacity 应为 0..1");
                Self::Opacity((value * 255.).round() as u8)
            }
            "rotate" => Self::Rotate(angle(s)?),
            "text-overflow" => Self::Overflow(Overflow::parse(s)?),
            "line-gap" => Self::LineGap(viewport.pixels(s)?),
            _ => Self::Dial(DialProperty::parse(key, s, viewport)?),
        })
    }

    pub fn apply(&self, style: &mut Style, tag: &str) -> Result<()> {
        use Property::*;
        ensure!(
            tag != "span" || matches!(self, Color(_)),
            "span 只支持 color"
        );
        ensure!(
            !matches!(tag, "bitmap" | "frame" | "default" | "missing")
                || !matches!(self, Left(_) | Top(_) | Translate(_)),
            "{tag} 声明不能设置 left、top 或 translate，请在引用处定位"
        );
        let panel = matches!(tag, "panel" | "choice" | "when" | "otherwise");
        let packed = panel || matches!(tag, "row" | "column");
        match self {
            Direction(v) if panel => style.packing.direction = Some(*v),
            Main(v) if packed => style.packing.main = Some(*v),
            Cross(v) if panel => style.packing.cross = Some(*v),
            Items(v) if packed => style.packing.items = Some(*v),
            Gap(v) if packed => style.packing.gap = Some(*v),
            Direction(_) | Main(_) | Cross(_) | Items(_) | Gap(_) => {
                bail!("<{tag}> 不支持该排列属性")
            }
            Dial(prop) => prop.apply(&mut style.dial, tag)?,
            Left(v) => style.layout.left.clone_from(v),
            Top(v) => style.layout.top.clone_from(v),
            Width(v) => style.layout.width = Some(v.clone()),
            Height(v) => style.layout.height = Some(v.clone()),
            Translate(v) => style.layout.translate.clone_from(v),
            Pivot(v) if matches!(tag, "atlas" | "hand" | "gauge" | "path") => {
                style.pivot = Some(v.clone())
            }
            Pivot(_) => bail!("<{tag}> 不支持 transform-origin"),
            Family(v) => style.text.family.clone_from(v),
            Size(v) => style.text.size = *v,
            Align(v) => style.text.align = *v,
            Color(v) if tag == "vector" => style.svg_color = Some(*v),
            Color(v) => style.text.color = *v,
            Spacing(v) => style.text.spacing = *v,
            Weight(v) => style.text.weight = *v,
            Background(v) if matches!(tag, "rect" | "line" | "arc" | "path" | "ticks") => {
                style.background = Some(*v)
            }
            Opacity(v)
                if matches!(
                    tag,
                    "rect" | "path" | "vector" | "text" | "arc-text" | "ticks"
                ) =>
            {
                style.alpha = *v
            }
            Rotate(v) if matches!(tag, "text" | "digits" | "atlas" | "panel" | "group") => {
                style.angle = *v
            }
            Overflow(v) if matches!(tag, "text" | "arc-text") => style.overflow = Some(*v),
            LineGap(v) if tag == "text" => style.line_gap = *v,
            BackgroundImage(v) if tag == "rect" => style.gradient.clone_from(v),
            Fill(v) if tag == "path" => style.path.fill.clone_from(v),
            Stroke(v) if matches!(tag, "path" | "ticks") => style.path.stroke.clone_from(v),
            FillRule(v) if tag == "path" => style.path.rule = *v,
            Join(v) if tag == "path" => style.path.join = *v,
            Dashes(v) if tag == "path" => style.path.dashes.clone_from(v),
            DashOffset(v) if tag == "path" => style.path.dash_offset.clone_from(v),
            Dashes(_) | DashOffset(_) => {
                bail!("stroke-dasharray 和 stroke-dashoffset 只适用于 path")
            }
            Fill(_) | FillRule(_) | Join(_) => {
                bail!("fill、fill-rule 和 stroke-linejoin 只适用于 path")
            }
            Stroke(v) if matches!(tag, "arc" | "line") => {
                style.gradient = match v {
                    Some(Brush::Gradient(g)) => Some(g.clone()),
                    Some(Brush::Flat(_)) => bail!(
                        "line 和 arc 的 stroke 只接受 linear-gradient 或 none，单色请用 color"
                    ),
                    None => None,
                };
            }
            BackgroundImage(_) => bail!("background-image 只适用于 rect"),
            Stroke(_) => bail!("stroke 只适用于 line、arc、path 和 ticks"),
            Border(v) if tag == "rect" => style.border.clone_from(v),
            Radius(v) if tag == "rect" => style.radius.clone_from(v),
            Border(_) | Radius(_) => bail!("<{tag}> 不支持 border 或 border-radius"),
            Background(_) => bail!("<{tag}> 不支持 background-color"),
            Opacity(_) => bail!("<{tag}> 不支持 opacity"),
            Rotate(_) => bail!("<{tag}> 不支持 rotate"),
            Overflow(_) | LineGap(_) => bail!("<{tag}> 不支持 text-overflow、line-gap"),
        }
        Ok(())
    }
}
