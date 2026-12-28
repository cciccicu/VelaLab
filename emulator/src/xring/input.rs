use crate::Device;
use anyhow::{Context, Result, ensure};
use tokio::time::{Duration, sleep, timeout};

impl Device {
    /// Backlight programming can precede the first scanout by seconds.
    /// While exiting always-on mode, IDMOFF can also precede the new
    /// interactive frame. Observe a transfer after the original sample.
    pub(crate) async fn wait_xring_panel(&self, frames: u64) -> Result<bool> {
        let session = self.active()?.session;
        let limit = Duration::from_secs(if cfg!(windows) { 24 } else { 6 });
        timeout(limit, async {
            loop {
                let state = self.probe().await?;
                ensure!(
                    self.active()?.session == session,
                    "{} 唤醒期间实例已重启",
                    self.name
                );
                ensure!(state.qmp == "running", "{} 唤醒期间 QEMU 未运行", self.name);
                let d = state.xring.context("缺少 XRING 显示状态")?;
                if state.panel_visible && !d.panel_idle && d.frames > frames {
                    return Ok(true);
                }
                sleep(Duration::from_millis(80)).await;
            }
        })
        .await
        .with_context(|| format!("{} 已发送唤醒键，等待 XRING 唤醒后的新帧超时", self.name))?
    }
}
