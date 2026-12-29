//! Read-only inspection of the current virtual display. No automatic wake,
//! injected application code, guest writes, pause/resume or cached tree.
mod display;
mod memory;
#[cfg(test)]
mod tests;
mod transport;
mod tree;

use crate::{Device, Model, WorkerCode, WorkerError, lifecycle, protocol, qmp, screen::Viewer};
use anyhow::{Context, Result, ensure};
use display::{Layout, Locator};
use memory::{Map, Span};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::{sync::Mutex, task::spawn_blocking, time::timeout};
use transport::Buffer;
use tree::{Observation, Sample};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetTree {
    pub instance: String,
    pub session: String,
    pub screen: [u16; 2],
    pub layer: WidgetLayer,
    /// Content token for the full, unfiltered sample within this session.
    pub revision: String,
    /// Preorder. IDs are unique only within this observation.
    pub nodes: Vec<WidgetNode>,
}

impl WidgetTree {
    /// Keep the overlapping rectangles from a screenshot pixel in tree order.
    /// The revision still describes the entire page. Occlusion, shape masks,
    /// custom hit tests and event handlers are outside this geometric query.
    pub fn retain_at(&mut self, [x, y]: [u16; 2]) -> Result<()> {
        ensure!(x < self.screen[0] && y < self.screen[1], "坐标超出屏幕范围");
        let (x, y) = (i32::from(x), i32::from(y));
        self.nodes.retain(|node| {
            let [left, top, right, bottom] = node.bounds;
            node.visible != Some(false)
                && (left..=right).contains(&x)
                && (top..=bottom).contains(&y)
        });
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WidgetLayer {
    Active,
    Top,
    System,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Page {
    pub layer: WidgetLayer,
    pub nodes: Vec<WidgetNode>,
}

/// Set bits shared by the observed LVGL 8 and 9 layouts. Clickable is
/// a local flag, not proof of a reachable hit target or event handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum WidgetProperty {
    Clickable,
    ClickFocusable,
    Checkable,
    Scrollable,
    PressLock,
    EventBubble,
    GestureBubble,
    AdvancedHitTest,
    Floating,
    OverflowVisible,
    Checked,
    Focused,
    FocusKey,
    Edited,
    Hovered,
    Pressed,
    Scrolled,
    Disabled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetNode {
    pub id: u32,
    pub parent: Option<u32>,
    pub kind: String,
    pub text: Option<String>,
    /// Device pixels, [left, top, right, bottom], inclusive, possibly clipped.
    pub bounds: [i32; 4],
    /// Set only for objects clipped by a viewport.
    pub unclipped_bounds: Option<[i32; 4]>,
    pub properties: Vec<WidgetProperty>,
    pub visible: Option<bool>,
}

impl Page {
    fn revision(&self, session: &str) -> Result<String> {
        let mut digest = Sha256::new();
        serde_json::to_writer(&mut digest, &(session, self))?;
        Ok(format!("{:x}", digest.finalize()))
    }
}

// A page change may require a fresh walk of both XRING DDR banks.
// On Windows each 1 MiB pmemsave block goes through a temporary file.
// Keep the client's deadline just outside the worker's bounded read.
pub(super) fn sample_timeout(model: &Model) -> Duration {
    Duration::from_secs(if cfg!(windows) && model.is_xring() {
        24
    } else {
        8
    })
}

// The display is valid, but the transition has not produced a stable page.
// Only an explicit wait may keep observing this condition.
fn pending(message: &str) -> WorkerError {
    WorkerError {
        code: WorkerCode::WidgetPending,
        message: message.into(),
    }
}

impl Device {
    /// Read the current foreground LVGL page in preorder. Bounds include the
    /// last device pixel and are clipped by viewports. Hidden subtrees are
    /// omitted. A dark panel, an unstable page or invalid data is an error.
    pub async fn inspect(&self) -> Result<WidgetTree> {
        let run = self.active()?;
        let page: Page = timeout(
            sample_timeout(self.model) + Duration::from_secs(2),
            protocol::request(&run, protocol::Request::Inspect),
        )
        .await
        .with_context(|| format!("{} 等待控件树超时", self.name))?
        .with_context(|| format!("{} 读取控件树失败", self.name))?;
        let after = self.active()?;
        ensure!(
            run.session == after.session && run.pid == after.pid,
            WorkerError::changed()
        );
        Ok(WidgetTree {
            instance: self.name.clone(),
            revision: page.revision(&run.session)?,
            session: run.session,
            screen: self.model.screen,
            layer: page.layer,
            nodes: page.nodes,
        })
    }

    /// Wait for the next matching stable sample. The caller can use a
    /// deadline or cancel the future. Layout in progress is not a match.
    /// Panel-off, session changes, read and transport errors propagate.
    pub async fn wait_for_widgets(
        &self,
        text: Option<&str>,
        after: Option<&str>,
    ) -> Result<WidgetTree> {
        let session = self.active()?.session;
        loop {
            match self.inspect().await {
                Ok(tree) => {
                    ensure!(tree.session == session, WorkerError::changed());
                    if after != Some(&tree.revision)
                        && text.is_none_or(|s| {
                            tree.nodes
                                .iter()
                                .any(|n| n.text.as_ref().is_some_and(|t| t.contains(s)))
                        })
                    {
                        return Ok(tree);
                    }
                }
                Err(e)
                    if e.downcast_ref::<WorkerError>()
                        .is_some_and(|w| w.code == WorkerCode::WidgetPending) =>
                {
                    ensure!(self.active()?.session == session, WorkerError::changed());
                }
                Err(e) => return Err(e),
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    }
}

#[derive(Default)]
struct State {
    generation: u64,
    seen_page: bool,
    before_display: Option<String>,
    connection: Option<qmp::Endpoint>,
    map: Option<Arc<Map>>,
    hint: Option<Hint>,
    #[cfg(target_os = "linux")]
    buffer: Option<Buffer>,
}

/// Addresses from the last agreed walk, plus a bounded set of other pages
/// used by this display. Repeated navigation often reuses the same heap
/// regions. A stationary page pays only for its exact working set.
struct Hint {
    locator: Locator,
    current: Vec<Span>,
    nearby: Vec<Span>,
}

impl Hint {
    fn learned(map: &Map, sample: &Sample, previous: Option<Self>) -> Self {
        let mut nearby = previous
            .filter(|h| h.locator == sample.locator)
            .map(|h| h.nearby)
            .unwrap_or_default();
        nearby.extend_from_slice(&sample.ranges);
        map.coalesce(&mut nearby);
        // Reserve half a scatter request for new allocations. Large trees
        // still use the full current plan, but never grow the history.
        if nearby.len() > transport::MAX_SPANS / 2
            || nearby.iter().map(Span::len).sum::<usize>() > transport::CHUNK / 2
        {
            nearby.clear();
        }
        Self {
            locator: sample.locator,
            current: sample.ranges.clone(),
            nearby,
        }
    }
}

pub(crate) struct Inspector {
    model: &'static Model,
    path: PathBuf,
    port: u16,
    vnc: u16,
    state: Mutex<State>,
}

async fn check_panel(q: &mut qmp::Socket, model: &Model) -> Result<crate::Probe> {
    let p = q.probe(model).await?;
    ensure!(p.qmp == "running", "QEMU 当前状态为 {}", p.qmp);
    ensure!(p.last_frame.is_some(), "固件尚未输出首帧");
    ensure!(p.panel_visible, "屏幕未点亮，请先唤醒后再观察");
    ensure!(
        !p.xring.as_ref().is_some_and(|d| d.panel_idle),
        "息屏表盘不提供活动控件树，请先唤醒后再观察"
    );
    Ok(p)
}

impl Inspector {
    pub fn new(d: &Device, port: u16, vnc: u16) -> Self {
        Self {
            model: d.model,
            path: d.path.clone(),
            port,
            vnc,
            state: Mutex::default(),
        }
    }

    pub async fn inspect(&self, connected: bool, generation: u64) -> Result<Page> {
        // A caller's wait deadline can expire mid-sample. Let the worker
        // finish using its QMP connection and shared buffer before taking
        // the next sample. Keep the queue inside the client's 2 s margin.
        let mut state = timeout(Duration::from_millis(750), self.state.lock())
            .await
            .map_err(|_| WorkerError {
                code: protocol::WorkerCode::Busy,
                message: "该实例正在读取控件树".into(),
            })?;
        timeout(
            sample_timeout(self.model),
            self.sample(&mut state, connected, generation),
        )
        .await
        .context("控件树观测超时")?
    }

    async fn sample(&self, state: &mut State, connected: bool, generation: u64) -> Result<Page> {
        let endpoint = state
            .connection
            .get_or_insert_with(|| qmp::Endpoint::new(self.port));
        let mut q = endpoint.take().await?;
        let panel = check_panel(&mut q, self.model).await?;
        // A firmware-initiated reset can leave the old PSRAM intact across
        // the next boot logo without changing the worker's session ID.
        if state.generation != generation {
            state.hint = None;
            state.seen_page = false;
            state.before_display = None;
            ensure!(
                panel.bt_page_scan || connected,
                "固件复位后仍在启动，暂不能确认活动页面"
            );
            state.generation = generation;
        }
        let model = self.model;
        // LVGL can construct a dial before the panel has replaced its logo.
        // Check the worker's live display on the first read of each boot,
        // including clients that did not wait for startup. No wake
        // or per-sample video subscription is involved.
        let first_page = (cfg!(target_os = "linux") || model.is_xring()) && !state.seen_page;
        if first_page {
            // The first interactive tree may exist in RAM before its
            // first transfer. An LCD timestamp observed before the driver
            // existed cannot describe that page, even after radio startup.
            ensure!(
                state.before_display != panel.last_frame,
                "正在等待界面注册后的 LCD 送帧"
            );
            let mut viewer = Viewer::open(self.vnc, model, true).await?;
            ensure!(
                !lifecycle::boot_image(&viewer.next().await?, model.splash_crc),
                "屏幕仍在显示开机画面"
            );
        }
        let layout = Layout::of(model);
        if state.map.is_none() {
            let path = self.path.join("vela_ap.bin");
            state.map = Some(Arc::new(
                spawn_blocking(move || Map::load(model, &path))
                    .await?
                    .context("读取 AP 地址映射失败")?,
            ));
        }
        let map = state.map.as_ref().context("AP 地址映射不可用")?;
        #[cfg(target_os = "linux")]
        let buffer = {
            if state.buffer.is_none() {
                state.buffer = Some(Buffer::new(&self.path)?);
            }
            state.buffer.as_ref().context("匿名内存不可用")?
        };
        #[cfg(not(target_os = "linux"))]
        let buffer = Buffer::new(&self.path)?;

        // Each complete walk is a fresh acquisition. Widen on real,
        // in-bank pointer misses only. Allow one display rediscovery,
        // then a bounded set of moves during validation of that display.
        let mut last: Option<Sample> = None;
        let mut plan = state.hint.as_ref().map(|h| (h.locator, h.current.clone()));
        let mut discovered = false;
        let mut expansions = 0;
        let mut walks = 0;
        let mut building_since = None;
        while walks < 4 {
            let (locator, mut ranges) = match plan.take() {
                Some((loc, ranges)) => (Some(loc), ranges),
                None => {
                    discovered = true;
                    expansions = 0;
                    (None, map.full())
                }
            };
            let snapshot = buffer.snapshot(&mut q, map.clone(), &ranges).await?;
            let current =
                spawn_blocking(move || Observation::read(snapshot, layout, locator)).await?;
            let current = match current {
                Ok(Observation::NoDisplay) => {
                    if first_page {
                        state.before_display = panel.last_frame;
                    }
                    anyhow::bail!("尚未找到匹配的显示驱动，可能仍在启动或固件布局不匹配");
                }
                Ok(Observation::Complete(sample)) => sample,
                Ok(Observation::Building(loc, pages)) => {
                    // Wait for a page, not for a broken edge to fix itself.
                    // Even two identical empty hierarchies can sit between
                    // unblank and the first application draw.
                    let since = building_since.get_or_insert_with(tokio::time::Instant::now);
                    ensure!(
                        since.elapsed() < Duration::from_millis(1500),
                        pending("活动页面仍为空或正在排版")
                    );
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    check_panel(&mut q, self.model).await?;
                    plan = Some((loc, if locator.is_some() { ranges } else { pages }));
                    last = None;
                    continue;
                }
                Err(e) => {
                    if let Some(miss) = e.downcast_ref::<memory::MissingPages>()
                        && let Some(loc) = locator
                        && expansions < 8
                    {
                        if expansions == 0
                            && let Some(h) = &state.hint
                            && h.locator == loc
                        {
                            ranges.extend_from_slice(&h.nearby);
                            map.coalesce(&mut ranges);
                        }
                        if !miss.covered_by(&ranges) {
                            map.expand(&mut ranges, miss)?;
                        }
                        expansions += 1;
                        plan = Some((loc, ranges));
                    } else if locator.is_some()
                        && (e.is::<memory::MissingPages>() || e.is::<display::DisplayChanged>())
                    {
                        // Valid addresses moved out of the sparse snapshot, or
                        // its display was replaced. Rediscover once. A second
                        // move is a transition, never widen to an invalid bank.
                        state.hint = None;
                        if discovered {
                            return Err(e.context(pending("控件树观测范围仍在变化")));
                        }
                    } else {
                        return Err(e.context("读取活动页面时数据不一致"));
                    }
                    last = None;
                    continue;
                }
            };
            walks += 1;
            if last.as_ref().is_some_and(|s| s.agrees(&current)) {
                check_panel(&mut q, self.model).await?;
                state.seen_page = true;
                state.before_display = None;
                state.hint = Some(Hint::learned(map, &current, state.hint.take()));
                endpoint.release(q);
                return Ok(Page {
                    layer: current.layer,
                    nodes: current.nodes,
                });
            }
            // Don't discard the additional ranges between two walks
            // of a page that is still being laid out. A full discovery
            // always narrows to the pages the walk actually touched.
            let next = if locator.is_some() && expansions > 0 {
                ranges
            } else {
                current.ranges.clone()
            };
            plan = Some((current.locator, next));
            last = Some(current);
        }
        Err(pending("控件树持续变化，待页面稳定后再试").into())
    }
}
