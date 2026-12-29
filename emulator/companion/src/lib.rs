// SPDX-License-Identifier: AGPL-3.0-only
// Emulator integration based on AstroBox-NG-Module-Bluetooth/examples/emulator.rs.
// One virtual HCI host per running emulator. No desktop or physical adapters.
include!(concat!(env!("OUT_DIR"), "/bluetooth.rs"));

mod astrobox;
pub mod interconnect;
mod modules;
mod receipt;
mod watchfaces;
pub use modules::{CanopusInfo, Deployment, Module, ModuleAck, ModuleError, ModuleFailure};
use receipt::Progress;
pub use receipt::ReadbackFailure;
pub use watchfaces::Watchface;

use anyhow::{Context, Result, anyhow, bail, ensure};
use chrono::{DateTime, Datelike, FixedOffset, Local, SecondsFormat, Timelike};
use corelib::{
    device::{
        self, DeviceKind,
        xiaomi::{
            SendError,
            components::{
                install::InstallSystem,
                resource::{ResourceComponent, ResourceSystem},
            },
            packet::{dispatcher, mass::MassDataType},
            r#type::ConnectType,
        },
    },
    ecs,
    models::sync::{Date, Time, TimeSyncProps, TimeZone},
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Connect,
    Disconnect,
    OpenAstroBox,
    SetPeer {
        package: String,
        state: interconnect::PeerState,
    },
    SendMessage {
        package: String,
        data: Vec<u8>,
    },
    Apps,
    Uninstall {
        package: String,
    },
    DeployApp {
        rpk: PathBuf,
        package: String,
        version_code: i64,
    },
    Launch {
        package: String,
        page: String,
    },
    /// Open the link, then sample the host clock and apply the first-pair locale.
    BootSync(Option<String>),
    SetTime(DateTime<FixedOffset>),
    Watchfaces,
    InstallWatchface {
        path: PathBuf,
    },
    SetWatchface {
        id: String,
    },
    UninstallWatchface {
        id: String,
    },
    CanopusInfo,
    CanopusModules,
    InstallModule {
        package: PathBuf,
    },
    SetModuleEnabled {
        id: String,
        enabled: bool,
    },
    ActivateModule {
        id: String,
    },
    RollbackModule {
        id: String,
        cancel_pending: bool,
    },
    RemoveModule {
        id: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct App {
    pub package: String,
    pub name: String,
    pub version: i64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Outcome {
    AstroBoxOpened,
    PeerStateQueued,
    MessageQueued {
        id: u64,
    },
    Connection {
        connected: bool,
    },
    Apps {
        apps: Vec<App>,
    },
    Uninstall {
        removed_package: String,
    },
    AppReadback {
        installed_package: String,
        observed_app: Option<App>,
    },
    LaunchQueued,
    Time {
        time_sent: String,
    },
    Watchfaces {
        watchfaces: Vec<Watchface>,
    },
    WatchfaceInstalled {
        installed_watchface: Watchface,
    },
    WatchfaceSelected {
        selected_watchface: String,
    },
    WatchfaceRemoved {
        removed_watchface: String,
    },
    CanopusInfo {
        canopus_info: CanopusInfo,
    },
    CanopusModules {
        modules: Vec<Module>,
    },
    ModuleDeployment {
        deployment: Deployment,
    },
    ModuleFailed {
        module_failed: ModuleFailure,
    },
    ReadbackFailed {
        readback_failed: ReadbackFailure,
    },
}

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

impl Operation {
    pub fn is_query(&self) -> bool {
        matches!(
            self,
            Self::Apps | Self::Watchfaces | Self::CanopusInfo | Self::CanopusModules
        )
    }

    pub fn timeout(&self) -> Duration {
        match self {
            Self::Uninstall { .. } => Duration::from_secs(45),
            Self::DeployApp { .. } => Duration::from_secs(220),
            Self::InstallWatchface { .. } => Duration::from_secs(240),
            Self::SetWatchface { .. } | Self::UninstallWatchface { .. } => Duration::from_secs(60),
            // Up to 16 separate five-second slot RPCs follow a mutation.
            Self::CanopusModules
            | Self::SetModuleEnabled { .. }
            | Self::ActivateModule { .. }
            | Self::RollbackModule { .. }
            | Self::RemoveModule { .. } => Duration::from_secs(135),
            // A resource-heavy UI can exceed 10,000 sequential StageWrite
            // ACKs. Budget 2 KiB/s plus commit and readback. Individual CPC2
            // commands keep their original 5/10/30 s failure deadlines.
            Self::InstallModule { package } => {
                let bytes = package.metadata().map_or(0, |m| m.len());
                Duration::from_secs((180 + bytes.div_ceil(2048)).clamp(900, 10_800))
            }
            Self::Disconnect => Duration::from_secs(6),
            _ => Duration::from_secs(20),
        }
    }
}

struct BridgeLog;

impl log::Log for BridgeLog {
    fn enabled(&self, meta: &log::Metadata) -> bool {
        meta.target() == "emubt" && meta.level() <= log::Level::Info
    }
    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            eprintln!("{}", record.args());
        }
    }
    fn flush(&self) {}
}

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
            state.send_replace(State::Lost);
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

async fn apps(addr: String) -> Result<Vec<App>> {
    let rx = ecs::with_rt_mut(move |rt| {
        rt.with_device_mut(&addr, |world, entity| {
            // Explicit refreshes and installation readbacks replace the SDK's
            // fingerprint list. A failed readback must not leave a stale entry.
            world
                .get_mut::<ResourceComponent>(entity)?
                .quick_apps
                .clear();
            world
                .get_mut::<ResourceSystem>(entity)
                .map(|mut sys| sys.request_quick_app_list())
        })
        .flatten()
    })
    .await
    .context("No app list service")?;
    let apps = timeout(Duration::from_secs(12), rx)
        .await
        .context("App list timeout")???;
    Ok(apps
        .iter()
        .map(|a| App {
            package: a.package_name.clone(),
            name: a.app_name.clone(),
            version: a.version_code.into(),
        })
        .collect())
}

// The upstream component is scoped to this connection and is also the
// source of the fingerprint used by launch, status and message packets.
async fn require_app(addr: &str, package: &str) -> Result<()> {
    let owner = addr.to_owned();
    let target = package.to_owned();
    let cached = ecs::with_rt_mut(move |rt| {
        rt.with_device_mut(&owner, |world, entity| {
            world
                .get::<ResourceComponent>(entity)
                .map(|c| c.quick_apps.iter().any(|a| a.package_name == target))
        })
        .flatten()
    })
    .await
    .context("没有快应用列表服务")?;
    if !cached {
        ensure!(
            observed_app(apps(addr.to_owned()).await?, package)?.is_some(),
            "未安装快应用 {package}"
        );
    }
    Ok(())
}

async fn install_app(addr: String, data: Vec<u8>, package: String) -> Result<()> {
    let request = ecs::with_rt_mut(move |rt| {
        rt.with_device_mut(&addr, |world, entity| {
            world
                .get_mut::<InstallSystem>(entity)
                .context("没有快应用安装服务")?
                .send_install_request(MassDataType::ThirdPartyApp, data, Some(&package))
        })
    })
    .await
    .context("虚拟蓝牙设备不存在")??;
    request.await.context("快应用安装未获成功回执")
}

fn observed_app(rows: Vec<App>, package: &str) -> Result<Option<App>> {
    let mut matches = rows.into_iter().filter(|app| app.package == package);
    let first = matches.next();
    ensure!(
        matches.next().is_none(),
        "设备列表中有多个同名应用 {package}"
    );
    Ok(first)
}

#[cfg(test)]
#[test]
fn app_readback_must_be_unique() {
    let app = App {
        package: "test.one".into(),
        name: String::new(),
        version: 1,
    };
    assert!(
        observed_app(vec![app.clone()], "test.other")
            .unwrap()
            .is_none()
    );
    assert_eq!(
        observed_app(vec![app.clone()], "test.one")
            .unwrap()
            .unwrap()
            .version,
        1
    );
    assert!(observed_app(vec![app.clone(), app], "test.one").is_err());
}

fn zone_name(name: &str) -> bool {
    !name.split('/').any(|p| matches!(p, "" | "." | ".."))
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/+_-".contains(&b))
}

// On Linux chrono::Local honors TZ, while iana_time_zone reads the system
// default. Firmware can prefer the persisted name over the numeric offset.
#[cfg(target_os = "linux")]
fn named_zone(tz: &str) -> Option<&str> {
    let tz = tz.strip_prefix(':').unwrap_or(tz);
    let name = tz.strip_prefix("/usr/share/zoneinfo/").unwrap_or(tz);
    if !zone_name(name) {
        return None;
    }
    std::path::Path::new("/usr/share/zoneinfo")
        .join(name)
        .is_file()
        .then_some(name)
}

/// Use the same installed zone for initial preferences and the paired clock.
pub fn host_zone() -> Result<String> {
    #[cfg(target_os = "linux")]
    if let Ok(tz) = std::env::var("TZ")
        && let Some(name) = named_zone(&tz)
    {
        return Ok(name.to_owned());
    }
    let name = iana_time_zone::get_timezone()?;
    ensure!(zone_name(&name), "宿主机时区名称无效");
    Ok(name)
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn tz_must_name_an_installed_zone() {
    for tz in ["../etc/hosts", "/etc/passwd", "GMT-8:00", "", "foo//bar"] {
        assert_eq!(named_zone(tz), None);
    }
    if std::path::Path::new("/usr/share/zoneinfo/Asia/Shanghai").is_file() {
        for tz in ["Asia/Shanghai", ":/usr/share/zoneinfo/Asia/Shanghai"] {
            assert_eq!(named_zone(tz), Some("Asia/Shanghai"));
        }
    }
}

async fn execute(
    addr: String,
    op: Operation,
    progress: &mut Progress,
    messages: &watch::Sender<interconnect::History>,
) -> Result<Outcome> {
    match op {
        Operation::Connect => Ok(Outcome::Connection { connected: true }),
        Operation::Disconnect | Operation::OpenAstroBox => {
            unreachable!("handled by the session owner")
        }
        Operation::SetPeer { package, state } => {
            interconnect::set_peer(addr, package, state).await?;
            Ok(Outcome::PeerStateQueued)
        }
        Operation::SendMessage { package, data } => Ok(Outcome::MessageQueued {
            id: interconnect::send(addr, package, data, messages).await?,
        }),
        Operation::Apps => Ok(Outcome::Apps {
            apps: apps(addr).await?,
        }),
        Operation::Uninstall { package } => {
            ensure!(
                observed_app(apps(addr.clone()).await?, &package)?.is_some(),
                "未安装快应用 {package}"
            );
            device::thirdparty_app::uninstall(addr.clone(), package.clone()).await?;
            // Xiaomi queues the request. Confirm removal from the package list.
            for _ in 0..15 {
                tokio::time::sleep(Duration::from_secs(1)).await;
                if observed_app(apps(addr.clone()).await?, &package)?.is_none() {
                    return Ok(Outcome::Uninstall {
                        removed_package: package,
                    });
                }
            }
            bail!("已请求卸载，设备列表中仍有快应用 {package}")
        }
        Operation::Watchfaces => Ok(Outcome::Watchfaces {
            watchfaces: watchfaces::list(&addr).await?,
        }),
        Operation::InstallWatchface { path } => Ok(Outcome::WatchfaceInstalled {
            installed_watchface: watchfaces::install(&addr, path, progress).await?,
        }),
        Operation::SetWatchface { id } => {
            watchfaces::change(&addr, &id, true, progress).await?;
            Ok(Outcome::WatchfaceSelected {
                selected_watchface: id,
            })
        }
        Operation::UninstallWatchface { id } => {
            watchfaces::change(&addr, &id, false, progress).await?;
            Ok(Outcome::WatchfaceRemoved {
                removed_watchface: id,
            })
        }
        Operation::CanopusInfo => Ok(Outcome::CanopusInfo {
            canopus_info: modules::info(&addr).await?,
        }),
        Operation::CanopusModules => Ok(Outcome::CanopusModules {
            modules: modules::list(&addr).await?,
        }),
        Operation::InstallModule { package } => Ok(Outcome::ModuleDeployment {
            deployment: modules::install(&addr, package, progress).await?,
        }),
        Operation::SetModuleEnabled { id, enabled } => Ok(Outcome::ModuleDeployment {
            deployment: modules::change(&addr, id, modules::Change::Enable(enabled), progress)
                .await?,
        }),
        Operation::ActivateModule { id } => Ok(Outcome::ModuleDeployment {
            deployment: modules::change(&addr, id, modules::Change::Activate, progress).await?,
        }),
        Operation::RollbackModule { id, cancel_pending } => Ok(Outcome::ModuleDeployment {
            deployment: modules::change(
                &addr,
                id,
                modules::Change::Rollback { cancel_pending },
                progress,
            )
            .await?,
        }),
        Operation::RemoveModule { id } => Ok(Outcome::ModuleDeployment {
            deployment: modules::change(&addr, id, modules::Change::Remove, progress).await?,
        }),
        Operation::DeployApp {
            rpk,
            package,
            version_code,
        } => {
            let (data, info) = tokio::task::spawn_blocking(move || {
                let data = artifacts::read_file(&rpk)?;
                let info = artifacts::rpk(&data)?;
                Ok::<_, anyhow::Error>((data, info))
            })
            .await??;
            ensure!(
                info.package == package && info.version_code == version_code,
                "RPK 的包名或版本与部署前的检查结果不符"
            );
            install_app(addr.clone(), data, package.clone()).await?;
            progress.accepted(&package, None);
            let rows = apps(addr).await.context("读回应用列表失败")?;
            Ok(Outcome::AppReadback {
                observed_app: observed_app(rows, &package)?,
                installed_package: package,
            })
        }
        Operation::Launch { package, page } => {
            require_app(&addr, &package).await?;
            device::thirdparty_app::launch(addr, package, page).await?;
            // The launch command is queued and has no guest acknowledgement.
            Ok(Outcome::LaunchQueued)
        }
        Operation::BootSync(locale) => sync_time(addr, Local::now(), locale).await,
        Operation::SetTime(time) => sync_time(addr, time.with_timezone(&Local), None).await,
    }
}

async fn sync_time(addr: String, now: DateTime<Local>, locale: Option<String>) -> Result<Outcome> {
    // Firmware persists this ID and loads its zone database at boot.
    // A synthetic "GMT+08:00" makes n67 display UTC after restarting.
    let id = host_zone()?;
    let offset = now.offset().local_minus_utc();
    ensure!(offset % 900 == 0, "设备时区偏移必须是 15 分钟的整数倍");
    ensure!((1..=9999).contains(&now.year()), "年份超出范围");
    ensure!(now.timestamp_subsec_millis() < 1000, "设备不支持闰秒");
    let props = TimeSyncProps {
        date: Date {
            year: now.year() as u32,
            month: now.month(),
            day: now.day(),
        },
        time: Time {
            hour: now.hour(),
            minute: now.minute(),
            second: now.second(),
            millisecond: now.timestamp_subsec_millis(),
        },
        // The Xiaomi clock message uses 15-minute units. Send a fixed
        // offset for this instant, which already includes any DST.
        timezone: TimeZone {
            offset: offset / 900,
            dst_offset: 0,
            id,
        },
        is_12_hour_format: None,
    };
    device::sync::sync_time(addr.clone(), props)
        .await
        .context("校时请求入队失败")?;
    let time_sent = now.to_rfc3339_opts(SecondsFormat::Millis, false);
    if let Some(locale) = locale {
        device::sync::set_language(addr, locale.clone())
            .await
            .with_context(|| format!("校时 {time_sent} 已入队，语言设置 {locale} 入队失败"))?;
        log::info!(target:"emubt","语言设置已入队 {locale}");
    }
    Ok(Outcome::Time { time_sent })
}

/// One per emulator process. The SDK runtime is process-global, the SPP
/// connection persists until the user disconnects or this emulator exits.
pub struct Radio {
    messages: watch::Sender<interconnect::History>,
    addr: String,
    dir: PathBuf,
    port: u16,
    state: watch::Sender<State>,
    link: Mutex<Option<Arc<Session>>>,
    connecting: std::sync::Mutex<std::sync::Weak<Session>>,
}

impl Radio {
    pub fn new(addr: String, dir: PathBuf, port: u16) -> Result<Self> {
        log::set_logger(&BridgeLog).map_err(|e| anyhow!("{e}"))?;
        log::set_max_level(log::LevelFilter::Info);
        ecs::init_runtime_default();
        Ok(Self {
            messages: interconnect::listen(addr.clone()),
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
                let (addr, port) = (self.addr.clone(), self.port);
                tokio::task::spawn_blocking(move || astrobox::open(port, &addr, &key)).await??;
                self.state.send_replace(State::AstroBox);
            }
            return Ok(());
        }
        if !matches!(op, Operation::Connect | Operation::BootSync(_)) {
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
            let session = Session::open("127.0.0.1", self.port, Some(self.dir.join("link-keys")))
                .map_err(|e| anyhow!("虚拟蓝牙: {e}"))?;
            // The requested language is an onboarding default. A returning
            // device still needs a clock sync, but owns its current locale.
            if let Operation::BootSync(locale @ Some(_)) = op
                && session.paired(codec::parse_bdaddr(&self.addr).context("无效的模拟器蓝牙地址")?)
            {
                *locale = None;
            }
            *link = Some(session.clone());
            *self.connecting.lock().unwrap() = Arc::downgrade(&session);
            self.state.send_replace(State::Connecting);
            let result = timeout(
                CONNECT_TIMEOUT,
                connect(session, &self.addr, &self.dir, self.state.clone()),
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
            result = timeout(limit, execute(self.addr.clone(), op, &mut progress, &self.messages)) => match result {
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
        let Some(session) = self.connecting.lock().unwrap().upgrade() else {
            return false;
        };
        let Some(id) = codec::parse_bdaddr(&self.addr) else {
            return false;
        };
        let status = session.status();
        self.state() == State::Connecting
            && !status.encrypted
            && !status.custom_rfcomm
            && status
                .link
                .is_some_and(|a| a.eq_ignore_ascii_case(&self.addr))
            && !session.paired(id)
    }
}

#[cfg(test)]
#[tokio::test]
async fn astrobox_keeps_control_across_reset_and_busy_reconnect() {
    let radio = Radio {
        messages: watch::channel(interconnect::History::default()).0,
        addr: String::new(),
        dir: PathBuf::new(),
        port: 0,
        state: watch::channel(State::AstroBox).0,
        link: Mutex::new(None),
        connecting: Default::default(),
    };
    radio.reset().await;
    for op in [Operation::Apps, Operation::BootSync(None)] {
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
        Operation::SetTime(Local::now().fixed_offset()),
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
