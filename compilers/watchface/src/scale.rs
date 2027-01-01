//! Native pointers and progress tracks share a signed 24.8 scale. The
//! second word is a span for constants or an absolute maximum for sources.
use anyhow::{Context, Result, bail, ensure};
use serde::{Serialize, Serializer};

const UNIT: i64 = 256;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(crate) enum Limit {
    // Keep extra precision for subtracting endpoints and prepainted
    // integer atlases. Only the native encoding has a 24-bit integer part.
    Value(i64),
    Source([u8; 2]),
    Span(i64),
}

impl Limit {
    pub fn integer(value: i32) -> Self {
        Self::Value(i64::from(value) * UNIT)
    }

    pub fn parse(text: &str, key: &str) -> Result<Self> {
        let value = text
            .trim()
            .parse::<f64>()
            .with_context(|| format!("{key}={text:?} 不是有效数值"))?;
        ensure!(
            (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&value),
            "{key} 必须是 32 位范围内的有限数值"
        );
        // Quantize endpoints before subtraction so adjacent intervals meet.
        Ok(Self::Value((value * UNIT as f64).round() as i64))
    }

    pub fn fractional(self) -> bool {
        matches!(self, Self::Value(v) if v % UNIT != 0)
    }
}

impl Serialize for Limit {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Value(v) if v % UNIT == 0 => s.serialize_i64(v / UNIT),
            Self::Value(v) => s.serialize_f64(*v as f64 / UNIT as f64),
            Self::Source([hi, lo]) => s.serialize_str(&format!("{hi:02X}{lo:02X}")),
            Self::Span(n) => s.serialize_str(&format!("+{}", *n as f64 / UNIT as f64)),
        }
    }
}

#[derive(Debug, Copy, Clone, Serialize, PartialEq)]
pub(crate) struct Scale(pub Limit, pub Limit);

impl Scale {
    pub fn fixed(self) -> Result<(i32, i32)> {
        let Self(Limit::Value(min), Limit::Value(max)) = self else {
            bail!("预绘图集需要固定下限和固定上限，动态范围请用原生控件");
        };
        ensure!(
            min % UNIT == 0 && max % UNIT == 0,
            "预绘图集需要整数端点，小数范围请用原生控件"
        );
        ensure!(max > min, "Range_Max 必须大于 Range_Min");
        Ok((i32::try_from(min / UNIT)?, i32::try_from(max / UNIT)?))
    }

    /// Defer sampling until the renderer has checked the total pixel count.
    /// A sample is not necessarily a frame: a tile can stay unchanged.
    pub fn samples(self, step: u32) -> Result<impl ExactSizeIterator<Item = (i32, f64)> + Clone> {
        let (min, max) = self.fixed()?;
        ensure!(step != 0, "采样步长不能为 0");
        let span = u64::from(max.abs_diff(min));
        let step = u64::from(step);
        let count = usize::try_from(span.div_ceil(step) + 1).context("预绘采样值过多")?;
        Ok((0..count).map(move |i| {
            let delta = (i as u64 * step).min(span);
            let value = (i64::from(min) + delta as i64) as i32;
            (value, delta as f64 / span as f64)
        }))
    }

    /// Write the two words and return the source flags. Their position
    /// differs for pointers and tracks.
    pub fn write(self, words: &mut [u8]) -> Result<u8> {
        let second = match (self.0, self.1) {
            (Limit::Value(low), Limit::Value(high)) => {
                ensure!(high > low, "Range_Max 必须大于 Range_Min");
                Limit::Span(high - low)
            }
            (Limit::Source(_), Limit::Value(_)) => {
                bail!("动态 Range_Min_Src 需要配合 Range_Max_Src")
            }
            (_, end) => end,
        };
        let mut flags = 0;
        for (limit, at, bit) in [(self.0, 0, 4), (second, 4, 8)] {
            let word = match limit {
                Limit::Source([a, b]) => {
                    flags |= bit;
                    [a, b, 0, 0]
                }
                Limit::Value(v) | Limit::Span(v) => i32::try_from(v)
                    .context("原生控件起点与跨度超出 24 位有符号整数范围")?
                    .to_le_bytes(),
            };
            words[at..at + 4].copy_from_slice(&word);
        }
        Ok(flags)
    }

    pub fn read(words: &[u8], flags: u8) -> Result<Self> {
        let word = |at: usize, bit| -> Result<Limit> {
            let [a, b, c, d] = words[at..at + 4] else {
                unreachable!()
            };
            if flags & bit != 0 {
                ensure!([a, b] != [0, 0] && [c, d] == [0, 0], "量程端点数据源无效");
                Ok(Limit::Source([a, b]))
            } else {
                Ok(Limit::Value(i64::from(i32::from_le_bytes([a, b, c, d]))))
            }
        };
        let min = word(0, 4)?;
        let end = match word(4, 8)? {
            Limit::Value(span) => {
                ensure!(span > 0, "量程跨度必须大于零");
                if let Limit::Value(value) = min {
                    Limit::Value(value + span)
                } else {
                    Limit::Span(span)
                }
            }
            bound => bound,
        };
        Ok(Self(min, end))
    }
}
