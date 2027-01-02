// SPDX-License-Identifier: AGPL-3.0-only
// Emulator integration based on AstroBox-NG-Module-Bluetooth/examples/emulator.rs.
// One virtual HCI host per running emulator. No desktop or physical adapters.
include!(concat!(env!("OUT_DIR"), "/bluetooth.rs"));

mod apps;
tokio::task_local! {
    pub static TRANSFER: std::sync::Arc<dyn Fn(u8) + Send + Sync>;
}

// Capture the request before crossing into AstroBox's ECS runtime.
fn transfer_reporter() -> impl Fn(f32) + Send + Sync + 'static {
    use std::sync::atomic::{AtomicU8, Ordering};
    let sink = TRANSFER.try_with(Clone::clone).ok();
    let last = AtomicU8::new(0);
    move |fraction| {
        let percent = (fraction.clamp(0., 1.) * 100.) as u8;
        if percent > last.fetch_max(percent, Ordering::Relaxed) {
            if let Some(report) = &sink {
                report(percent);
            }
            if percent % 10 == 0 {
                log::info!(target: "emubt", "资源传输 {percent}%");
            }
        }
    }
}
mod astrobox;
mod clock;
mod operation;
pub mod phone;
pub use clock::host_zone;
pub use operation::{App, Operation, Outcome};
pub mod interconnect;
mod modules;
mod receipt;
mod watchfaces;
pub use modules::{CanopusInfo, Deployment, Module, ModuleAck, ModuleError, ModuleFailure};
use receipt::Progress;
pub use receipt::ReadbackFailure;
pub use watchfaces::Watchface;

use anyhow::{Context, Result, anyhow, bail, ensure};
use corelib::{
    device::{
        self, DeviceKind,
        xiaomi::{
            SendError,
            components::{install::InstallSystem, resource::ResourceSystem},
            packet::{dispatcher, mass::MassDataType},
            r#type::ConnectType,
        },
    },
    ecs,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use session::Session;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{
    sync::{Mutex, watch},
    time::timeout,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// The external client owns the virtual radio. Its connection is not observable here.
    #[serde(rename = "astrobox")]
    AstroBox,
    Disconnected,
    Connecting,
    Connected,
    Lost,
}

#[derive(Debug)]
pub struct CompanionDisconnected(&'static str);

impl std::fmt::Display for CompanionDisconnected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for CompanionDisconnected {}

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(90);

fn development_key(dir: &Path) -> Result<String> {
    let data: Value = serde_json::from_slice(&fs::read(dir.join("companion.json"))?)?;
    Ok(data["authkey"]
        .as_str()
        .context("Missing development pair")?
        .to_owned())
}

async fn connect(
    session: Arc<Session>,
    addr: &str,
    dir: &Path,
    state: watch::Sender<State>,
    phone: phone::Inbox,
) -> Result<()> {
    let id = codec::parse_bdaddr(addr).context("Invalid emulator Bluetooth address")?;
    let key = development_key(dir)?;
    let radio = session.clone();
    tokio::task::spawn_blocking(move || {
        radio.add_device(id);
        // Mi Wear SPP is channel 5. A watch may advertise an unrelated
        // serial service first (e.g. REDMI Watch 6 returns [6, 5]).
        radio.connect(id, &[5], false)
    })
    .await?
    .map_err(|e| anyhow!("SPP: {e}"))?;
    let handle = tokio::runtime::Handle::current();
    let target = addr.to_owned();
    session.set_data_callback(Some(Arc::new(move |msg| match msg {
        Ok(data) => dispatcher::on_packet(handle.clone(), target.clone(), data),
        Err(e) => {
            state.send_modify(|state| {
                phone.disconnected();
                *state = State::Lost;
            });
            log::warn!(target: "emubt", "HCI: {e}");
        }
    })));
    let name = session
        .status()
        .devices
        .into_iter()
        .find(|d| d.addr == addr)
        .context("Device absent from virtual radio")?
        .name;
    device::create_device(
        tokio::runtime::Handle::current(),
        DeviceKind::Xiaomi,
        name,
        addr.to_owned(),
        key,
        2,
        ConnectType::SPP,
        Some(6),
        session.max_send_len(),
        None,
        false,
        move |packets| {
            let link = session.clone();
            async move {
                tokio::task::spawn_blocking(move || packets.iter().try_for_each(|p| link.send(p)))
                    .await
                    .map_err(|e| SendError::Io(e.to_string()))?
                    .map_err(SendError::Io)
            }
        },
    )
    .await?;
    Ok(())
}

/// One per emulator process. The SDK runtime is process-global, the SPP
/// connection persists until the user disconnects or this emulator exits.
pub struct Radio {
    messages: watch::Sender<interconnect::History>,
    phone: phone::Inbox,
    addr: String,
    dir: PathBuf,
    port: u16,
    state: watch::Sender<State>,
    link: Mutex<Option<Arc<Session>>>,
    connecting: std::sync::Mutex<std::sync::Weak<Session>>,
}

impl Radio {
    pub fn new(addr: String, dir: PathBuf, port: u16) -> Result<Self> {
        ecs::init_runtime_default();
        Ok(Self {
            messages: interconnect::listen(addr.clone()),
            phone: phone::Inbox::listen(addr.clone()),
            addr,
            dir,
            port,
            state: watch::channel(State::Disconnected).0,
            link: Mutex::new(None),
            connecting: Default::default(),
        })
    }

    pub fn state(&self) -> State {
        *self.state.borrow()
    }

    pub fn messages(&self) -> watch::Receiver<interconnect::History> {
        self.messages.subscribe()
    }

    async fn clear(&self, link: &mut Option<Arc<Session>>) {
        self.phone.disconnected();
        if let Some(session) = link.take() {
            session.set_data_callback(None);
            session.close();
            let addr = self.addr.clone();
            device::cleanup_device_state(DeviceKind::Xiaomi, &addr);
            ecs::with_rt_mut(move |rt| {
                rt.remove_device(&addr);
            })
            .await;
        }
        self.state.send_replace(State::Disconnected);
    }

    /// Invalidate the transport and SDK session after a firmware reset.
    pub async fn reset(&self) {
        let mut link = self.link.lock().await;
        if self.state() != State::AstroBox {
            self.clear(&mut link).await;
        }
    }

    pub async fn run(&self, op: Operation) -> Result<Outcome> {
        self.run_after(op, std::future::ready(Ok(())), std::future::pending())
            .await
    }

    // Check the controller only when opening a new link, under the same
    // lock as cleanup and connection so another request cannot claim it.
    async fn prepare_link(
        &self,
        link: &mut Option<Arc<Session>>,
        op: &mut Operation,
        controller_ready: impl Future<Output = Result<()>>,
    ) -> Result<()> {
        ensure!(
            self.state() != State::AstroBox || matches!(op, Operation::Connect),
            CompanionDisconnected("蓝牙已交给 AstroBox，请先断开外部连接再切回内置伴侣")
        );
        if matches!(op, Operation::Disconnect | Operation::OpenAstroBox) {
            if let Some(s) = link.as_ref().cloned() {
                let result = timeout(
                    op.timeout(),
                    tokio::task::spawn_blocking(move || s.disconnect()),
                )
                .await;
                self.clear(link).await;
                result.context("断开蓝牙超时")??;
            }
            if matches!(op, Operation::OpenAstroBox) {
                controller_ready.await?;
                let key = development_key(&self.dir)?;
                match timeout(op.timeout(), astrobox::open(self.port, &self.addr, &key)).await {
                    Ok(result) => result?,
                    Err(e) => {
                        // The handler may already have accepted the URL.
                        self.state.send_replace(State::AstroBox);
                        return Err(e)
                            .context("启动 AstroBox 超时，蓝牙交接结果未知，请检查外部连接");
                    }
                }
                self.state.send_replace(State::AstroBox);
            }
            return Ok(());
        }
        if !matches!(op, Operation::Connect | Operation::BootSync { .. }) {
            ensure!(
                self.state() == State::Connected && link.is_some(),
                CompanionDisconnected("内置伴侣未连接")
            );
            return Ok(());
        }
        if self.state() == State::Lost {
            self.clear(link).await;
        }
        if link.is_none() {
            controller_ready.await?;
            // Session::open synchronously waits for HCI commands. Keep the
            // link guard and ownership of the socket in this operation, but
            // let the worker scheduler service unrelated status requests.
            let open = || Session::open("127.0.0.1", self.port, Some(self.dir.join("link-keys")));
            let session = match tokio::runtime::Handle::current().runtime_flavor() {
                tokio::runtime::RuntimeFlavor::MultiThread => tokio::task::block_in_place(open),
                _ => open(),
            }
            .map_err(|e| anyhow!("虚拟蓝牙: {e}"))?;
            // A reset may have arrived during initialization. Re-poll the
            // biased cancellation branch before publishing or using the link.
            tokio::task::yield_now().await;
            // The requested language is an onboarding default. A returning
            // device still needs a clock sync, but owns its current locale.
            if let Operation::BootSync {
                locale: locale @ Some(_),
                ..
            } = op
                && session.paired(codec::parse_bdaddr(&self.addr).context("无效的模拟器蓝牙地址")?)
            {
                *locale = None;
            }
            *link = Some(session.clone());
            *self.connecting.lock().unwrap() = Arc::downgrade(&session);
            self.state.send_replace(State::Connecting);
            let result = timeout(
                CONNECT_TIMEOUT,
                connect(
                    session,
                    &self.addr,
                    &self.dir,
                    self.state.clone(),
                    self.phone.clone(),
                ),
            )
            .await;
            if let Err(e) = result.context("蓝牙连接超时（90 秒）").and_then(|r| r) {
                self.clear(link).await;
                return Err(e);
            }
            self.state.send_if_modified(|state| {
                if *state == State::Lost {
                    return false;
                }
                self.phone.connected();
                *state = State::Connected;
                true
            });
        }
        Ok(())
    }

    /// A firmware reset cancels outstanding work, but must not erase a reply
    /// already received before readback or a diagnostic query.
    pub async fn run_after(
        &self,
        mut op: Operation,
        controller_ready: impl Future<Output = Result<()>>,
        interrupted: impl Future<Output = anyhow::Error>,
    ) -> Result<Outcome> {
        // The receive history belongs to the run, even while disconnected.
        if let Operation::PhoneEvents { after } = op {
            return Ok(Outcome::PhoneEvents {
                batch: self.phone.read(after)?,
            });
        }
        let mut link = self.link.try_lock().context("蓝牙正在执行其他操作")?;
        tokio::pin!(interrupted);
        tokio::select! {
            biased;
            error = &mut interrupted => return Err(error),
            result = self.prepare_link(&mut link, &mut op, controller_ready) => result?,
        }
        match op {
            Operation::Disconnect => return Ok(Outcome::Connection { connected: false }),
            Operation::OpenAstroBox => return Ok(Outcome::AstroBoxOpened),
            _ => {}
        }
        let mut state = self.state.subscribe();
        if *state.borrow_and_update() != State::Connected {
            bail!(CompanionDisconnected("SPP 已断开"));
        }
        let mut progress = Progress::default();
        let limit = op.timeout();
        let start = std::time::Instant::now();
        let result = tokio::select! {
            biased;
            error = &mut interrupted => Err(error),
            _ = state.changed() => Err(CompanionDisconnected("执行期间蓝牙已断开").into()),
            result = timeout(limit, operation::execute(self.addr.clone(), op, &mut progress, &self.messages, &self.phone)) => match result {
                Ok(r) => r,
                Err(e) => Err(anyhow::Error::new(e).context(format!("蓝牙操作超时（{} 秒），请核对设备状态", limit.as_secs()))),
            }
        };
        match result {
            Ok(outcome) => Ok(outcome),
            Err(error) if error.is::<ModuleFailure>() => {
                // Preserve the actual negative ACK before attempting any
                // diagnostic query. Respect this operation's original budget.
                let mut module_failed = error.downcast::<ModuleFailure>()?;
                let budget = limit
                    .saturating_sub(start.elapsed())
                    .min(Duration::from_secs(10));
                tokio::select! {
                    biased;
                    _ = &mut interrupted => {}
                    _ = timeout(budget, module_failed.diagnose(&self.addr)) => {}
                }
                log::info!(target: "emubt", "CPC2 {module_failed}");
                Ok(Outcome::ModuleFailed { module_failed })
            }
            Err(error) => Ok(Outcome::ReadbackFailed {
                readback_failed: progress.failure(error)?,
            }),
        }
    }
}

impl Radio {
    /// Called alongside the initial sync. Do not read the display while
    /// the controller is still starting or when reconnecting a paired watch.
    pub async fn first_pair_attempt(&self) -> Result<bool> {
        self.state
            .subscribe()
            .wait_for(|s| *s == State::Connecting)
            .await?;
        let id = codec::parse_bdaddr(&self.addr).context("无效的模拟器蓝牙地址")?;
        Ok(self
            .connecting
            .lock()
            .unwrap()
            .upgrade()
            .is_some_and(|s| !s.paired(id)))
    }

    /// The transport mutex is held until SPP has finished connecting.
    /// Observe that same session without extending its lifetime or reading files.
    pub fn pairing_local_device(&self) -> bool {
        self.setup_peer().is_some()
    }

    fn setup_peer(&self) -> Option<String> {
        let session = self.connecting.lock().unwrap().upgrade()?;
        let id = codec::parse_bdaddr(&self.addr)?;
        let status = session.status();
        (self.state() == State::Connecting
            && !status.encrypted
            && !status.custom_rfcomm
            && status
                .link
                .is_some_and(|a| a.eq_ignore_ascii_case(&self.addr))
            && !session.paired(id))
        .then_some(status.local_addr)
    }

    /// Compare the pending controller address against this exact virtual
    /// companion. HCI and the stock bt_address_t both store low octet first.
    pub fn setup_address(&self, pending: &str) -> Option<[u8; 6]> {
        pending_address(&self.setup_peer()?, pending)
    }
}

fn pending_address(own: &str, pending: &str) -> Option<[u8; 6]> {
    if own.len() != 17 || !own.eq_ignore_ascii_case(pending) {
        return None;
    }
    codec::parse_bdaddr(own).filter(|a| *a != [0; 6] && *a != [0xff; 6])
}

#[test]
fn setup_requires_a_matching_concrete_controller_address() {
    let own = "12:34:56:78:9A:BC";
    assert_eq!(
        pending_address(own, "12:34:56:78:9a:bc"),
        Some([0xbc, 0x9a, 0x78, 0x56, 0x34, 0x12])
    );
    for other in ["", "BC:9A:78:56:34:12", "12:34:56:78:9A:BD"] {
        assert!(pending_address(own, other).is_none());
    }
    for invalid in [
        "",
        "00:00:00:00:00:00",
        "FF:FF:FF:FF:FF:FF",
        "not-an-address",
    ] {
        assert!(pending_address(invalid, invalid).is_none());
    }
}

#[cfg(test)]
mod slow_start;

#[cfg(test)]
fn test_radio(port: u16, initial: State) -> Radio {
    Radio {
        messages: watch::channel(interconnect::History::default()).0,
        phone: phone::Inbox::default(),
        addr: "02:00:00:00:00:01".into(),
        // A file cannot contain a real pairing store.
        dir: std::env::current_exe().unwrap(),
        port,
        state: watch::channel(initial).0,
        link: Mutex::new(None),
        connecting: Default::default(),
    }
}

#[cfg(test)]
#[tokio::test]
async fn astrobox_keeps_control_across_reset_and_busy_reconnect() {
    let radio = test_radio(0, State::AstroBox);
    radio.reset().await;
    assert!(radio.setup_address("12:34:56:78:9A:BC").is_none());
    for op in [
        Operation::Apps,
        Operation::BootSync {
            locale: None,
            twelve_hour: None,
        },
    ] {
        let err = radio.run(op).await.unwrap_err();
        assert!(err.is::<CompanionDisconnected>());
        assert!(err.to_string().contains("AstroBox"));
    }
    let busy = async { bail!("controller busy") };
    let err = radio
        .run_after(Operation::Connect, busy, std::future::pending())
        .await
        .unwrap_err();
    assert_eq!(err.to_string(), "controller busy");
    assert_eq!(radio.state(), State::AstroBox);

    radio.state.send_replace(State::Disconnected);
    for op in [
        Operation::Watchfaces,
        Operation::SetTime {
            time: chrono::Local::now().fixed_offset(),
            twelve_hour: Some(true),
        },
        Operation::InstallWatchface {
            path: PathBuf::new(),
        },
    ] {
        let err = radio
            .run_after(
                op,
                async { panic!("unexpected reconnect") },
                std::future::pending(),
            )
            .await
            .unwrap_err();
        assert!(err.is::<CompanionDisconnected>());
    }
}
