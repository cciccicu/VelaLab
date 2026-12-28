use crate::{
    Button, Device, Model, WakeMethod,
    worker::{self, Channel, Motion, Request},
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use tokio::time::{Duration, Instant, sleep, sleep_until, timeout};

const LIMIT: Duration = Duration::from_secs(3);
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
    io: Channel,
    model: &'static Model,
    raw: bool,
}
impl Touch {
    async fn send(&mut self, motion: Motion) -> Result<()> {
        timeout(LIMIT, async {
            worker::send(&mut self.io, motion).await?;
            worker::response(&mut self.io).await
        })
        .await
        .context("等待触摸响应超时")?
    }
    pub async fn move_to(&mut self, pos: [u16; 2]) -> Result<()> {
        validate(self.model, self.raw, pos)?;
        self.send(Motion::Move(pos)).await
    }
    pub async fn up(mut self) -> Result<()> {
        self.send(Motion::Up).await
    }
}

#[derive(Debug, Serialize)]
pub struct Gesture {
    pub instance: String,
    pub sent: bool,
    pub start: [u16; 2],
    pub end: [u16; 2],
    pub duration_ms: u32,
}

#[derive(Debug, Serialize)]
pub struct Wake {
    pub instance: String,
    pub taps: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button: Option<Button>,
    pub panel_visible: bool,
}

impl Device {
    pub async fn touch_down(&self, pos: [u16; 2]) -> Result<Touch> {
        let raw = self.raw_screen;
        validate(self.model, raw, pos)?;
        let run = self.active()?;
        timeout(LIMIT, async {
            let mut io = worker::open(&run, Request::Down(pos)).await?;
            worker::response::<()>(&mut io).await?;
            Ok(Touch {
                io,
                model: self.model,
                raw,
            })
        })
        .await
        .context("等待按下响应超时")?
    }
    pub async fn tap(&self, pos: [u16; 2], duration_ms: u32) -> Result<Gesture> {
        self.swipe(pos, pos, duration_ms).await
    }
    pub async fn swipe(&self, start: [u16; 2], end: [u16; 2], duration_ms: u32) -> Result<Gesture> {
        ensure!(
            (1..=10000).contains(&duration_ms),
            "按压或滑动时长须在 1 到 10000 ms 之间"
        );
        // The panel is convex. Only the two requested endpoints matter;
        // rounding intermediate coordinates can cross the mask by one pixel.
        if start != end {
            validate(self.model, self.raw_screen, end)?;
        }
        let mut touch = self.touch_down(start).await?;
        let duration = Duration::from_millis(duration_ms.into());
        if start == end {
            sleep(duration).await;
        } else {
            let steps = (duration_ms / 20).max(1);
            let began = Instant::now();
            for i in 1..=steps {
                sleep_until(began + duration * i / steps).await;
                let pos = [0, 1].map(|a| {
                    ((start[a] as u32 * (steps - i) + end[a] as u32 * i + steps / 2) / steps) as u16
                });
                touch.send(Motion::Move(pos)).await?;
            }
        }
        touch.up().await?;
        Ok(Gesture {
            instance: self.name.clone(),
            sent: true,
            start,
            end,
            duration_ms,
        })
    }
    pub async fn button(&self, button: Button, duration_ms: u32) -> Result<()> {
        ensure!(
            self.model.buttons.contains(&button),
            "{} 没有此实体键",
            self.model.name
        );
        ensure!(
            (1..=10000).contains(&duration_ms),
            "按键时长须在 1 到 10000 ms 之间"
        );
        let run = self.active()?;
        timeout(
            LIMIT + Duration::from_millis(duration_ms.into()),
            worker::request(&run, Request::Button(button, duration_ms)),
        )
        .await
        .context("等待按键响应超时")?
    }
    /// Rotate the crown. A positive value scrolls downwards in a list.
    /// The firmware decides whether the current screen accepts rotation.
    pub async fn crown(&self, steps: i16) -> Result<()> {
        ensure!(self.model.crown, "{} 未接入旋转表冠", self.model.name);
        let duration = crown_duration(steps)?;
        let run = self.active()?;
        timeout(
            LIMIT + duration,
            worker::request(&run, Request::Crown(steps)),
        )
        .await
        .context("等待表冠输入响应超时")?
    }

    pub async fn wake(&self) -> Result<Wake> {
        let state = self.probe().await?;
        let mut result = Wake {
            instance: self.name.clone(),
            taps: 0,
            button: None,
            panel_visible: state.panel_visible,
        };
        if !result.panel_visible || state.xring.as_ref().is_some_and(|d| d.panel_idle) {
            match self.model.wake {
                WakeMethod::Tap => result.taps = 1,
                WakeMethod::DoubleTap => result.taps = 2,
                WakeMethod::Home => {
                    self.button(Button::Home, 100).await?;
                    result.button = Some(Button::Home);
                }
            }
            for i in 0..result.taps {
                if i != 0 {
                    sleep(Duration::from_millis(100)).await;
                }
                self.tap(self.model.screen.map(|v| v / 2), 80).await?;
            }
            if let Some(display) = state.xring {
                result.panel_visible = self.wait_xring_panel(display.frames).await?;
                return Ok(result);
            }
            // A wake gesture is sent exactly once. Observe the LCDC's
            // display-on state; a sleeping TCG guest may need considerably
            // more time than an idle device. A static GRAM image can be
            // displayed without a new transfer.
            timeout(LIMIT, async {
                loop {
                    let probe = self.probe().await?;
                    ensure!(probe.qmp == "running", "QEMU 当前状态为 {}", probe.qmp);
                    if probe.panel_visible {
                        return Ok::<(), anyhow::Error>(());
                    }
                    sleep(Duration::from_millis(50)).await;
                }
            })
            .await
            .with_context(|| format!("{} 唤醒后 3 秒内屏幕未点亮", self.name))??;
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
