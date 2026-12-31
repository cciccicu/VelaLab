//! Live streams stay bound to the session that opened them. Only this
//! module handles the SDK's image envelope and per-event touch replies.
use crate::{Session, Stream, decode};
use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::json;

#[derive(Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum FrameFormat {
    Png,
    Rgb888,
}

pub struct Frames(Stream);
impl Frames {
    /// Base64 image data for direct forwarding to a webview.
    pub async fn next(&mut self) -> Result<String> {
        let mut frame = self.0.next().await?;
        let image = frame.get_mut("image").context("官方模拟器缺少画面数据")?;
        serde_json::from_value(image.take()).context("官方模拟器画面格式无效")
    }

    pub async fn next_bytes(&mut self) -> Result<Vec<u8>> {
        let frame = self.0.next().await?;
        decode(&frame["image"])
    }
}

pub struct Touch(Stream);
impl Touch {
    pub async fn send(&mut self, event: impl Serialize) -> Result<()> {
        self.0.send(event).await?;
        self.0.next().await?;
        Ok(())
    }
}

impl Session {
    pub async fn frames(&self, format: FrameFormat) -> Result<Frames> {
        Ok(Frames(
            self.stream(json!({ "action": "frames", "arg": format }))
                .await?,
        ))
    }

    pub async fn touch(&self) -> Result<Touch> {
        Ok(Touch(self.stream(json!({ "action": "touch" })).await?))
    }

    pub async fn terminal(
        &self,
        mut rx: tokio::sync::mpsc::UnboundedReceiver<String>,
        output: impl Fn(Vec<u8>) -> Result<()>,
    ) -> Result<()> {
        let mut term = self.stream(json!({ "action": "terminal" })).await?;
        loop {
            tokio::select! {
                data = rx.recv() => match data {
                    Some(data) => term.send(json!({ "data": data })).await?,
                    None => return Ok(()),
                },
                data = term.next() => output(decode(&data?["data"])?)?,
            }
        }
    }
}
