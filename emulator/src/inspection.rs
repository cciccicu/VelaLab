//! Read-only inspection of the current virtual display. No automatic wake,
//! injected application code, guest writes, pause/resume or cached tree.
mod display;
mod memory;
#[cfg(test)]
mod tests;
mod transport;
mod tree;

use crate::{Device, Model, WorkerError, lifecycle, protocol, qmp, screen::Viewer};
use anyhow::{Context, Result, ensure};
use display::{Layout, Locator};
use memory::{Map, Span};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{sync::Mutex, task::spawn_blocking, time::timeout};
use transport::Buffer;
use tree::{Observation, Sample};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetTree {
    pub instance: String,
    pub session: String,
    pub screen: [u16; 2],
    /// Preorder. IDs are unique only within this observation.
    pub nodes: Vec<WidgetNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetNode {
    pub id: u32,
    pub parent: Option<u32>,
    pub kind: String,
    pub text: Option<String>,
    /// Device pixels, [left, top, right, bottom], inclusive, possibly clipped.
    pub bounds: [i32; 4],
    pub visible: Option<bool>,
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

impl Device {
    /// Read the current foreground LVGL page in preorder. Bounds include the
    /// last device pixel and are clipped by viewports. Hidden subtrees are
    /// omitted. A dark panel, an unstable page or invalid data is an error.
    pub async fn inspect(&self) -> Result<WidgetTree> {
        let run = self.active()?;
        let nodes: Vec<WidgetNode> = timeout(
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
            session: run.session,
            screen: self.model.screen,
            nodes,
        })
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
    generation: AtomicU64,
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
            generation: AtomicU64::new(0),
            model: d.model,
            path: d.path.clone(),
            port,
            vnc,
            state: Mutex::default(),
        }
    }

    pub fn on_reset(&self) {
        self.generation.fetch_add(1, Ordering::Release);
    }

    pub async fn inspect(&self, connected: bool) -> Result<Vec<WidgetNode>> {
        let mut state = self.state.try_lock().context("该实例正在读取控件树")?;
        let generation = self.generation.load(Ordering::Acquire);
        let result = timeout(
            sample_timeout(self.model),
            self.sample(&mut state, connected, generation),
        )
        .await;
        // Reset can interrupt a read before it reaches the final panel check.
        ensure!(
            self.generation.load(Ordering::Acquire) == generation,
            WorkerError::changed()
        );
        result.context("控件树观测超时")?
    }

    async fn sample(
        &self,
        state: &mut State,
        connected: bool,
        generation: u64,
    ) -> Result<Vec<WidgetNode>> {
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
                        "活动页面仍为空或正在排版"
                    );
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    check_panel(&mut q, self.model).await?;
                    ensure!(
                        self.generation.load(Ordering::Acquire) == generation,
                        WorkerError::changed()
                    );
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
                    } else if !discovered
                        && (e.is::<memory::MissingPages>() || e.is::<display::DisplayChanged>())
                    {
                        if e.is::<display::DisplayChanged>() {
                            state.hint = None;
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
                return Ok(current.nodes);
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
        anyhow::bail!("控件树持续变化，待页面稳定后再试")
    }
}
