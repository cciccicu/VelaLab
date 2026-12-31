// SPDX-License-Identifier: AGPL-3.0-only
//! Commands and replies on the supervisor link, dispatched after connection.
use crate::{
    CanopusInfo, Deployment, Module, ModuleAck, ModuleError, ModuleFailure, ReadbackFailure,
    Watchface, apps, clock, device, interconnect, modules, phone, receipt::Progress, watchfaces,
};
use anyhow::Result;
use chrono::{DateTime, FixedOffset, Local};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, time::Duration};
use tokio::sync::watch;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Connect,
    Disconnect,
    OpenAstroBox,
    Phone(Box<phone::Command>),
    PhoneEvents {
        after: u64,
    },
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
    BootSync {
        locale: Option<String>,
        twelve_hour: Option<bool>,
    },
    SetTime {
        time: DateTime<FixedOffset>,
        twelve_hour: Option<bool>,
    },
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
    ScanCanopus,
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
    PhoneQueued {
        before: u64,
        link: u64,
    },
    PhoneEvents {
        batch: phone::Batch,
    },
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
    CanopusScan {
        result: Result<ModuleAck, ModuleError>,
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

impl Operation {
    /// The quick-app service also owns the phone peer and message channel.
    pub fn requires_app_service(&self) -> bool {
        matches!(
            self,
            Self::Apps
                | Self::SetPeer { .. }
                | Self::SendMessage { .. }
                | Self::Uninstall { .. }
                | Self::DeployApp { .. }
                | Self::Launch { .. }
        )
    }

    /// Queries use the current link or its history. Mutations wait for boot.
    pub fn needs_boot(&self) -> bool {
        match self {
            Self::Apps
            | Self::Watchfaces
            | Self::CanopusInfo
            | Self::CanopusModules
            | Self::PhoneEvents { .. } => false,
            Self::Connect
            | Self::Disconnect
            | Self::OpenAstroBox
            | Self::Phone(_)
            | Self::SetPeer { .. }
            | Self::SendMessage { .. }
            | Self::Uninstall { .. }
            | Self::DeployApp { .. }
            | Self::Launch { .. }
            | Self::BootSync { .. }
            | Self::SetTime { .. }
            | Self::InstallWatchface { .. }
            | Self::SetWatchface { .. }
            | Self::UninstallWatchface { .. }
            | Self::ScanCanopus
            | Self::InstallModule { .. }
            | Self::SetModuleEnabled { .. }
            | Self::ActivateModule { .. }
            | Self::RollbackModule { .. }
            | Self::RemoveModule { .. } => true,
        }
    }

    pub fn timeout(&self) -> Duration {
        const MODULE_CHANGE: Duration = Duration::from_secs(135);
        match self {
            Self::Uninstall { .. } => Duration::from_secs(45),
            Self::DeployApp { .. } => Duration::from_secs(220),
            Self::InstallWatchface { .. } => Duration::from_secs(240),
            // Resource replies can stall for tens of seconds after boot.
            // Standalone reads share the resource operation deadline.
            // Mutations still bound their own shorter readbacks.
            Self::Apps
            | Self::Watchfaces
            | Self::SetWatchface { .. }
            | Self::UninstallWatchface { .. } => Duration::from_secs(60),
            // Up to 16 separate five-second slot RPCs follow a mutation.
            Self::CanopusModules
            | Self::SetModuleEnabled { .. }
            | Self::ActivateModule { .. }
            | Self::RemoveModule { .. } => MODULE_CHANGE,
            // Rollback also reads all slots before toggling the pending flag.
            Self::RollbackModule { .. } => MODULE_CHANGE + Duration::from_secs(5 * (1 + 16)),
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

pub(super) async fn execute(
    addr: String,
    op: Operation,
    progress: &mut Progress,
    messages: &watch::Sender<interconnect::History>,
    phone: &phone::Inbox,
) -> Result<Outcome> {
    match op {
        Operation::Connect => Ok(Outcome::Connection { connected: true }),
        Operation::Disconnect | Operation::OpenAstroBox | Operation::PhoneEvents { .. } => {
            unreachable!("handled by the session owner")
        }
        Operation::Phone(command) => {
            let (before, link) = phone.cursor();
            command.enqueue(addr, phone).await?;
            Ok(Outcome::PhoneQueued { before, link })
        }
        Operation::SetPeer { package, state } => {
            interconnect::set_peer(addr, package, state).await?;
            Ok(Outcome::PeerStateQueued)
        }
        Operation::SendMessage { package, data } => Ok(Outcome::MessageQueued {
            id: interconnect::send(addr, package, data, messages).await?,
        }),
        Operation::Apps => Ok(Outcome::Apps {
            apps: apps::list(addr).await?,
        }),
        Operation::Uninstall { package } => apps::uninstall(addr, package, progress).await,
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
        Operation::ScanCanopus => Ok(Outcome::CanopusScan {
            result: modules::scan(&addr).await?,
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
        } => apps::install(addr, rpk, package, version_code, progress).await,
        Operation::Launch { package, page } => {
            apps::require_app(&addr, &package).await?;
            device::thirdparty_app::launch(addr, package, page).await?;
            // The launch command is queued and has no guest acknowledgement.
            Ok(Outcome::LaunchQueued)
        }
        Operation::BootSync {
            locale,
            twelve_hour,
        } => clock::sync_time(addr, Local::now(), locale, twelve_hour).await,
        Operation::SetTime { time, twelve_hour } => {
            clock::sync_time(addr, time.with_timezone(&Local), None, twelve_hour).await
        }
    }
}
