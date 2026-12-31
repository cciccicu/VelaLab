//! Keep installation receipts intact across each of the three resource tools.
use crate::{DeviceAction, Server};
use anyhow::{Result, ensure};
use emulator::{
    Session,
    install::{FailureReceipt, InstallDetails, InstallStatus, ResourceKind},
};
use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Install {
    /// MCP 服务端可读的安装包路径
    path: PathBuf,
    /// 在线比对 RPK 程序文件或表盘运行文件，内容一致时跳过发送。MWZ 只安装和比对主文件。
    #[serde(default)]
    if_changed: bool,
}

impl Install {
    async fn run(self, d: &Session, kind: ResourceKind) -> Result<Value> {
        let install = d
            .install_resource(kind, &self.path, self.if_changed)
            .await?;
        let mut receipt = match install.details {
            InstallDetails::QuickApp {
                package,
                version,
                observed,
            } => json!({"package":package, "version":version, "observed":observed}),
            InstallDetails::Watchface(face) => json!({"watchface":face}),
            InstallDetails::Canopus(module) => return Ok(module_receipt(module, install.status)),
        };
        receipt["status"] = json!(install.status);
        if let Some(check) = install.verification {
            receipt["verification"] = json!(check);
        }
        Ok(receipt)
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum QuickApp {
    /// 按包名筛选，省略则列出所有应用。
    List {
        package: Option<String>,
    },
    Install(Install),
    /// queued 表示启动请求入队，任务和页面需要另行确认。
    Launch {
        package: String,
        page: Option<String>,
    },
    /// 可能先唤醒屏幕，确认应用在前台后才发送返回手势。
    Stop {
        package: String,
    },
    /// 正常退出后重新启动，可能唤醒屏幕，等待新任务出现。
    Restart {
        package: String,
        page: Option<String>,
    },
    /// 卸载指定应用并读回列表确认。
    Uninstall {
        package: String,
    },
    DataInfo {
        package: String,
    },
    ExportData {
        package: String,
        archive: PathBuf,
    },
    /// 使用同包名 ZIP 恢复应用数据，须先退出应用。
    ImportData {
        package: String,
        archive: PathBuf,
    },
    /// 清空已退出应用的数据，保留程序。
    ClearData {
        package: String,
    },
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Watchface {
    List {},
    /// 安装后读取 watchface.current。固件已自动选中时无需再调用 select。
    Install(Install),
    /// 手动切换到已安装的表盘，使用完整 id 并保留前导零。
    Select {
        id: String,
    },
    /// 从设备移除此表盘。
    Uninstall {
        id: String,
    },
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Canopus {
    /// 开发环境准备、目标解析和模块构建、部署。
    Development {
        request: velalab_canopus_development::Action,
    },
    Status {},
    Install {
        path: PathBuf,
    },
    Enable {
        id: String,
    },
    Disable {
        id: String,
    },
    Activate {
        id: String,
    },
    /// 切换到另一代模块，可能启用之前取消的更新。
    SwitchGeneration {
        id: String,
    },
    CancelPending {
        id: String,
    },
    /// 移除模块，可能需要重启。
    Uninstall {
        id: String,
    },
}

fn module_receipt(module: emulator::Deployment, status: InstallStatus) -> Value {
    let mut body = json!({
        "id":module.id, "status":status, "result":module.result,
        "reboot_required":module.reboot_required, "observed":module.observed
    });
    if let Some(version) = module.requested_version {
        body["requested_version"] = json!(version);
    }
    if let Some(target) = module.target_id {
        body["target_id"] = json!(target);
    }
    body
}

pub(super) fn partial(receipt: &FailureReceipt) -> Value {
    match receipt {
        FailureReceipt::Readback(ack) => json!({
            "id":ack.id,"accepted":true,"confirmed":false,"reboot_required":ack.reboot_required,
            "reason":ack.reason
        }),
        FailureReceipt::Rejected(reply) => {
            let mut body = json!(reply);
            body["accepted"] = json!(false);
            body["confirmed"] = json!(false);
            body["reboot_required"] = Value::Null;
            body
        }
    }
}

fn check_archive(archive: &Path) -> Result<()> {
    ensure!(
        archive.is_absolute(),
        emulator::ErrorCode::InvalidArgument
            .with_message("archive 应为 MCP 服务端的 ZIP 文件绝对路径")
    );
    Ok(())
}

#[tool_router(router=package_tools,vis="pub(super)")]
impl Server {
    /// 列出应用与近期页面、安装 RPK、启动、停止、重启或卸载应用。导出、恢复或清空数据前先退出应用，archive 为 ZIP 绝对路径。停止和重启需要设备调试服务，可能唤醒屏幕，失败时 completed 列出已完成的步骤。重启还需要内置伴侣。
    #[tool(annotations(destructive_hint = true))]
    async fn device_quickapp(
        &self,
        Parameters(p): Parameters<DeviceAction<QuickApp>>,
    ) -> CallToolResult {
        self.on_session(&p.instance, |d| async move {
            use QuickApp::*;
            Ok(match p.action {
                List { package } => serde_json::to_value(d.quickapps(package.as_deref()).await?)?,
                Install(install) => install.run(&d, ResourceKind::QuickApp).await?,
                Launch { package, page } => {
                    d.launch_app(&package, page.as_deref()).await?;
                    json!({"package":package,"queued":true})
                }
                Stop { package } => {
                    let outcome = d.stop_app(&package).await?;
                    json!({"package":package,"outcome":outcome})
                }
                Restart { package, page } => {
                    let pid = d.restart_app(&package, page.as_deref()).await?;
                    json!({"package":package,"pid":pid})
                }
                Uninstall { package } => {
                    d.uninstall_app(&package).await?;
                    json!({"package":package,"removed":true,"confirmed":true})
                }
                DataInfo { package } => {
                    let data = d.app_data(&package).await?;
                    json!({"package":package,"data":data})
                }
                ExportData { package, archive } => {
                    check_archive(&archive)?;
                    let transfer = d.export_app_data(&package, &archive).await?;
                    json!({"package":package,"transfer":transfer})
                }
                ImportData { package, archive } => {
                    check_archive(&archive)?;
                    let transfer = d.import_app_data(&package, &archive).await?;
                    json!({"package":package,"transfer":transfer})
                }
                ClearData { package } => {
                    let removed = d.clear_app_data(&package).await?;
                    json!({"package":package,"removed_entries":removed})
                }
            })
        })
        .await
    }

    /// 列出、安装、切换或卸载表盘。安装回执的 watchface.current 为 true 表示已选中，false 表示未选中，null 表示未知。仅在需要手动切换时调用 select。保留 id 前导零。
    #[tool(annotations(destructive_hint = true))]
    async fn device_watchface(
        &self,
        Parameters(p): Parameters<DeviceAction<Watchface>>,
    ) -> CallToolResult {
        self.on_session(&p.instance, |d| async move {
            use Watchface::*;
            Ok(match p.action {
                List {} => json!({"watchfaces":d.watchfaces().await?}),
                Install(install) => install.run(&d, ResourceKind::Watchface).await?,
                Select { id } => {
                    d.set_watchface(&id).await?;
                    json!({"id":id,"current":true,"confirmed":true})
                }
                Uninstall { id } => {
                    d.uninstall_watchface(&id).await?;
                    json!({"id":id,"removed":true,"confirmed":true})
                }
            })
        })
        .await
    }

    /// development 提供原厂机型开发流程，request 中明确指定 action。查询 Canopus 安装环境、运行目标、安全模式和模块，安装模块，按 id 启用、禁用、激活、切换到另一代、取消切换或卸载。另一代可能是已取消的新版本。检查 status 与 reboot_required，不自动重启。
    #[tool(annotations(destructive_hint = true))]
    async fn device_canopus(
        &self,
        Parameters(p): Parameters<DeviceAction<Canopus>>,
    ) -> CallToolResult {
        self.on_device(&p.instance, |device| async move {
            let result = match p.action {
                Canopus::Development { request } => {
                    let report = velalab_canopus_development::execute(&device, request).await?;
                    return Ok(
                        json!({"development":report,"completed":report.get("error").is_none()}),
                    );
                }
                Canopus::Status {} => {
                    return Ok(serde_json::to_value(
                        device.session()?.canopus_status().await?,
                    )?);
                }
                Canopus::Install { path } => {
                    return Install {
                        path,
                        if_changed: false,
                    }
                    .run(&device.session()?, ResourceKind::Canopus)
                    .await;
                }
                Canopus::Enable { id } => device.session()?.set_module_enabled(&id, true).await?,
                Canopus::Disable { id } => device.session()?.set_module_enabled(&id, false).await?,
                Canopus::Activate { id } => device.session()?.activate_module(&id).await?,
                Canopus::SwitchGeneration { id } => device.session()?.switch_module_generation(&id).await?,
                Canopus::CancelPending { id } => {
                    device.session()?.cancel_pending_module(&id).await?
                }
                Canopus::Uninstall { id } => device.session()?.remove_module(&id).await?,
            };
            let status = InstallStatus::from_ack(result.confirmed);
            Ok(module_receipt(result, status))
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::from_value;

    #[test]
    fn resource_actions_require_only_their_own_arguments() {
        type Apps = DeviceAction<QuickApp>;
        let install =
            json!({"instance":"demo","action":"install","path":"demo.rpk","if_changed":true});
        assert!(from_value::<Apps>(install.clone()).is_ok());
        assert!(from_value::<DeviceAction<Canopus>>(install).is_err());
        assert!(
            from_value::<Apps>(json!({"instances":["demo"],"action":"install","path":"demo.rpk"}))
                .is_err()
        );
        assert!(
            from_value::<Apps>(
                json!({"instance":"demo","action":"uninstall","package":"demo","page":"a"})
            )
            .is_err()
        );
        assert!(
            from_value::<Apps>(json!({"instance":"demo","action":"import_data","package":"demo"}))
                .is_err()
        );
    }
}
