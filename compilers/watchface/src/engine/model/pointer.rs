use super::{Binding, ImageRef, Rule};
use crate::scale::{Limit, Scale};
use anyhow::{Context, Result, bail, ensure};

/// The origin in the dial and the local pivot in the bitmap are
/// independent. After placement a native pointer only needs the pivot.
#[derive(Clone, PartialEq)]
pub(in crate::engine) struct Pointer {
    pub file: ImageRef,
    pub source: Binding,
    pub scale: Scale,
    pub pivot: (i16, i16),
    pub start_tenths: i16,
    pub sweep_tenths: i16,
}

impl Pointer {
    pub fn clock(file: ImageRef, source: Binding, pivot: (i16, i16)) -> Result<Self> {
        let (limit, sweep_tenths) = match source.code {
            [0x08 | 0x30, 0x11 | 0x14] => (24, 7200),
            [0x28, 0x11 | 0x14] => (12, 3600),
            [0x10 | 0x18, 0x11 | 0x14] => (60, 3600),
            _ => bail!(
                "表针需要 hour、hour12、hour24、minute、second 或对应的 world_ 字段，其他数据请用 gauge"
            ),
        };
        Ok(Self {
            file,
            source,
            pivot,
            scale: Scale(Limit::integer(0), Limit::integer(limit)),
            start_tenths: 0,
            sweep_tenths,
        })
    }

    pub fn placed(top: (i16, i16), origin: (i16, i16), pivot: (i16, i16)) -> Result<(i16, i16)> {
        let pos = |a, b, c| {
            i16::try_from(i32::from(a) + i32::from(b) - i32::from(c))
                .context("表针中心和锚点叠加后坐标溢出")
        };
        Ok((
            pos(top.0, origin.0, pivot.0)?,
            pos(top.1, origin.1, pivot.1)?,
        ))
    }

    pub fn checked(mut self) -> Result<Self> {
        // On p67/q63 the in-range test truncates fractional endpoints
        // even when the pointer itself rotates at the correct scale.
        ensure!(
            !matches!(self.source.rule, Rule::InRange)
                || ![self.scale.0, self.scale.1].iter().any(|v| v.fractional()),
            "超出范围隐藏指针需要整数端点"
        );
        ensure!(self.sweep_tenths != 0, "指针扫角不能为零");
        if self.source.interval == 0 {
            self.source.interval = 1000;
        }
        Ok(self)
    }
}
