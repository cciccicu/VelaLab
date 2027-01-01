//! The input socket is exclusive for the duration of a press or drag.
//! Streaming peripherals use the probe socket so they can continue during a drag.
use super::Service;
use crate::{
    OperationError,
    protocol::{Channel, IO_TIMEOUT, Motion, receive, send},
};
use anyhow::{Context, Result, ensure};
use std::time::Duration;
use tokio::time::{Instant, timeout, timeout_at};

impl Service {
    // Always release outside the cancellable part, even if the reset came
    // while waiting for a press acknowledgement or the client's next move.
    fn finish_input(&self, generation: u64, action: Result<()>, release: Result<()>) -> Result<()> {
        match (action, release) {
            (Err(cause), Err(up)) => {
                return Err(cause.context(format!("输入失败且无法松开（{up:#}）")));
            }
            (result, up) => result.and(up)?,
        }
        ensure!(
            self.startup.borrow().generation == generation,
            OperationError::changed()
        );
        Ok(())
    }

    pub(super) async fn crown(&self, steps: i16) -> Result<()> {
        let duration = crate::input::crown_duration(steps)?;
        let mut endpoint = self.input.try_lock().context("设备正在处理其他输入")?;
        let mut sent = 0;
        timeout(IO_TIMEOUT + duration, async {
            let mut monitor = endpoint.take().await.context("连接 QMP 表冠端口")?;
            for i in 0..steps.unsigned_abs() {
                if i != 0 {
                    tokio::time::sleep(crate::input::CROWN_INTERVAL).await;
                }
                let step = if self.session.model().is_xring() {
                    crate::sensors::Physical::Crown(steps.signum() * 32)
                        .submit(self.session.model(), &mut monitor)
                        .await
                        .map(|_| ())
                } else {
                    monitor.wheel(steps > 0).await
                };
                step.with_context(|| format!("表冠旋转中断，已发送 {sent} 步"))?;
                sent += 1;
            }
            endpoint.release(monitor);
            Ok(())
        })
        .await
        .with_context(|| format!("表冠旋转超时，已发送 {sent} 步"))?
    }

    pub(super) async fn button(&self, generation: u64, key: crate::Button, ms: u32) -> Result<()> {
        ensure!((1..=10000).contains(&ms), "按键时长超出范围");
        let mut endpoint = self.input.try_lock().context("设备正在处理其他输入")?;
        let deadline = Instant::now() + IO_TIMEOUT;
        let mut q = timeout_at(deadline, endpoint.take())
            .await
            .context("连接 QMP 按键端口超时")??;
        // send-key queues key-up on QEMU's virtual clock. When TCG
        // wakes from WFI that clock may advance past the deadline before
        // the firmware services key-down. Match the host touch clock and
        // hold the input lock until both changes have been acknowledged.
        let press = self
            .until_reset(generation, async {
                timeout_at(deadline, q.key(key, true))
                    .await
                    .context("QMP 按键按下超时")??;
                tokio::time::sleep(Duration::from_millis(ms.into())).await;
                Ok(())
            })
            .await;
        let release = timeout(IO_TIMEOUT, q.key(key, false))
            .await
            .context("QMP 按键松开超时")
            .and_then(|r| r);
        self.finish_input(generation, press, release)?;
        endpoint.release(q);
        Ok(())
    }

    pub(super) async fn touch(
        &self,
        generation: u64,
        stream: &mut Channel,
        start: [u16; 2],
    ) -> Result<()> {
        let mut endpoint = self.input.try_lock().context("设备正在处理另一个触摸")?;
        let screen = self.session.model().screen;
        let deadline = Instant::now() + IO_TIMEOUT;
        let mut monitor = timeout_at(deadline, endpoint.take())
            .await
            .context("连接 QMP 触摸端口超时")??;
        // A dropped client or a missing acknowledgement still needs an up.
        let drag = self
            .until_reset(generation, async {
                timeout_at(deadline, monitor.input(screen, Some(start), Some(true)))
                    .await
                    .context("QMP 按下超时")??;
                loop {
                    send(stream, Ok::<(), OperationError>(())).await?;
                    match receive(stream).await? {
                        Motion::Move(pos) => {
                            timeout(IO_TIMEOUT, monitor.input(screen, Some(pos), None))
                                .await
                                .context("QMP 移动超时")??
                        }
                        Motion::Up => return Ok(()),
                    }
                }
            })
            .await;
        let release = timeout(IO_TIMEOUT, monitor.input(screen, None, Some(false)))
            .await
            .context("QMP 抬起超时")
            .and_then(|r| r);
        self.finish_input(generation, drag, release)?;
        endpoint.release(monitor);
        Ok(())
    }

    pub(super) async fn physical(
        &self,
        generation: u64,
        event: crate::sensors::Physical,
    ) -> Result<Option<crate::RawHardware>> {
        // Read-only sensor polling uses the probe socket so UI status updates
        // never collide with touch, button or crown input.
        if matches!(event, crate::sensors::Physical::Read) {
            return timeout(
                IO_TIMEOUT,
                self.until_reset(generation, async {
                    self.probe
                        .lock()
                        .await
                        .exchange(async |q| event.submit(self.session.model(), q).await)
                        .await
                }),
            )
            .await
            .context("设备传感器请求超时")?;
        }
        let deadline = Instant::now() + IO_TIMEOUT;
        let mut endpoint = timeout_at(deadline, self.input.lock())
            .await
            .map_err(|_| crate::ErrorCode::Busy.with_message("设备正在处理其他输入"))?;
        timeout_at(
            deadline,
            self.until_reset(
                generation,
                endpoint.exchange(async |q| event.submit(self.session.model(), q).await),
            ),
        )
        .await
        .context("设备传感器请求超时")?
    }

    pub(super) async fn peripheral(
        &self,
        generation: u64,
        op: crate::hardware::io::Operation,
    ) -> Result<serde_json::Value> {
        let model = self.session.model();
        timeout(
            IO_TIMEOUT + op.transfer_time(),
            self.until_reset(generation, async {
                self.probe
                    .lock()
                    .await
                    .exchange(async |q| {
                        let devices = self
                            .peripherals
                            .get_or_try_init(|| crate::hardware::Peripherals::discover(model, q))
                            .await?;
                        op.submit(model, devices, q).await
                    })
                    .await
            }),
        )
        .await
        .context("外设请求超时")?
    }
}
