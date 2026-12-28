//! Deployment never creates a second radio or starts a device. The worker
//! keeps the session lock over the command, its acknowledgement and readback.
use crate::{CanopusInfo, Deployment, Device, Module, Watchface};
use anyhow::{Context, Result, bail, ensure};
use companion::{Operation, Outcome};
use std::path::{Path, PathBuf};

fn artifact_path(path: &Path) -> Result<PathBuf> {
    ensure!(path.is_file(), "找不到产物 {}", path.display());
    Ok(std::path::absolute(path)?)
}

fn module_result(reply: Outcome, op: &Operation) -> Result<Deployment> {
    let Outcome::ModuleDeployment { deployment } = reply else {
        bail!("Canopus 操作响应类型无效");
    };
    deployment.validate(op)?;
    Ok(deployment)
}

impl Device {
    async fn deployment_request(&self, op: Operation, stage: &str) -> Result<Outcome> {
        self.radio(op)
            .await
            .and_then(|reply| match reply {
                // The worker's errors normally cross the process boundary as
                // strings. Keep a known ACK machine-readable for this case.
                Outcome::ReadbackFailed { readback_failed } => Err(readback_failed.into()),
                Outcome::ModuleFailed { module_failed } => Err(module_failed.into()),
                outcome => Ok(outcome),
            })
            .with_context(|| format!("实例 {}，{stage}", self.name()))
    }

    pub async fn uninstall(&self, package: &str) -> Result<()> {
        let op = Operation::Uninstall {
            package: package.to_owned(),
        };
        let Outcome::Uninstall { removed_package } =
            self.deployment_request(op, "卸载快应用").await?
        else {
            bail!("卸载快应用的响应无效");
        };
        ensure!(removed_package == package, "卸载结果与请求的包名不符");
        Ok(())
    }

    /// Perform the batch install and its readback under one worker radio lock.
    /// A standalone install waits only for the acknowledgement.
    pub async fn install_app_and_read_back(
        &self,
        path: &Path,
        package: &str,
        version_code: i64,
    ) -> Result<Option<crate::App>> {
        let op = Operation::DeployApp {
            rpk: artifact_path(path)?,
            package: package.to_owned(),
            version_code,
        };
        let Outcome::AppReadback {
            installed_package,
            observed_app,
        } = self
            .deployment_request(op, &format!("部署快应用 {package}"))
            .await?
        else {
            bail!("快应用部署响应无效")
        };
        ensure!(
            installed_package == package
                && observed_app
                    .as_ref()
                    .is_none_or(|app| app.package == package),
            "快应用部署读回的包名与 {package} 不一致"
        );
        Ok(observed_app)
    }

    pub async fn watchfaces(&self) -> Result<Vec<Watchface>> {
        let Outcome::Watchfaces { watchfaces } = self
            .deployment_request(Operation::Watchfaces, "查询表盘")
            .await?
        else {
            bail!("表盘列表响应无效")
        };
        Ok(watchfaces)
    }

    pub async fn install_watchface(&self, path: &Path) -> Result<Watchface> {
        let op = Operation::InstallWatchface {
            path: artifact_path(path)?,
        };
        let Outcome::WatchfaceInstalled {
            installed_watchface,
        } = self
            .deployment_request(op, &format!("安装表盘 {}", path.display()))
            .await?
        else {
            bail!("表盘安装响应无效")
        };
        ensure!(
            artifacts::valid_face_id(&installed_watchface.id),
            "表盘读回 ID 无效"
        );
        Ok(installed_watchface)
    }

    pub async fn set_watchface(&self, id: &str) -> Result<()> {
        ensure!(artifacts::valid_face_id(id), "表盘 ID 无效 {id:?}");
        let op = Operation::SetWatchface { id: id.to_owned() };
        let reply = self
            .deployment_request(op, &format!("切换表盘 {id}"))
            .await?;
        ensure!(
            matches!(reply, Outcome::WatchfaceSelected { selected_watchface } if selected_watchface == id),
            "表盘切换回执不匹配"
        );
        Ok(())
    }

    pub async fn uninstall_watchface(&self, id: &str) -> Result<()> {
        ensure!(artifacts::valid_face_id(id), "表盘 ID 无效 {id:?}");
        let op = Operation::UninstallWatchface { id: id.to_owned() };
        let reply = self
            .deployment_request(op, &format!("卸载表盘 {id}"))
            .await?;
        ensure!(
            matches!(reply, Outcome::WatchfaceRemoved { removed_watchface } if removed_watchface == id),
            "表盘卸载回执不匹配"
        );
        Ok(())
    }

    pub async fn canopus_info(&self) -> Result<CanopusInfo> {
        let Outcome::CanopusInfo { canopus_info: info } = self
            .deployment_request(Operation::CanopusInfo, "查询 Canopus Supervisor")
            .await?
        else {
            bail!("Canopus 设备响应无效")
        };
        Ok(info)
    }

    pub async fn canopus_modules(&self) -> Result<Vec<Module>> {
        let Outcome::CanopusModules { modules } = self
            .deployment_request(Operation::CanopusModules, "查询 Canopus 模块")
            .await?
        else {
            bail!("Canopus 模块列表响应无效")
        };
        Ok(modules)
    }

    pub async fn install_module(&self, package: &Path) -> Result<Deployment> {
        let op = Operation::InstallModule {
            package: artifact_path(package)?,
        };
        module_result(
            self.deployment_request(op.clone(), &format!("安装模块 {}", package.display()))
                .await?,
            &op,
        )
    }

    async fn module_command(&self, id: &str, op: Operation, action: &str) -> Result<Deployment> {
        ensure!(
            artifacts::valid_module_id(id),
            "Canopus 模块 ID 无效 {id:?}"
        );
        module_result(
            self.deployment_request(op.clone(), &format!("{action}模块 {id}"))
                .await?,
            &op,
        )
    }

    pub async fn set_module_enabled(&self, id: &str, enabled: bool) -> Result<Deployment> {
        self.module_command(
            id,
            Operation::SetModuleEnabled {
                id: id.to_owned(),
                enabled,
            },
            if enabled { "启用" } else { "禁用" },
        )
        .await
    }

    pub async fn activate_module(&self, id: &str) -> Result<Deployment> {
        self.module_command(id, Operation::ActivateModule { id: id.to_owned() }, "激活")
            .await
    }

    /// Request a previous generation, or explicitly cancel a pending switch.
    /// Never send the inverse operation if current device state disagrees.
    pub async fn rollback_module(&self, id: &str, cancel_pending: bool) -> Result<Deployment> {
        self.module_command(
            id,
            Operation::RollbackModule {
                id: id.to_owned(),
                cancel_pending,
            },
            if cancel_pending {
                "取消切换"
            } else {
                "回滚"
            },
        )
        .await
    }

    pub async fn remove_module(&self, id: &str) -> Result<Deployment> {
        self.module_command(id, Operation::RemoveModule { id: id.to_owned() }, "移除")
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion::Deployment;

    #[test]
    fn radio_response_round_trip_keeps_ack_separate_from_readback() {
        let receipt = Outcome::ModuleDeployment {
            deployment: Deployment {
                id: "example".into(),
                confirmed: false,
                reboot_required: Some(true),
                result: companion::ModuleAck::RebootRequired,
                observed: None,
                requested_version: None,
                target_id: None,
            },
        };
        let bytes = serde_json::to_vec(&receipt).unwrap();
        let reply = || serde_json::from_slice(&bytes).unwrap();
        let op = Operation::RemoveModule {
            id: "example".into(),
        };
        let result = module_result(reply(), &op).unwrap();
        assert!(!result.confirmed);
        assert_eq!(result.reboot_required, Some(true));
        assert!(module_result(reply(), &Operation::RemoveModule { id: "other".into() }).is_err());
        let mut bad = reply();
        if let Outcome::ModuleDeployment { deployment } = &mut bad {
            deployment.confirmed = true;
            deployment.result = companion::ModuleAck::Queued;
        }
        assert!(module_result(bad, &op).is_err());
        assert!(module_result(Outcome::Apps { apps: vec![] }, &op).is_err());
    }
}

#[cfg(test)]
mod transport_tests;
