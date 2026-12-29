//! Read-only RFB 3.8 viewer for QEMU's loopback display. No window or event loop.
use crate::{Model, Session, Subscription, replace, stamp};
use anyhow::{Context, Result, bail, ensure};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::watch,
    time::timeout,
};

impl Model {
    /// Half-open span of visible pixel centers on a logical display row.
    /// The raw framebuffer and firmware coordinates are never cropped.
    pub fn visible_span(&self, y: u16) -> std::ops::Range<u16> {
        let [width, height] = self.screen;
        if y >= height {
            return 0..0;
        }
        let r = u32::from(self.corner_radius);
        let edge = u32::from(y.min(height - 1 - y));
        if edge >= r {
            return 0..width;
        }
        // Twice the distances to avoid rounding half-pixel coordinates.
        let dy = 2 * (r - edge) - 1;
        let dx = (4 * r * r - dy * dy).isqrt();
        let inset = (r - dx.div_ceil(2)) as u16;
        inset..width - inset
    }
}

/// RGB888, tightly packed rows, device pixels, no scaling or rotation.
#[derive(Clone, Debug)]
pub struct Frame {
    pub model: &'static Model,
    pub captured: String,
    pub rgb: Arc<[u8]>,
    pub(crate) raw_screen: bool,
}

impl Frame {
    /// Keep device coordinates intact. Pixels outside the panel are transparent
    /// unless the device handle explicitly selected the raw framebuffer.
    pub fn png(&self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let [w, h] = self.model.screen;
        let mut encoder = png::Encoder::new(&mut bytes, w.into(), h.into());
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        if self.raw_screen {
            encoder.set_color(png::ColorType::Rgb);
            encoder.write_header()?.write_image_data(&self.rgb)?;
        } else {
            let mut rgba = vec![0; usize::from(w) * usize::from(h) * 4];
            for y in 0..h {
                let row = usize::from(y) * usize::from(w);
                for x in self.model.visible_span(y) {
                    let i = row + usize::from(x);
                    rgba[4 * i..4 * i + 3].copy_from_slice(&self.rgb[3 * i..3 * i + 3]);
                    rgba[4 * i + 3] = 255;
                }
            }
            encoder.set_color(png::ColorType::Rgba);
            encoder.write_header()?.write_image_data(&rgba)?;
        }
        Ok(bytes)
    }
}

pub(crate) struct Viewer {
    io: TcpStream,
    frame: Frame,
    wire_width: u16,
    row: Vec<u8>,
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
        // SetPixelFormat: little-endian RGBX, then advertise only Raw rectangles.
        io.write_all(&[
            0, 0, 0, 0, 32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 0, 8, 16, 0, 0, 0, 2, 0, 0, 1, 0, 0,
            0, 0,
        ])
        .await?;
        let [w, h] = screen.map(usize::from);
        Ok(Self {
            io,
            wire_width,
            row: vec![0; wire_width as usize * 4],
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
                ensure!(encoding == 0, "不支持的 RFB 编码 {encoding}");
                ensure!(
                    x + w <= self.wire_width as usize && y + h <= height as usize,
                    "RFB 区域越界"
                );
                let visible = w.min((width as usize).saturating_sub(x));
                for line in y..y + h {
                    let row = &mut self.row[..w * 4];
                    self.io.read_exact(row).await?;
                    if visible == 0 {
                        continue;
                    }
                    let offset = 3 * (line * width as usize + x);
                    for (dst, src) in pixels[offset..offset + 3 * visible]
                        .chunks_exact_mut(3)
                        .zip(row.chunks_exact(4))
                    {
                        dst.copy_from_slice(&src[..3]);
                    }
                }
            }
            self.incremental = true;
            self.frame.captured = stamp();
            return Ok(self.frame.clone());
        }
    }
}

#[derive(Debug, serde::Serialize)]
pub struct Screenshot {
    pub instance: String,
    pub path: PathBuf,
    pub screen: [u16; 2],
    pub captured: String,
    pub raw: bool,
    #[serde(skip)]
    pub png: Vec<u8>,
}

impl Session {
    async fn viewer(&self) -> Result<(Viewer, Frame)> {
        let run = self.active()?;
        timeout(Duration::from_secs(3), async {
            let mut viewer = Viewer::open(run.endpoints.vnc, self.model(), self.raw_screen).await?;
            let frame = viewer.next().await?;
            // RFB does not carry the worker session id. Check the binding
            // once the first frame has arrived.
            self.active()?;
            Ok((viewer, frame))
        })
        .await
        .context("读取实时画面超时 (3s)")?
    }

    /// Frames belong to this run only. A restart ends the old subscription.
    pub async fn subscribe_frames(&self) -> Result<Subscription<Frame>> {
        let (mut viewer, first) = self.viewer().await?;
        let (tx, rx) = watch::channel(Ok(first));
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _=tx.closed()=>break,
                    frame=viewer.next()=>{
                        let terminal=frame.is_err();
                        if tx.send(frame.map_err(Arc::new)).is_err() || terminal {break;}
                    }
                }
            }
        });
        Ok(rx)
    }
    pub async fn frame(&self) -> Result<Frame> {
        Ok(self.viewer().await?.1)
    }

    /// Capture a live frame and write one PNG to the requested destination.
    pub async fn screenshot(&self, output: Option<&Path>) -> Result<Screenshot> {
        let path = match output {
            Some(path) => std::path::absolute(path)?,
            None => self.device.path.join("screenshot.png"),
        };
        let frame = self.frame().await?;
        let png = frame.png()?;
        // The default destination is inside this instance, which may have
        // been deleted and re-created during capture.
        let _lock = output
            .is_none()
            .then(|| self.device.lifecycle_lock())
            .transpose()?;
        replace(&path, &png)?;
        Ok(Screenshot {
            instance: self.device.name.clone(),
            path,
            screen: self.model().screen,
            captured: frame.captured,
            raw: self.raw_screen,
            png,
        })
    }
}
