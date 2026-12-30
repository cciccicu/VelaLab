//! Guest manifests describe local programs. The scheduler owns liveness.
//! Last observed lifecycle and routes are optional log data.
use super::{Client, GuestLog, GuestLogCursor, Op, Session};
use crate::console::navigation::{PageEvent, page_event, transition};
use crate::{App, ErrorCode, LogEntry, LogSource};
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use std::time::Duration;
use tokio::time::{Instant, sleep};

use crate::overview::observe;
use std::collections::BTreeMap;

const PRESENTATION: Duration = Duration::from_secs(12);

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct QuickApps {
    pub apps: Vec<QuickApp>,
    pub issues: BTreeMap<String, crate::OperationError>,
}

#[derive(Default, Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct QuickApp {
    pub package: String,
    pub name: Option<String>,
    /// Version from the program manifest on the device.
    pub program_version: Option<i64>,
    /// Version listed by the companion, independently of the program manifest.
    pub registered_version: Option<i64>,
    pub registered: Option<bool>,
    pub program_present: Option<bool>,
    pub running: Option<bool>,
    /// Full cmdline match, including when the firmware suppresses INFO logs.
    pub pid: Option<u32>,
    pub last_state: Option<String>,
    pub last_transition: Option<String>,
    /// Observed stack only. Missing events (e.g. rotation) can omit a parent.
    pub pages: Vec<String>,
    /// The last show/hide event for this PID and the top route. Not proof
    /// that the panel is on, nor that the first frame has been presented.
    pub page_shown: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum StopOutcome {
    Stopped,
    AlreadyStopped,
}

/// Steps confirmed before a stop or restart failed, in execution order.
#[derive(Debug, Serialize)]
pub struct AppActionError {
    pub completed: Vec<AppStep>,
    pub cause: crate::OperationError,
}

impl std::error::Error for AppActionError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AppStep {
    Wake,
    Back,
    AlreadyStopped,
    Stopped,
    LaunchQueued,
}

impl std::fmt::Display for AppActionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, step) in self.completed.iter().enumerate() {
            if i > 0 {
                f.write_str("，")?;
            }
            f.write_str(match step {
                AppStep::Wake => "已唤醒屏幕",
                AppStep::Back => "已发送返回手势",
                AppStep::AlreadyStopped => "应用原本未运行",
                AppStep::Stopped => "已确认原任务退出",
                AppStep::LaunchQueued => "启动请求已入队",
            })?;
        }
        if !self.completed.is_empty() {
            f.write_str("，")?;
        }
        self.cause.fmt(f)
    }
}

#[derive(Default)]
struct AppProgress {
    completed: Vec<AppStep>,
}

impl AppProgress {
    async fn wake(&mut self, session: &Session) -> Result<bool> {
        let sent = session.wake().await?.sent();
        if sent {
            self.completed.push(AppStep::Wake);
        }
        Ok(sent)
    }

    fn finish<T>(self, result: Result<T>) -> Result<T, AppActionError> {
        result.map_err(|error| AppActionError {
            completed: self.completed,
            cause: crate::OperationError::classify(&error),
        })
    }
}

fn pid_for(tasks: &[(u32, String)], package: &str) -> Result<Option<u32>> {
    let mut matches = tasks
        .iter()
        .filter(|(_, cmd)| cmd == package)
        .map(|(pid, _)| *pid);
    let pid = matches.next();
    ensure!(
        matches.next().is_none(),
        "多个任务同名 {package}，无法安全区分"
    );
    Ok(pid)
}

impl Client {
    pub(super) async fn app_pid(&mut self, package: &str) -> Result<Option<u32>> {
        pid_for(&self.processes().await?, package)
    }
}

impl QuickApp {
    fn ready_for_back(&self) -> bool {
        self.pid.is_some()
            && self.last_state.as_deref() == Some("foreground")
            && self.page_shown == Some(true)
    }

    fn new(app: App, pid: Option<u32>) -> Self {
        Self {
            package: app.package,
            name: Some(app.name),
            pid,
            running: Some(pid.is_some()),
            ..Self::default()
        }
    }

    fn observe(&mut self, entry: &LogEntry) {
        if let Some((package, state)) = transition(entry)
            && package == self.package
        {
            if matches!(state, "launching" | "stopped") {
                self.pages.clear();
                self.page_shown = None;
            } else if self.pages.is_empty() && state != "foreground" {
                // A previous unnamed page cannot vouch for a later foreground.
                self.page_shown = None;
            }
            self.last_state = Some(state.to_owned());
            self.last_transition = Some(entry.time.clone());
        }
        if self.pid.is_none() || u32::try_from(entry.task).ok() != self.pid {
            return;
        }
        match page_event(entry) {
            Some(PageEvent::Created(page)) => {
                self.pages.push(page.to_owned());
                self.page_shown = None;
            }
            Some(PageEvent::Destroyed(page)) if self.pages.last().is_some_and(|p| p == page) => {
                self.pages.pop();
                self.page_shown = None;
            }
            // A busy ring can lose "new Page" while retaining both the
            // package transition and this PID's page lifecycle event.
            // Leave the route unknown. A second Back still needs proof
            // of a pop from a known stack of at least two routes.
            Some(PageEvent::Visibility(None, shown))
                if self.pages.is_empty() && self.last_state.as_deref() == Some("foreground") =>
            {
                self.page_shown = Some(shown);
            }
            Some(PageEvent::Destroyed(_)) if self.pages.is_empty() => self.page_shown = None,
            Some(PageEvent::Visibility(page, shown))
                if self
                    .pages
                    .last()
                    .is_some_and(|p| page.is_none_or(|name| name == p)) =>
            {
                self.page_shown = Some(shown);
            }
            _ => (),
        }
    }
}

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
    // Coordinate writers across CLI, MCP and Desktop, scoped to this run
    // and package. The firmware can still start tasks independently.
    pub(crate) fn lock_app(&self, package: &str) -> Result<std::fs::File> {
        use sha2::{Digest, Sha256};
        self.active()?;
        let key = hex::encode(Sha256::digest(package.as_bytes()));
        let file = self.run_lock_file(&format!("app-{key}.lock"))?;
        match file.try_lock() {
            Ok(()) => (),
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err(crate::ErrorCode::Busy
                    .with_message(format!("快应用 {package} 正在执行另一项操作"))
                    .into());
            }
            Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
        }
        Ok(file)
    }

    /// Join companion registration, on-device programs and live evidence by package.
    /// A missing observation is unknown, never an empty inventory or a stopped app.
    pub async fn quickapps(&self, package: Option<&str>) -> Result<QuickApps> {
        let mut issues = BTreeMap::new();
        let mut apps = BTreeMap::new();
        let registered = observe(&mut issues, "registration", self.registered_apps().await);
        if let Some(list) = &registered {
            for a in list
                .iter()
                .filter(|a| package.is_none_or(|p| p == a.package))
            {
                apps.insert(
                    a.package.clone(),
                    QuickApp {
                        package: a.package.clone(),
                        name: Some(a.name.clone()),
                        registered_version: Some(a.version),
                        registered: Some(true),
                        ..Default::default()
                    },
                );
            }
        }
        if let Some(mut client) = observe(&mut issues, "guest", self.guest().await) {
            // An explicit package is also a scheduler lookup. The manifest and
            // companion may both be unavailable while its task is running.
            if let Some(package) = package {
                apps.entry(package.to_owned()).or_insert_with(|| QuickApp {
                    package: package.to_owned(),
                    ..Default::default()
                });
            }
            if let Some((programs, failures)) =
                observe(&mut issues, "programs", client.app_manifests(package).await)
            {
                for a in programs {
                    let row = apps.entry(a.package.clone()).or_default();
                    row.package = a.package;
                    row.name = Some(a.name);
                    row.program_version = Some(a.version);
                    row.program_present = Some(true);
                }
                if failures.is_empty() {
                    for row in apps.values_mut() {
                        row.program_present.get_or_insert(false);
                    }
                } else {
                    issues.insert(
                        "programs".into(),
                        ErrorCode::GuestProtocol.with_message(failures.join("、")),
                    );
                }
            }
            if let Some(tasks) = observe(&mut issues, "tasks", client.processes().await) {
                for row in apps.values_mut() {
                    if let Some(pid) =
                        observe(&mut issues, &row.package, pid_for(&tasks, &row.package))
                    {
                        row.pid = pid;
                        row.running = Some(pid.is_some());
                    }
                }
            }
            if let Some(package) = package
                && apps.get(package).is_some_and(|row| {
                    row.registered != Some(true)
                        && row.program_present != Some(true)
                        && row.pid.is_none()
                })
            {
                apps.remove(package);
            }
            if !apps.is_empty()
                && let Some(batch) = observe(
                    &mut issues,
                    "logs",
                    client.log(LogSource::Quickapp, None).await,
                )
            {
                for entry in &batch.entries {
                    for row in apps.values_mut() {
                        row.observe(entry);
                    }
                }
            }
        }
        if registered.is_some() {
            for row in apps.values_mut() {
                row.registered.get_or_insert(false);
            }
        }
        self.active()?;
        Ok(QuickApps {
            apps: apps.into_values().collect(),
            issues,
        })
    }

    /// A quick app is a thread inside miwear. Never signal the process.
    /// May wake the screen before foreground evidence is available.
    /// Dispatch normal Back only while the named task is observed in front.
    /// A second Back needs positive proof that the first popped a route.
    pub async fn stop_app(&self, package: &str) -> Result<StopOutcome, AppActionError> {
        let mut progress = AppProgress::default();
        let result = async {
            let _guard = self.lock_app(package)?;
            let mut client = self.guest_until(Instant::now() + PRESENTATION).await?;
            let (_, app) = client.installed_app(package).await?;
            self.stop_app_in(client, app, &mut progress).await
        }
        .await;
        progress.finish(result)
    }

    async fn stop_app_in(
        &self,
        mut client: Client,
        app: App,
        progress: &mut AppProgress,
    ) -> Result<StopOutcome> {
        let Some(pid) = client.app_pid(&app.package).await? else {
            return Ok(StopOutcome::AlreadyStopped);
        };
        let boot = client.boot.clone();
        let buffered = self
            .device
            .guest_profile()?
            .log
            .reader
            .sync_entry()
            .is_some();
        let mut page = Presentation::new(client.virtual_ms, buffered);
        drop(client);
        let mut tracked = QuickApp::new(app, Some(pid));
        let mut wake_available = !progress.wake(self).await?;
        let [w, h] = self.model().screen;
        let mut cursor: Option<GuestLogCursor> = None;
        let mut sent: Option<Vec<String>> = None;
        // A loaded TCG instance can advance only a fraction of a second
        // while preparing the page. Bound waits in wall time regardless.
        let mut deadline = Instant::now() + PRESENTATION;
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
                deadline = Instant::now() + PRESENTATION;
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
                    deadline = Instant::now() + PRESENTATION;
                } else if awake && let Some(duration) = swipe {
                    ensure!(steps < 16, "页面层次过深，退出操作中止");
                    self.swipe([w / 32, h / 2], [w - w / 32 - 1, h / 2], duration)
                        .await?;
                    steps += 1;
                    progress.completed.push(AppStep::Back);
                    sent = Some(tracked.pages.clone());
                    page = Presentation::new(now, buffered);
                    deadline = Instant::now() + Duration::from_secs(15);
                }
            }
            if Instant::now() >= deadline {
                let message = if steps == 0 {
                    format!(
                        "未确认 {} 位于前台且页面已显示，未发送返回操作",
                        tracked.package
                    )
                } else {
                    "应用仍在运行，可能拦截了返回操作或没有报告页面变化".to_owned()
                };
                bail!(ErrorCode::Timeout.with_message(message));
            }
            sleep(Duration::from_millis(160)).await;
        }
    }

    /// Explicit, once-per-boot INFO request. False means the profile has
    /// no log-level control. The device retains later manual changes.
    pub async fn enable_app_events(&self) -> Result<bool> {
        self.active()?;
        if self.device.guest_profile()?.log.enable_info.is_none() {
            return Ok(false);
        }
        ensure!(
            self.device
                .guest_settings()?
                .is_some_and(|s| s.setup.is_some()),
            "调整系统日志需要先授权 Guest Tools 开发初始化"
        );
        self.guest().await?.exchange(Op::AppEvents, 0, &[]).await?;
        Ok(true)
    }

    /// Launch once through the companion, then wait for positive scheduler
    /// evidence. A queued radio operation alone is not a start confirmation.
    /// May wake the screen. A missing page selects the default launch page.
    pub async fn restart_app(
        &self,
        package: &str,
        page: Option<&str>,
    ) -> Result<u32, AppActionError> {
        let mut progress = AppProgress::default();
        let result: Result<u32> = async {
            let _guard = self.lock_app(package)?;
            // Restart needs the phone. Check that it can launch the app before
            // closing a running task, especially when AstroBox owns the link.
            self.check_launch_support()?;
            let app = self
                .registered_apps()
                .await?
                .into_iter()
                .find(|a| a.package == package)
                .with_context(|| format!("伴侣未列出快应用 {package}"))?;
            let stopped = self
                .stop_app_in(
                    self.guest_until(Instant::now() + PRESENTATION).await?,
                    app,
                    &mut progress,
                )
                .await?;
            progress.completed.push(match stopped {
                StopOutcome::Stopped => AppStep::Stopped,
                StopOutcome::AlreadyStopped => AppStep::AlreadyStopped,
            });
            // Waking with Home *after* an app task appears races the display
            // transition. An already awake watch interprets that as Exit.
            progress.wake(self).await?;
            self.launch_in(package, page).await?;
            progress.completed.push(AppStep::LaunchQueued);
            let deadline = Instant::now() + Duration::from_secs(8);
            loop {
                self.active()?;
                if let Some(pid) = self.guest_until(deadline).await?.app_pid(package).await? {
                    return Ok(pid);
                }
                ensure!(
                    Instant::now() < deadline,
                    ErrorCode::Timeout.with_message(format!("8 秒内未观察到 {package} 的新任务"))
                );
                sleep(Duration::from_millis(160)).await;
            }
        }
        .await;
        progress.finish(result)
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

    #[test]
    fn match_full_names_only() -> Result<()> {
        let tasks = vec![
            (12, "org.test.tool.one".into()),
            (13, "org.test.tool.two".into()),
        ];
        assert_eq!(pid_for(&tasks, "org.test.tool")?, None);
        assert_eq!(pid_for(&tasks, "org.test.tool.two")?, Some(13));
        Ok(())
    }
    #[test]
    fn page_navigator_requires_the_visible_parent() -> Result<()> {
        let mut app = QuickApp::new(
            App {
                package: "demo".into(),
                name: "Demo".into(),
                version: 1,
            },
            Some(12),
        );
        let mut observe = |event: &str, name: &str| -> Result<bool> {
            let line = format!(
                "[12/28 19:45:22] [12] [INFO] [ap] [AIOTJS] [event:173] {event} page_info:name:pages/{name},component:{name},path:/pages/{name}\n"
            );
            let entries = crate::console::parse(line.as_bytes(), LogSource::Quickapp, 1, false)?;
            app.observe(&entries[0]);
            Ok(app.page_shown == Some(true))
        };
        assert!(!observe("new page, new vm", "main")?);
        assert!(!observe("new page, new vm", "detail")?);
        assert!(!observe("Page hide", "detail")?);
        assert!(!observe("Page show", "main")?);
        assert!(!observe("Page destroy", "detail")?);
        assert!(!observe("Page show", "detail")?);
        assert!(observe("Page show", "main")?);
        assert_eq!(app.pages, ["pages/main"]);
        Ok(())
    }

    #[test]
    fn missing_create_requires_a_foreground_page_event_for_the_live_pid() -> Result<()> {
        let mut app = QuickApp::new(
            App {
                package: "demo.pad".into(),
                name: "sample".into(),
                version: 1,
            },
            Some(139),
        );
        let shown = "===Info:=== lifecycle hook function onShow executed!";
        let active = "===Info:=== app's lifecycle hook function onShow executed!";
        let front = "demo.pad: [toFG]-->[forground]";
        let back = "demo.pad: [forground]-->[background]";
        for (pid, tag, event, ready) in [
            (139, "quickapp", shown, false),
            (27, "qapp", front, false),
            (139, "quickapp", active, false),
            (138, "quickapp", shown, false),
            (139, "quickapp", shown, true),
            (27, "qapp", back, false),
            (27, "qapp", front, false),
        ] {
            let entry = format!("[12/28 21:39:58] [{pid}] [INFO] [ap] [{tag}] {event}");
            app.observe(
                &crate::console::parse(entry.as_bytes(), LogSource::Quickapp, 1, false)?[0],
            );
            assert_eq!(app.ready_for_back(), ready);
            assert!(app.pages.is_empty());
        }
        Ok(())
    }

    #[test]
    fn routes_are_scoped_to_the_observed_task() -> Result<()> {
        let data=b"[12/28 10:21:34] [40] [INFO] [ap] [qapp] quickapp_state_trans: demo.pad: [toFG]-->[forground]
[12/28 10:21:34] [99] [INFO] [ap] [quickapp] new Page pages/first
[12/28 10:21:34] [88] [INFO] [ap] [quickapp] new Page pages/wrong
[12/28 10:21:34] [99] [INFO] [ap] [quickapp] new Page pages/next
[12/28 10:21:34] [99] [INFO] [ap] [quickapp] page pages/next's onDestroyed is called";
        let mut app = QuickApp::new(
            App {
                package: "demo.pad".into(),
                name: "sample".into(),
                version: 1,
            },
            Some(99),
        );
        for e in crate::console::parse(data, LogSource::Quickapp, 100, false)? {
            app.observe(&e);
        }
        assert_eq!(app.last_state.as_deref(), Some("foreground"));
        assert_eq!(app.pages, ["pages/first"]);
        assert!(!app.ready_for_back());
        for (event, expected) in [
            ("app's lifecycle hook function onShow executed!", None),
            ("lifecycle hook function onShow executed!", Some(true)),
            ("lifecycle hook function onHide executed!", Some(false)),
        ] {
            let line = format!("[12/28 10:21:35] [99] [ap] [quickapp] ===Info:=== {event}");
            app.observe(&crate::console::parse(line.as_bytes(), LogSource::Quickapp, 1, false)?[0]);
            assert_eq!(app.page_shown, expected);
            assert_eq!(app.ready_for_back(), expected == Some(true));
        }
        let data=b"[12/28 19:49:15] [52] [INFO] [ap] [qapp] quickapp_state_trans: demo.pad: [forground]-->[background],0x3d18e200";
        app.observe(&crate::console::parse(data, LogSource::Quickapp, 1, false)?[0]);
        assert_eq!(app.last_state.as_deref(), Some("background"));
        let data = b"[12/28 19:54:07.770774] [68] [ap] [qapp] demo.pad: [toFG]-->[forground]\n[12/28 19:54:07.770911] [68] [ap] [qapp] state_error: [demo.pad]: [forground]-->[stopped]";
        for entry in &crate::console::parse(data, LogSource::Quickapp, 2, false)? {
            app.observe(entry);
        }
        assert_eq!(app.last_state.as_deref(), Some("foreground"));
        Ok(())
    }
}
