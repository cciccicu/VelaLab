use crate::{
    Button, ErrorCode, InputDelivery, Model, OperationError, Session, WakeMethod,
    lifecycle::Run,
    protocol::{self, Channel, Motion, PRESS_TIMEOUT, REQUEST_TIMEOUT, Request},
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use tokio::io::AsyncBufReadExt;
use tokio::time::{Duration, Instant, sleep, sleep_until, timeout, timeout_at};

// The hub reports signed optical motion. Pace wheel detents so that
// a normal rotation can be consumed without saturating the accumulator.
pub(super) const CROWN_INTERVAL: Duration = Duration::from_millis(80);

pub(super) fn crown_duration(steps: i16) -> Result<Duration> {
    let count = steps.unsigned_abs();
    ensure!(
        (1..=64).contains(&count),
        ErrorCode::InvalidArgument.with_message("表冠旋转步数须为 -64 到 -1 或 1 到 64")
    );
    Ok(CROWN_INTERVAL * u32::from(count - 1))
}

pub(super) fn validate_canvas([w, h]: [u16; 2], [x, y]: [u16; 2]) -> Result<()> {
    ensure!(
        x < w && y < h,
        ErrorCode::InvalidArgument.with_message(format!("触摸点 ({x}, {y}) 超出画布 {w}×{h}"))
    );
    Ok(())
}

fn validate(model: &Model, raw: bool, [x, y]: [u16; 2]) -> Result<()> {
    validate_canvas(model.screen, [x, y])?;
    if !raw {
        let span = model.visible_span(y);
        ensure!(
            span.contains(&x),
            ErrorCode::InvalidArgument.with_message(format!(
                "触摸点 ({x}, {y}) 超出屏幕可视区域，该行可见的 x 坐标为 {} 到 {}",
                span.start,
                span.end - 1
            ))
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
                ready.map_err(OperationError::transport).context(Unconfirmed)?;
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
        .context("等待触摸响应超时")
        .and_then(|r| r)
        .context(Unconfirmed)?;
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
    pub slide_up: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button: Option<Button>,
}

impl Wake {
    pub fn sent(&self) -> bool {
        self.taps > 0 || self.slide_up || self.button.is_some()
    }
}

#[derive(Debug)]
struct Unconfirmed;
impl std::fmt::Display for Unconfirmed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("输入已开始，结果未知")
    }
}

/// Classify a failed input without guessing whether a timed-out press reached the panel.
pub(crate) fn input_delivery(error: &anyhow::Error) -> InputDelivery {
    if error.is::<Unconfirmed>() {
        InputDelivery::Unknown
    } else {
        InputDelivery::NotSent
    }
}

// Connect before marking delivery uncertain. A worker can explicitly reject a
// busy request. Losing the response after a write is never grounds to resend it.
async fn submit(
    run: &Run,
    request: Request,
    limit: Duration,
    message: &'static str,
) -> Result<Channel> {
    let deadline = Instant::now() + limit;
    let mut io = timeout_at(deadline, protocol::connect(run))
        .await
        .context("连接设备管理进程超时")??;
    let result = timeout_at(deadline, async {
        protocol::send(&mut io, (&run.session, request)).await?;
        protocol::response::<()>(&mut io).await
    })
    .await
    .context(message)
    .and_then(|r| r);
    match result {
        Ok(()) => Ok(io),
        Err(e)
            if e.downcast_ref::<OperationError>()
                .is_some_and(|e| e.code == ErrorCode::Busy) =>
        {
            Err(e)
        }
        Err(e) => Err(e.context(Unconfirmed)),
    }
}

impl Session {
    /// Pin a multi-step interaction to one firmware boot. Ordinary window
    /// input remains usable after a reset within the same worker session.
    pub(crate) async fn bind_sequence(mut self) -> Result<Self> {
        if self.sequence_generation.is_none() {
            self.sequence_generation = Some(self.boot_generation().await?);
        }
        Ok(self)
    }

    pub(crate) async fn check_sequence(&self) -> Result<()> {
        if let Some(expected) = self.sequence_generation {
            ensure!(
                self.boot_generation().await? == expected,
                OperationError::changed()
            );
        }
        Ok(())
    }

    pub async fn touch_down(&self, pos: [u16; 2]) -> Result<Touch> {
        validate(self.model(), self.raw_screen, pos)?;
        self.press(&self.active()?, pos).await
    }
    async fn press(&self, run: &Run, pos: [u16; 2]) -> Result<Touch> {
        let io = submit(
            run,
            Request::Down(pos, self.sequence_generation),
            PRESS_TIMEOUT,
            "等待按下响应超时",
        )
        .await?;
        Ok(Touch {
            io: Some(io),
            model: self.model(),
            raw: self.raw_screen,
        })
    }
    pub async fn tap(&self, pos: [u16; 2], duration_ms: u32) -> Result<()> {
        self.swipe(pos, pos, duration_ms).await
    }
    pub async fn swipe(&self, start: [u16; 2], end: [u16; 2], duration_ms: u32) -> Result<()> {
        ensure!(
            (1..=10000).contains(&duration_ms),
            ErrorCode::InvalidArgument.with_message("按压或滑动时长须在 1 到 10000 ms 之间")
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
            ErrorCode::Unsupported.with_message(format!("{} 没有此实体键", self.model().name))
        );
        ensure!(
            (1..=10000).contains(&duration_ms),
            ErrorCode::InvalidArgument.with_message("按键时长须在 1 到 10000 ms 之间")
        );
        self.send_button(&self.active()?, button, duration_ms).await
    }
    async fn send_button(&self, run: &Run, button: Button, duration_ms: u32) -> Result<()> {
        submit(
            run,
            Request::Button(button, duration_ms, self.sequence_generation),
            PRESS_TIMEOUT + Duration::from_millis(duration_ms.into()),
            "等待按键响应超时",
        )
        .await?;
        Ok(())
    }
    /// Rotate the crown. A positive value scrolls downwards in a list.
    /// The firmware decides whether the current screen accepts rotation.
    pub async fn crown(&self, steps: i16) -> Result<()> {
        ensure!(
            self.model().crown,
            ErrorCode::Unsupported.with_message(format!("{} 未接入旋转表冠", self.model().name))
        );
        let duration = crown_duration(steps)?;
        let run = self.active()?;
        submit(
            &run,
            Request::Crown(steps, self.sequence_generation),
            REQUEST_TIMEOUT + duration,
            "等待表冠输入响应超时",
        )
        .await?;
        Ok(())
    }

    /// Success confirms the active panel. An already awake device receives no input.
    pub async fn wake(&self) -> Result<Wake> {
        let session = self.clone().bind_sequence().await?;
        let run = session.active()?;
        let state = session.device.probe(&run).await?;
        let mut result = Wake {
            taps: 0,
            slide_up: false,
            button: None,
        };
        if state.screen_state() == crate::ScreenState::Awake {
            session.check_sequence().await?;
            return Ok(result);
        }
        let model = self.model();
        // Under -icount the firmware can miss a short wall-clock press,
        // and scanout may lag several seconds behind the input. Keep the
        // XRING frame check and explicit button durations independent.
        let (home_ms, panel_secs) = if model.uses_bes_instruction_clock() {
            (550, 12)
        } else {
            (100, 3)
        };
        match model.wake {
            WakeMethod::Tap | WakeMethod::DoubleTap if state.slide_up == Some(true) => {
                let [w, h] = model.screen;
                session
                    .swipe([w / 2, h - h / 6], [w / 2, h / 6], 230)
                    .await?;
                result.slide_up = true;
            }
            WakeMethod::Tap => result.taps = 1,
            WakeMethod::DoubleTap => result.taps = 2,
            WakeMethod::Home => {
                session.send_button(&run, Button::Home, home_ms).await?;
                result.button = Some(Button::Home);
            }
        }
        for i in 0..result.taps {
            if i != 0 {
                sleep(Duration::from_millis(100)).await;
            }
            let press = session.press(&run, model.screen.map(|v| v / 2)).await;
            let mut touch = match press {
                Err(e) if i > 0 && !e.is::<Unconfirmed>() => return Err(e.context(Unconfirmed)),
                result => result?,
            };
            touch
                .send(Motion::Up, sleep(Duration::from_millis(80)))
                .await?;
        }
        if let Some(display) = state.xring {
            self.device
                .wait_xring_panel(&run, display.frames)
                .await
                .context(Unconfirmed)?;
        } else {
            // A static GRAM image can be displayed without a new transfer.
            timeout(Duration::from_secs(panel_secs), async {
                loop {
                    let probe = self.device.probe(&run).await?;
                    ensure!(probe.qmp == "running", "QEMU 当前状态为 {}", probe.qmp);
                    if probe.screen_state() == crate::ScreenState::Awake {
                        return Ok::<(), anyhow::Error>(());
                    }
                    sleep(Duration::from_millis(50)).await;
                }
            })
            .await
            .with_context(|| {
                let hint = if result.taps > 0 && state.slide_up.is_none() {
                    "，请核对设备是否设置为上滑唤醒"
                } else {
                    ""
                };
                format!("{} 唤醒后 {panel_secs} 秒内屏幕未点亮{hint}", self.device.name)
            })
            .and_then(|r| r)
            .context(Unconfirmed)?;
        }
        session.check_sequence().await.context(Unconfirmed)?;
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
