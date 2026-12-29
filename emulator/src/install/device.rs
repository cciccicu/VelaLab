//! Deployment never creates a second radio or starts a device. The worker
//! keeps the session lock over the command, its acknowledgement and readback.
use super::Failure;
use crate::{CanopusInfo, Deployment, Module, Session, Watchface};
use anyhow::{Context, Result, bail, ensure};
use companion::{Operation, Outcome};
use std::path::{Path, PathBuf};

fn artifact_path(path: &Path) -> Result<PathBuf> {
    ensure!(path.is_file(), "找不到产物 {}", path.display());
    Ok(std::path::absolute(path)?)
}

fn validate_face_id(id: &str) -> Result<()> {
    ensure!(
        artifacts::valid_face_id(id),
        crate::ErrorCode::InvalidArgument.with_message(format!("表盘 ID 无效 {id:?}"))
    );
    Ok(())
}

fn module_result(reply: Outcome, op: &Operation) -> Result<Deployment> {
    let Outcome::ModuleDeployment { deployment } = reply else {
        bail!("Canopus 操作响应类型无效");
    };
    deployment.validate(op)?;
    Ok(deployment)
}

impl Session {
    async fn deployment_request(
        &self,
        op: Operation,
        stage: &str,
        target: Option<&str>,
    ) -> Result<Outcome> {
        let module = matches!(
            op,
            Operation::InstallModule { .. }
                | Operation::SetModuleEnabled { .. }
                | Operation::ActivateModule { .. }
                | Operation::RollbackModule { .. }
                | Operation::RemoveModule { .. }
        );
        self.radio(op)
            .await
            .and_then(|reply| match reply {
                // Preserve the device's reply even if the operation failed.
                Outcome::ReadbackFailed { readback_failed } => {
                    ensure!(
                        target == Some(&readback_failed.id)
                            && (module || readback_failed.reboot_required.is_none()),
                        "读回失败回执与请求不匹配"
                    );
                    Err(readback_failed.into())
                }
                Outcome::ModuleFailed { module_failed } => {
                    ensure!(
                        module
                            && target == Some(&module_failed.id)
                            && module_failed
                                .observed
                                .as_ref()
                                .is_none_or(|m| m.id == module_failed.id),
                        "模块拒绝回执与请求不匹配"
                    );
                    Err(module_failed.into())
                }
                outcome => Ok(outcome),
            })
            .with_context(|| format!("实例 {}，{stage}", self.device().instance()))
    }

    pub async fn uninstall_app(&self, package: &str) -> Result<(), Failure> {
        let _guard = self.lock_app(package)?;
        let op = Operation::Uninstall {
            package: package.to_owned(),
        };
        match self
            .deployment_request(op, "卸载快应用", Some(package))
            .await?
        {
            Outcome::Uninstall { removed_package } if removed_package == package => Ok(()),
            _ => Err(anyhow::anyhow!("快应用卸载回执与请求不匹配").into()),
        }
    }

    /// Install the RPK and read back the application in the same Bluetooth session.
    pub(super) async fn install_app_and_read_back(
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
            .deployment_request(op, &format!("部署快应用 {package}"), Some(package))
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
            .deployment_request(Operation::Watchfaces, "查询表盘", None)
            .await?
        else {
            bail!("表盘列表响应无效")
        };
        Ok(watchfaces)
    }

    pub(super) async fn install_watchface(&self, path: &Path, id: &str) -> Result<Watchface> {
        let op = Operation::InstallWatchface {
            path: artifact_path(path)?,
        };
        let Outcome::WatchfaceInstalled {
            installed_watchface,
        } = self
            .deployment_request(op, &format!("安装表盘 {id}"), Some(id))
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

    pub async fn set_watchface(&self, id: &str) -> Result<(), Failure> {
        validate_face_id(id)?;
        let op = Operation::SetWatchface { id: id.to_owned() };
        match self
            .deployment_request(op, &format!("切换表盘 {id}"), Some(id))
            .await?
        {
            Outcome::WatchfaceSelected { selected_watchface } if selected_watchface == id => Ok(()),
            _ => Err(anyhow::anyhow!("表盘切换回执不匹配").into()),
        }
    }

    pub async fn uninstall_watchface(&self, id: &str) -> Result<(), Failure> {
        validate_face_id(id)?;
        let op = Operation::UninstallWatchface { id: id.to_owned() };
        match self
            .deployment_request(op, &format!("卸载表盘 {id}"), Some(id))
            .await?
        {
            Outcome::WatchfaceRemoved { removed_watchface } if removed_watchface == id => Ok(()),
            _ => Err(anyhow::anyhow!("表盘卸载回执不匹配").into()),
        }
    }

    pub async fn canopus_info(&self) -> Result<CanopusInfo> {
        let Outcome::CanopusInfo { canopus_info: info } = self
            .deployment_request(Operation::CanopusInfo, "查询 Canopus Supervisor", None)
            .await?
        else {
            bail!("Canopus 设备响应无效")
        };
        Ok(info)
    }

    pub async fn canopus_modules(&self) -> Result<Vec<Module>> {
        let Outcome::CanopusModules { modules } = self
            .deployment_request(Operation::CanopusModules, "查询 Canopus 模块", None)
            .await?
        else {
            bail!("Canopus 模块列表响应无效")
        };
        Ok(modules)
    }

    pub(super) async fn install_module(&self, package: &Path, id: &str) -> Result<Deployment> {
        let op = Operation::InstallModule {
            package: artifact_path(package)?,
        };
        module_result(
            self.deployment_request(op.clone(), &format!("安装模块 {id}"), Some(id))
                .await?,
            &op,
        )
    }

    async fn module_command(&self, id: &str, op: Operation, action: &str) -> Result<Deployment> {
        ensure!(
            artifacts::valid_module_id(id),
            crate::ErrorCode::InvalidArgument.with_message(format!("Canopus 模块 ID 无效 {id:?}"))
        );
        module_result(
            self.deployment_request(op.clone(), &format!("{action}模块 {id}"), Some(id))
                .await?,
            &op,
        )
    }

    pub async fn set_module_enabled(&self, id: &str, enabled: bool) -> Result<Deployment, Failure> {
        self.module_command(
            id,
            Operation::SetModuleEnabled {
                id: id.to_owned(),
                enabled,
            },
            if enabled { "启用" } else { "禁用" },
        )
        .await
        .map_err(Failure::from)
    }

    pub async fn activate_module(&self, id: &str) -> Result<Deployment, Failure> {
        self.module_command(id, Operation::ActivateModule { id: id.to_owned() }, "激活")
            .await
            .map_err(Failure::from)
    }

    /// Request the previous generation only when no switch is pending.
    pub async fn rollback_module(&self, id: &str) -> Result<Deployment, Failure> {
        self.module_command(
            id,
            Operation::RollbackModule {
                id: id.to_owned(),
                cancel_pending: false,
            },
            "回滚",
        )
        .await
        .map_err(Failure::from)
    }

    pub async fn cancel_pending_module(&self, id: &str) -> Result<Deployment, Failure> {
        self.module_command(
            id,
            Operation::RollbackModule {
                id: id.to_owned(),
                cancel_pending: true,
            },
            "取消切换",
        )
        .await
        .map_err(Failure::from)
    }

    pub async fn remove_module(&self, id: &str) -> Result<Deployment, Failure> {
        self.module_command(id, Operation::RemoveModule { id: id.to_owned() }, "移除")
            .await
            .map_err(Failure::from)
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
