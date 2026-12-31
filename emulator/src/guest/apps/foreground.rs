//! Only for profiles without a named exit service. They can still have
//! local tasks even when the companion cannot launch an application.
//! A failed named request never reaches this module.
use super::super::{GuestLog, GuestLogCursor};
use super::{
    App, AppProgress, AppStep, Client, ErrorCode, LogSource, Op, QuickApp, STOP_WINDOW, Session,
    StopOutcome, pid_for,
};
use anyhow::{Result, bail, ensure};
use std::time::Duration;
use tokio::time::{Instant, sleep};

// The firmware can publish onShow while the start animation is still
// consuming touches. Sample the device clock over a continuous foreground
// interval. Session::swipe takes wall milliseconds, including under -icount.
#[derive(Default)]
struct Presentation {
    shown: Option<(u32, Instant)>,
    sync_after: Option<u32>,
}

impl Presentation {
    fn swipe_ms(&mut self, ready: bool, now: u32) -> Option<u32> {
        // A saved log can still show the parent while a child is already
        // accepting input. Do not arm Back on the pre-flush route.
        if self.sync_after.is_some() || !ready {
            self.shown = None;
            return None;
        }
        let (start, wall) = *self.shown.get_or_insert_with(|| (now, Instant::now()));
        let dt = now.wrapping_sub(start);
        (dt >= 350)
            .then(|| (wall.elapsed().as_millis() * 300 / u128::from(dt)).clamp(250, 1800) as u32)
    }

    // Request once per transition when the firmware buffers its events.
    // A completed request is not evidence of the actual foreground state.
    async fn publish(&mut self, client: &mut Client) -> Result<()> {
        if self
            .sync_after
            .is_some_and(|v| client.virtual_ms.wrapping_sub(v) >= 600)
        {
            client.exchange(Op::SyncLog, 0, &[]).await?;
            self.sync_after = None;
        }
        Ok(())
    }

    fn new(now: u32, buffered: bool) -> Self {
        Self {
            shown: None,
            sync_after: buffered.then_some(now),
        }
    }
}

impl Session {
    pub(super) async fn stop_foreground(
        &self,
        client: Client,
        app: App,
        pid: u32,
        progress: &mut AppProgress,
        buffered: bool,
    ) -> Result<StopOutcome> {
        let boot = client.boot.clone();
        let mut page = Presentation::new(client.virtual_ms, buffered);
        drop(client);
        let mut tracked = QuickApp::new(app, Some(pid));
        let mut wake_available = !progress.wake(self).await?;
        let [w, h] = self.model().screen;
        let mut cursor: Option<GuestLogCursor> = None;
        let mut sent: Option<Vec<String>> = None;
        // A loaded TCG instance can advance only a fraction of a second
        // while preparing the page. Bound waits in wall time regardless.
        let mut deadline = Instant::now() + STOP_WINDOW;
        let mut steps = 0u8;
        loop {
            let mut client = self.guest_until(deadline).await?;
            ensure!(client.boot == boot, crate::OperationError::changed());
            // Poll just this PID during animations. Recheck package uniqueness
            // before a possible Back, or if the original task disappeared.
            if page.shown.is_some()
                || pid_for(&client.task_names(&[pid]).await?, &tracked.package)?.is_none()
            {
                match client.app_pid(&tracked.package).await? {
                    None => return Ok(StopOutcome::Stopped),
                    Some(v) => ensure!(v == pid, "快应用任务已更换，退出操作中止"),
                }
            }
            page.publish(&mut client).await?;
            let now = client.virtual_ms;
            let GuestLog {
                entries,
                gap,
                cursor: next,
                ..
            } = client.log(LogSource::Quickapp, cursor.as_ref()).await?;
            drop(client);
            ensure!(!gap, "退出期间日志不连续，无法确认前台");
            for e in &entries {
                tracked.observe(e);
                // Hide/destroy and the parent's show can share a batch.
                // Start a new presentation interval even in that case.
                if !tracked.ready_for_back() {
                    page.shown = None;
                }
            }
            cursor = Some(next);
            // The first Back must have popped exactly the original top
            // route. A new dialog appearing and closing does not count.
            if let Some(stack) = &sent
                && stack.len() > 1
                && tracked.pages == stack[..stack.len() - 1]
            {
                sent = None;
                wake_available = true;
                deadline = Instant::now() + STOP_WINDOW;
            }
            if sent.is_some()
                && tracked.last_state.as_deref() == Some("background")
                && self.device.probe(&self.active()?).await?.screen_state() != crate::ScreenState::Awake
            {
                bail!("{} 的任务 {pid} 已转入后台且屏幕已休眠，未确认退出", tracked.package);
            }
            let swipe = page.swipe_ms(sent.is_none() && tracked.ready_for_back(), now);
            // A buffered foreground transition can reach the saved log
            // together with the display going to sleep. Allow one wake
            // per page, then require fresh foreground evidence. Never
            // repeat a gesture just because a deadline expired.
            if sent.is_none() && (wake_available || swipe.is_some()) {
                let awake = self.device.probe(&self.active()?).await?.screen_state()
                    == crate::ScreenState::Awake;
                if !awake && wake_available {
                    progress.wake(self).await?;
                    wake_available = false;
                    tracked.last_state = None;
                    tracked.page_shown = None;
                    page = Presentation::new(now, buffered);
                    deadline = Instant::now() + STOP_WINDOW;
                } else if awake && let Some(duration) = swipe {
                    ensure!(steps < 16, "页面层次过深，退出操作中止");
                    // The app can report onShow beneath a system dialog.
                    // The tree reader already ignores empty overlays and icons.
                    ensure!(
                        self.inspect().await?.layer == crate::WidgetLayer::Active,
                        "{} 被上层窗口遮挡，请先处理提示，未发送返回手势",
                        tracked.package
                    );
                    self.swipe([w / 32, h / 2], [w - w / 32 - 1, h / 2], duration)
                        .await?;
                    steps += 1;
                    progress.completed.push(AppStep::Back);
                    sent = Some(tracked.pages.clone());
                    page = Presentation::new(now, buffered);
                    deadline = Instant::now() + Duration::from_secs(15);
                }
            }
            sleep(Duration::from_millis(160)).await;
            if Instant::now() >= deadline {
                let message = if steps == 0 {
                    format!(
                        "未确认 {} 位于前台且页面已显示，未发送返回操作",
                        tracked.package
                    )
                } else {
                    "应用仍在运行，可能拦截了返回操作或没有报告页面变化".to_owned()
                };
                bail!(ErrorCode::Timeout.with_message(format!(
                    "{message}，任务 {pid}，最后状态 {}，页面 {}",
                    tracked.last_state.as_deref().unwrap_or("未知"),
                    tracked.pages.last().map(String::as_str).unwrap_or("未知")
                )));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presentation_needs_continuous_foreground_and_handles_wrap() {
        let mut page = Presentation::default();
        assert_eq!(page.swipe_ms(true, 0), None);
        assert_eq!(page.swipe_ms(false, 600), None);
        assert_eq!(page.swipe_ms(true, u32::MAX - 200), None);
        assert_eq!(page.swipe_ms(true, 100), None);
        assert!(page.swipe_ms(true, 150).is_some());
    }

    #[test]
    fn saved_parent_cannot_arm_back_before_publication() {
        let mut p = Presentation::new(0, true);
        assert_eq!(p.swipe_ms(true, 30), None);
        assert_eq!(p.swipe_ms(true, 407), None);
        p.sync_after = None;
        assert_eq!(p.swipe_ms(true, 660), None);
        assert!(p.swipe_ms(true, 1010).is_some());
    }
}
