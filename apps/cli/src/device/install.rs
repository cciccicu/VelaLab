use super::{Target, receipt};
use anyhow::{Result, ensure};
use emulator::{
    OperationError,
    install::{InstallDetails, InstallStatus, Installation, ResourceKind, VerifiedFiles},
    local_host,
};
use serde::Serialize;
use std::path::PathBuf;

impl Target<'_> {
    pub(super) async fn install(
        &self,
        kind: ResourceKind,
        file: PathBuf,
        if_changed: bool,
        details: bool,
        json: bool,
    ) -> Result<()> {
        let name = self.0;
        let names = name.split(',').map(str::to_owned).collect::<Vec<_>>();
        ensure!(!names.iter().any(String::is_empty), "安装目标名称不能为空");
        let batch =
            emulator::install::deploy_resource(&local_host()?, kind, &file, &names, if_changed)
                .await?;
        if details {
            crate::report::show(json, &batch)?;
        } else {
            let devices = batch
                .devices
                .into_iter()
                .map(|d| DeviceReceipt {
                    instance: d.instance,
                    outcome: d.outcome.map(Summary::from).map_err(|e| e.cause),
                })
                .collect::<Vec<_>>();
            if json {
                crate::json(&serde_json::json!({"devices":devices,"failed":batch.failed}))?;
            } else {
                for d in devices {
                    match d.outcome {
                        Ok(result) => result.print(&d.instance),
                        Err(e) => eprintln!("部署到 {} 失败，{e}", d.instance),
                    }
                }
            }
        }
        ensure!(batch.failed == 0, "{} 台设备安装失败", batch.failed);
        Ok(())
    }
}

#[derive(Serialize)]
struct DeviceReceipt {
    instance: String,
    outcome: Result<Summary, OperationError>,
}

#[derive(Serialize)]
struct Summary {
    status: InstallStatus,
    details: Resource,
    verification: Option<VerifiedFiles>,
}

#[derive(Serialize)]
enum Resource {
    QuickApp {
        package: String,
        version: i64,
        registered_version: Option<i64>,
    },
    Watchface {
        id: String,
        current: Option<bool>,
    },
    Canopus {
        id: String,
        reboot_required: Option<bool>,
    },
}

impl From<Installation> for Summary {
    fn from(r: Installation) -> Self {
        let details = match r.details {
            InstallDetails::QuickApp {
                package,
                version,
                observed,
            } => Resource::QuickApp {
                package,
                version,
                registered_version: observed.map(|a| a.version),
            },
            InstallDetails::Watchface(f) => Resource::Watchface {
                id: f.id,
                current: f.current,
            },
            InstallDetails::Canopus(m) => Resource::Canopus {
                id: m.id,
                reboot_required: m.reboot_required,
            },
        };
        Self {
            status: r.status,
            details,
            verification: r.verification,
        }
    }
}

impl Summary {
    fn print(self, instance: &str) {
        let mut label = match self.details {
            Resource::QuickApp {
                package,
                version,
                registered_version,
            } => {
                let registration = match registered_version {
                    Some(v) if v != version => format!("（设备登记版本 {v}）"),
                    None => "（设备尚未列出）".into(),
                    _ => String::new(),
                };
                format!(
                    "{package}  版本 {version}{registration}  安装{}",
                    receipt(self.status, false)
                )
            }
            Resource::Watchface { id, current } => {
                let selection = match current {
                    Some(true) => "已是当前表盘",
                    Some(false) => "当前未选中",
                    None => "当前选择未知",
                };
                format!(
                    "表盘 {id}  安装{}  {selection}",
                    receipt(self.status, false)
                )
            }
            Resource::Canopus {
                id,
                reboot_required,
            } => {
                format!(
                    "{id}  安装{}",
                    receipt(self.status, reboot_required == Some(true))
                )
            }
        };
        if let Some(v) = self.verification {
            label.push_str(&format!("  已核对 {} 个文件 {} B", v.files, v.bytes));
        }
        println!("{instance}  {label}");
    }
}
