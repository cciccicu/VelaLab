//! QEMU ui/vnc-enc-hextile-template.h, in the negotiated RGBX format.
use anyhow::{Context, Result, ensure};
use std::ops::Range;
use tokio::io::{AsyncRead, AsyncReadExt};

const RAW: u8 = 1;
const BACKGROUND: u8 = 2;
const FOREGROUND: u8 = 4;
const SUBRECTS: u8 = 8;
const COLOURED: u8 = 16;
const EDGE: usize = 16;

type Rgb = [u8; 3];

// A tile carries either up to 16×16 RGBX pixels or a one-byte count of
// subrectangles with at most four colour and two coordinate bytes each.
struct Tile {
    background: Option<Rgb>,
    foreground: Option<Rgb>,
    payload: [u8; u8::MAX as usize * 6],
}

impl Tile {
    async fn decode(
        &mut self,
        io: &mut (impl AsyncRead + Unpin),
        pixels: &mut [Rgb],
        width: usize,
    ) -> Result<()> {
        let flags = io.read_u8().await?;
        if flags == RAW {
            self.background = None;
            self.foreground = None;
            let bytes = &mut self.payload[..pixels.len() * 4];
            io.read_exact(bytes).await?;
            for (dst, &[r, g, b, _]) in pixels.iter_mut().zip(bytes.as_chunks::<4>().0) {
                *dst = [r, g, b];
            }
            return Ok(());
        }
        let coloured = flags & COLOURED != 0;
        ensure!(
            flags & !(BACKGROUND | FOREGROUND | SUBRECTS | COLOURED) == 0
                && (!coloured || flags & (FOREGROUND | SUBRECTS) == SUBRECTS),
            "RFB Hextile 标记无效 {flags:#04x}"
        );
        for (bit, colour) in [
            (BACKGROUND, &mut self.background),
            (FOREGROUND, &mut self.foreground),
        ] {
            if flags & bit != 0 {
                let [r, g, b, _] = io.read_u32().await?.to_be_bytes();
                *colour = Some([r, g, b]);
            }
        }
        pixels.fill(self.background.context("RFB Hextile 缺少背景色")?);
        if flags & SUBRECTS == 0 {
            return Ok(());
        }
        if coloured {
            self.foreground = None;
        }
        let stride = if coloured { 6 } else { 2 };
        let count = io.read_u8().await? as usize;
        let bytes = &mut self.payload[..count * stride];
        io.read_exact(bytes).await?;
        for rect in bytes.chunks_exact(stride) {
            let colour = if coloured {
                [rect[0], rect[1], rect[2]]
            } else {
                self.foreground.context("RFB Hextile 缺少前景色")?
            };
            let xy = rect[stride - 2] as usize;
            let wh = rect[stride - 1] as usize;
            let (x, y) = (xy >> 4, xy & 15);
            let (w, h) = ((wh >> 4) + 1, (wh & 15) + 1);
            ensure!(
                x + w <= width && (y + h) * width <= pixels.len(),
                "RFB Hextile 子区域越界"
            );
            for row in y..y + h {
                let start = row * width + x;
                pixels[start..start + w].fill(colour);
            }
        }
        Ok(())
    }
}

/// Colours persist between tiles in one rectangle only. Decode padding too,
/// but never expose it in the tightly packed logical framebuffer.
pub(super) async fn read(
    io: &mut (impl AsyncRead + Unpin),
    rgb: &mut [u8],
    width: usize,
    x: Range<usize>,
    y: Range<usize>,
) -> Result<()> {
    let mut tile = Tile {
        background: None,
        foreground: None,
        payload: [0; u8::MAX as usize * 6],
    };
    let mut pixels = [[0; 3]; EDGE * EDGE];
    let frame = rgb.as_chunks_mut::<3>().0;
    for top in (y.start..y.end).step_by(EDGE) {
        let h = EDGE.min(y.end - top);
        for left in (x.start..x.end).step_by(EDGE) {
            let w = EDGE.min(x.end - left);
            let block = &mut pixels[..w * h];
            tile.decode(io, block, w).await?;
            let visible = w.min(width.saturating_sub(left));
            if visible > 0 {
                for (i, row) in block.chunks_exact(w).enumerate() {
                    let start = (top + i) * width + left;
                    frame[start..start + visible].copy_from_slice(&row[..visible]);
                }
            }
        }
    }
    Ok(())
}
