//! Only the firmware record reuses its coordinate slots for angles.
use super::{Builder, WIDGET, property, put16, put32};
use crate::engine::model::{Geometry, Progress};
use anyhow::{Context, Result};

impl Builder<'_> {
    pub(super) fn progress(&mut self, bar: &Progress, size: (u16, u16)) -> Result<u32> {
        let mut brush = |image: &_| {
            self.texture(std::slice::from_ref(image), super::TextureRole::Brush(size))
                .map(|t| t.id)
        };
        let foreground = brush(&bar.foreground).context("进度前景")?;
        let mut data = property(40, &bar.source, 0, foreground);
        if let Some(name) = &bar.background {
            put32(&mut data, 12, brush(name).context("进度背景")?);
        }
        data[16] = u8::from(bar.round) | bar.scale.write(&mut data[20..28])?;
        put16(&mut data, 38, bar.thickness);

        match &bar.geometry {
            Geometry::Line { start, end, marker } => {
                data[3] = 0x50;
                point(&mut data, 28, *start);
                point(&mut data, 32, *end);
                if let Some(m) = marker {
                    marker_image(&mut data, self.image(&m.image).context("直线端点图")?);
                    point(&mut data, 44, m.offset);
                }
            }
            Geometry::Arc {
                center,
                radius,
                start_tenths,
                sweep_tenths,
                marker,
            } => {
                data[3] = 0x40;
                point(&mut data, 28, *center);
                put16(&mut data, 32, *start_tenths as u16);
                put16(&mut data, 34, *sweep_tenths as u16);
                put16(&mut data, 36, *radius);
                if let Some(m) = marker {
                    marker_image(&mut data, self.image(&m.image).context("圆弧端点图")?);
                    put16(&mut data, 44, m.radius);
                }
            }
        }
        self.layout.push(WIDGET, data)
    }
}

fn marker_image(out: &mut Vec<u8>, id: u32) {
    out[16] |= 2;
    out.resize(52, 0);
    put32(out, 40, id);
}

fn point(out: &mut [u8], at: usize, (x, y): (i16, i16)) {
    put16(out, at, x as u16);
    put16(out, at + 2, y as u16);
}
