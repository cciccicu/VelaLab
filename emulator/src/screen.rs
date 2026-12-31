//! Logical device frames, screenshots and read-only subscriptions.
mod rfb;

use crate::{Model, Session, Subscription, replace};
use anyhow::{Context, Result};
pub(crate) use rfb::Viewer;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{sync::watch, time::timeout};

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
