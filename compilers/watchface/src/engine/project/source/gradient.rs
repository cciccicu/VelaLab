//! The same CSS gradient can be a rect fill or a native progress brush.
//! Its axis belongs to the full authored box, not the moving endpoint.
use super::style::{Paint, angle, rgb};
use crate::{files, picture::Picture};
use anyhow::{Context, Result, ensure};
use std::rc::Rc;

#[derive(Clone)]
pub(super) struct Gradient {
    degrees: i16,
    stops: Rc<[Stop]>,
}

struct Stop {
    position: f64,
    rgba: [u8; 4],
}

impl Gradient {
    pub fn parse(s: &str) -> Result<Option<Self>> {
        if s == "none" {
            return Ok(None);
        }
        let mut args = s
            .strip_prefix("linear-gradient(")
            .and_then(|v| v.strip_suffix(')'))
            .context("请用 linear-gradient(角度, 颜色, 颜色) 或 none")?
            .split(',')
            .map(str::trim)
            .peekable();
        let degrees = match args.next_if(|v| !v.starts_with('#')) {
            Some(value) => angle(value).context("渐变首项应为角度、#RGB 或 #RRGGBB")?,
            None => 1800,
        };
        let mut stops: Vec<Stop> = Vec::new();
        let mut first = 0;
        while let Some(item) = args.next() {
            let mut parts = item.split_whitespace();
            let rgba = Paint::Solid(rgb(parts.next().context("渐变缺少颜色")?)?).rgba(255);
            let position = if let Some(pos) = parts.next() {
                let pct = pos
                    .strip_suffix('%')
                    .context("渐变色标位置需要百分比")?
                    .parse::<f64>()
                    .context("渐变色标位置无效")?;
                ensure!(
                    (0.0..=100.).contains(&pct) && parts.next().is_none(),
                    "每个颜色最多指定一个 0% 到 100% 的位置"
                );
                Some(pct / 100.)
            } else {
                None
            };
            let end = stops.len();
            stops.push(Stop {
                position: position.unwrap_or_default(),
                rgba,
            });
            // Distribute omitted positions between the closest anchors.
            if end > 0 && (position.is_some() || args.peek().is_none()) {
                let left = stops[first].position;
                let right = position.unwrap_or(1.);
                ensure!(left <= right, "渐变色标的位置必须按顺序排列");
                for (i, stop) in stops[first + 1..end].iter_mut().enumerate() {
                    stop.position = left + (right - left) * (i + 1) as f64 / (end - first) as f64;
                }
                stops[end].position = right;
                first = end;
            }
        }
        ensure!(stops.len() >= 2, "渐变至少需要两种颜色");
        Ok(Some(Self {
            degrees,
            stops: stops.into(),
        }))
    }

    fn sample(&self, t: f64) -> [u8; 4] {
        let end = self.stops.partition_point(|s| s.position <= t);
        if end == 0 {
            return self.stops[0].rgba;
        }
        let a = &self.stops[end - 1];
        let Some(b) = self.stops.get(end) else {
            return a.rgba;
        };
        let f = (t - a.position) / (b.position - a.position);
        std::array::from_fn(|i| {
            (f64::from(a.rgba[i]) * (1. - f) + f64::from(b.rgba[i]) * f).round() as u8
        })
    }

    pub fn sampler(&self, (w, h): (u16, u16)) -> impl Fn(u16, u16) -> [u8; 4] + '_ {
        // CSS 0deg points up. Project the box onto the specified direction
        // and sample at pixel centers. Avoid a spurious tilt on cardinal axes.
        let (dx, dy) = match self.degrees.rem_euclid(3600) {
            0 => (0., -1.),
            900 => (1., 0.),
            1800 => (0., 1.),
            2700 => (-1., 0.),
            _ => {
                let (sin, cos) = (f64::from(self.degrees) / 10.).to_radians().sin_cos();
                (sin, -cos)
            }
        };
        let (w, h) = (f64::from(w), f64::from(h));
        let extent = w * dx.abs() + h * dy.abs();
        let x0 = if dx < 0. { w } else { 0. };
        let y0 = if dy < 0. { h } else { 0. };
        move |x, y| {
            let u = f64::from(x) + 0.5 - x0;
            let v = f64::from(y) + 0.5 - y0;
            self.sample((u * dx + v * dy) / extent)
        }
    }

    pub fn picture(&self, (width, height): (u16, u16)) -> Result<Picture> {
        let at = self.sampler((width, height));
        let mut rgba = Vec::with_capacity(files::pixels(width.into(), height.into())? * 4);
        for y in 0..height {
            for x in 0..width {
                rgba.extend_from_slice(&at(x, y));
            }
        }
        Ok(Picture {
            width,
            height,
            rgba,
        })
    }
}
