//! Read-only RFB 3.8 viewer for QEMU's loopback display.
mod hextile;

use super::{Frame, Model};
use crate::stamp;
use anyhow::{Result, bail, ensure};
use std::sync::Arc;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
};

const HEXTILE: u8 = 5;

pub(crate) struct Viewer {
    io: BufReader<TcpStream>,
    frame: Frame,
    wire_width: u16,
    incremental: bool,
}

impl Viewer {
    pub async fn open(port: u16, model: &'static Model, raw_screen: bool) -> Result<Self> {
        let screen = model.screen;
        let mut io = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port)).await?;
        io.set_nodelay(true)?;
        let mut version = [0; 12];
        io.read_exact(&mut version).await?;
        ensure!(&version == b"RFB 003.008\n", "QEMU 未提供 RFB 3.8");
        io.write_all(&version).await?;
        let count = io.read_u8().await?;
        let mut modes = vec![0; count as usize];
        io.read_exact(&mut modes).await?;
        ensure!(modes.contains(&1), "QEMU 本机显示通道配置不符");
        io.write_u8(1).await?;
        ensure!(io.read_u32().await? == 0, "QEMU 拒绝显示连接");
        io.write_u8(1).await?; // share with other readers
        let actual = [io.read_u16().await?, io.read_u16().await?];
        // QEMU ui/vnc.c transmits 16-pixel dirty blocks. The last one
        // includes padding on 212 and 466 px panels. Never scale the image.
        let wire_width = screen[0].next_multiple_of(16);
        ensure!(
            [wire_width, screen[1]] == actual,
            "RFB 尺寸异常 {actual:?}，设备屏幕 {screen:?}"
        );
        let mut format = [0; 16];
        io.read_exact(&mut format).await?;
        let name_len = io.read_u32().await?;
        tokio::io::copy(&mut (&mut io).take(name_len.into()), &mut tokio::io::sink()).await?;
        // SetPixelFormat: little-endian RGBX, then request lossless Hextile.
        io.write_all(&[
            0, 0, 0, 0, 32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 0, 8, 16, 0, 0, 0, 2, 0, 0, 1, 0, 0,
            0, HEXTILE,
        ])
        .await?;
        let [w, h] = screen.map(usize::from);
        Ok(Self {
            io: BufReader::new(io),
            wire_width,
            incremental: false,
            frame: Frame {
                model,
                raw_screen,
                captured: String::new(),
                rgb: vec![0; w * h * 3].into(),
            },
        })
    }

    pub async fn next(&mut self) -> Result<Frame> {
        let [width, height] = self.frame.model.screen;
        let [wh, wl] = self.wire_width.to_be_bytes();
        let [hh, hl] = height.to_be_bytes();
        loop {
            self.io
                .write_all(&[3, self.incremental as u8, 0, 0, 0, 0, wh, wl, hh, hl])
                .await?;
            loop {
                match self.io.read_u8().await? {
                    0 => break,
                    2 => continue, // bell
                    3 => {
                        let mut pad = [0; 3];
                        self.io.read_exact(&mut pad).await?;
                        let len = self.io.read_u32().await?;
                        tokio::io::copy(
                            &mut (&mut self.io).take(len.into()),
                            &mut tokio::io::sink(),
                        )
                        .await?;
                    }
                    kind => bail!("不支持的 RFB 消息 {kind}"),
                }
            }
            self.io.read_u8().await?;
            let count = self.io.read_u16().await?;
            if count == 0 {
                continue;
            }
            let pixels = Arc::make_mut(&mut self.frame.rgb);
            for _ in 0..count {
                let x = self.io.read_u16().await? as usize;
                let y = self.io.read_u16().await? as usize;
                let w = self.io.read_u16().await? as usize;
                let h = self.io.read_u16().await? as usize;
                let encoding = self.io.read_i32().await?;
                ensure!(
                    encoding == i32::from(HEXTILE),
                    "不支持的 RFB 编码 {encoding}"
                );
                ensure!(
                    w > 0 && h > 0 && x + w <= self.wire_width as usize && y + h <= height as usize,
                    "RFB 区域越界"
                );
                hextile::read(&mut self.io, pixels, width as usize, x..x + w, y..y + h).await?;
            }
            self.incremental = true;
            self.frame.captured = stamp();
            return Ok(self.frame.clone());
        }
    }
}

#[cfg(test)]
mod tests;
