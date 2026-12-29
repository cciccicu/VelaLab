use crate::{
    Button, Model, Session, WakeMethod, WorkerError,
    lifecycle::Run,
    protocol::{self, Channel, Motion, PRESS_TIMEOUT, REQUEST_TIMEOUT, Request},
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use tokio::io::AsyncBufReadExt;
use tokio::time::{Duration, Instant, sleep, sleep_until, timeout};

// The hub reports signed optical motion. Pace wheel detents so that
// a normal rotation can be consumed without saturating the accumulator.
pub(super) const CROWN_INTERVAL: Duration = Duration::from_millis(80);

pub(super) fn crown_duration(steps: i16) -> Result<Duration> {
    let count = steps.unsigned_abs();
    ensure!(
        (1..=64).contains(&count),
        "表冠旋转步数须为 -64 到 -1 或 1 到 64"
    );
    Ok(CROWN_INTERVAL * u32::from(count - 1))
}

pub(super) fn validate_canvas([w, h]: [u16; 2], [x, y]: [u16; 2]) -> Result<()> {
    ensure!(x < w && y < h, "触摸点 ({x}, {y}) 超出画布 {w}×{h}");
    Ok(())
}

fn validate(model: &Model, raw: bool, [x, y]: [u16; 2]) -> Result<()> {
    validate_canvas(model.screen, [x, y])?;
    if !raw {
        let span = model.visible_span(y);
        ensure!(
            span.contains(&x),
            "触摸点 ({x}, {y}) 超出屏幕可视区域，该行可见的 x 坐标为 {} 到 {}",
            span.start,
            span.end - 1
        );
    }
    Ok(())
}

/// One active finger. The worker also releases it when this handle is dropped.
pub struct Touch {
    io: Option<Channel>,
    model: &'static Model,
    raw: bool,
}
impl Touch {
    async fn send(&mut self, motion: Motion, wait: impl Future<Output = ()>) -> Result<()> {
        // Taking ownership also closes the connection if this future is
        // cancelled. A late move reply must never acknowledge another motion.
        let mut io = self.io.take().context("触摸已中断，请重新按下")?;
        // A reset can end the gesture while the finger is still down.
        // Leave the reply buffered so the normal decoder retains its code.
        let send = tokio::select! {
            biased;
            ready = io.fill_buf() => {
                ready.map_err(WorkerError::transport)?;
                false
            }
            _ = wait => true,
        };
        let limit = match motion {
            // A failed move also triggers a release on the worker.
            Motion::Move(_) => PRESS_TIMEOUT,
            Motion::Up => REQUEST_TIMEOUT,
        };
        timeout(limit, async {
            if send {
                protocol::send(&mut io, motion).await?;
            }
            protocol::response::<()>(&mut io).await
        })
        .await
        .context("等待触摸响应超时，操作结果未知")??;
        self.io = Some(io);
        Ok(())
    }
    pub async fn move_to(&mut self, pos: [u16; 2]) -> Result<()> {
        validate(self.model, self.raw, pos)?;
        self.send(Motion::Move(pos), std::future::ready(())).await
    }
    pub async fn up(mut self) -> Result<()> {
        self.send(Motion::Up, std::future::ready(())).await
    }
}

#[derive(Debug, Serialize)]
pub struct Wake {
    pub taps: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button: Option<Button>,
    pub panel_visible: bool,
}

impl Session {
    pub async fn touch_down(&self, pos: [u16; 2]) -> Result<Touch> {
        validate(self.model(), self.raw_screen, pos)?;
        self.press(&self.active()?, pos).await
    }
    async fn press(&self, run: &Run, pos: [u16; 2]) -> Result<Touch> {
        timeout(PRESS_TIMEOUT, async {
            let mut io = protocol::open(run, Request::Down(pos)).await?;
            protocol::response::<()>(&mut io).await?;
            Ok(Touch {
                io: Some(io),
                model: self.model(),
                raw: self.raw_screen,
            })
        })
        .await
        .context("等待按下响应超时，操作结果未知")?
    }
    pub async fn tap(&self, pos: [u16; 2], duration_ms: u32) -> Result<()> {
        self.swipe(pos, pos, duration_ms).await
    }
    pub async fn swipe(&self, start: [u16; 2], end: [u16; 2], duration_ms: u32) -> Result<()> {
        ensure!(
            (1..=10000).contains(&duration_ms),
            "按压或滑动时长须在 1 到 10000 ms 之间"
        );
        // The panel is convex. Only the two requested endpoints matter;
        // rounding intermediate coordinates can cross the mask by one pixel.
        if start != end {
            validate(self.model(), self.raw_screen, end)?;
        }
        let mut touch = self.touch_down(start).await?;
        let duration = Duration::from_millis(duration_ms.into());
        if start == end {
            touch.send(Motion::Up, sleep(duration)).await?;
        } else {
            let steps = (duration_ms / 20).max(1);
            let began = Instant::now();
            for i in 1..=steps {
                let at = began + duration * i / steps;
                let pos = [0, 1].map(|a| {
                    ((start[a] as u32 * (steps - i) + end[a] as u32 * i + steps / 2) / steps) as u16
                });
                touch.send(Motion::Move(pos), sleep_until(at)).await?;
            }
            touch.up().await?;
        }
        Ok(())
    }
    pub async fn button(&self, button: Button, duration_ms: u32) -> Result<()> {
        ensure!(
            self.model().buttons.contains(&button),
            "{} 没有此实体键",
            self.model().name
        );
        ensure!(
            (1..=10000).contains(&duration_ms),
            "按键时长须在 1 到 10000 ms 之间"
        );
        Self::send_button(&self.active()?, button, duration_ms).await
    }
    async fn send_button(run: &Run, button: Button, duration_ms: u32) -> Result<()> {
        timeout(
            PRESS_TIMEOUT + Duration::from_millis(duration_ms.into()),
            protocol::request(run, Request::Button(button, duration_ms)),
        )
        .await
        .context("等待按键响应超时，操作结果未知")?
    }
    /// Rotate the crown. A positive value scrolls downwards in a list.
    /// The firmware decides whether the current screen accepts rotation.
    pub async fn crown(&self, steps: i16) -> Result<()> {
        ensure!(self.model().crown, "{} 未接入旋转表冠", self.model().name);
        let duration = crown_duration(steps)?;
        let run = self.active()?;
        timeout(
            REQUEST_TIMEOUT + duration,
            protocol::request(&run, Request::Crown(steps)),
        )
        .await
        .context("等待表冠输入响应超时")?
    }

    pub async fn wake(&self) -> Result<Wake> {
        // The worker checks this session on every input and status request.
        let run = self.active()?;
        let state = self.device.probe(&run).await?;
        let mut result = Wake {
            taps: 0,
            button: None,
            panel_visible: state.panel_visible,
        };
        if !state.panel_awake() {
            match self.model().wake {
                WakeMethod::Tap => result.taps = 1,
                WakeMethod::DoubleTap => result.taps = 2,
                WakeMethod::Home => {
                    Self::send_button(&run, Button::Home, 100).await?;
                    result.button = Some(Button::Home);
                }
            }
            for i in 0..result.taps {
                if i != 0 {
                    sleep(Duration::from_millis(100)).await;
                }
                let mut touch = self.press(&run, self.model().screen.map(|v| v / 2)).await?;
                touch
                    .send(Motion::Up, sleep(Duration::from_millis(80)))
                    .await?;
            }
            if let Some(display) = state.xring {
                result.panel_visible = self.device.wait_xring_panel(&run, display.frames).await?;
                return Ok(result);
            }
            // A wake gesture is sent exactly once. Observe the LCDC's
            // display-on state; a sleeping TCG guest may need considerably
            // more time than an idle device. A static GRAM image can be
            // displayed without a new transfer.
            timeout(Duration::from_secs(3), async {
                loop {
                    let probe = self.device.probe(&run).await?;
                    ensure!(probe.qmp == "running", "QEMU 当前状态为 {}", probe.qmp);
                    if probe.panel_visible {
                        return Ok::<(), anyhow::Error>(());
                    }
                    sleep(Duration::from_millis(50)).await;
                }
            })
            .await
            .with_context(|| format!("{} 唤醒后 3 秒内屏幕未点亮", self.device.name))??;
            result.panel_visible = true;
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crown_duration_is_symmetric_and_rejects_invalid_counts() {
        for steps in [0, -65, 65, i16::MIN, i16::MAX] {
            assert!(crown_duration(steps).is_err());
        }
        for steps in [1, -1] {
            assert_eq!(crown_duration(steps).unwrap(), Duration::ZERO);
        }
        for steps in [64, -64] {
            assert_eq!(crown_duration(steps).unwrap(), CROWN_INTERVAL * 63);
        }
    }
}
