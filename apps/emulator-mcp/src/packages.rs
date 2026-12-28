//! One install path for every package type, with independent per-device receipts.
use crate::{Server, device::Instance, reply};
use artifacts::Contents;
use emulator::install::{self, FailureReceipt, Receipt};
use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Install {
    /// 服务端可读的 RPK、表盘或 Canopus 安装包路径，推荐使用绝对路径
    path: PathBuf,
    /// 运行中的实例名。安装到单台也传数组。
    #[schemars(extend("minItems"=1,"uniqueItems"=true))]
    instances: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Launch {
    instance: String,
    package: String,
    /// 可选的页面路径
    #[serde(default)]
    page: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Quickapp {
    instance: String,
    package: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Identifier {
    instance: String,
    /// 设备列表中返回的完整 ID，保留前导零
    id: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum ModuleAction {
    Enable,
    Disable,
    Activate,
    Rollback,
    CancelPending,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ModuleChange {
    instance: String,
    /// canopus_list 中的模块 ID
    id: String,
    /// rollback 回退版本，cancel_pending 取消待生效的切换
    action: ModuleAction,
}

fn accepted(receipt: Receipt) -> Value {
    let confirmed = receipt.confirmed();
    let mut body = match receipt {
        Receipt::QuickApp { app, .. } => json!({"app":app}),
        Receipt::Watchface(face) => json!({"watchface":face}),
        Receipt::Canopus(module) => json!(module),
    };
    body["accepted"] = json!(true);
    body["confirmed"] = json!(confirmed);
    body
}

pub(super) fn partial(receipt: FailureReceipt) -> Value {
    match receipt {
        FailureReceipt::Readback(ack) => json!({
            "id":ack.id,"accepted":true,"confirmed":false,"reboot_required":ack.reboot_required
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

fn device_result(device: install::DeviceResult) -> Value {
    let mut row = json!({"instance":device.instance});
    match device.outcome {
        Ok(receipt) => row["result"] = accepted(receipt),
        Err(failure) => {
            row["error"] = json!(failure.error);
            row["message"] = json!(failure.message);
            if let Some(receipt) = failure.receipt {
                row["result"] = partial(receipt);
            }
        }
    }
    row
}

#[tool_router(router=package_tools,vis="pub(super)")]
impl Server {
    /// 将已有 RPK、表盘或 Canopus 包安装到一台或多台设备，逐台核对回执。只安装，不构建或启动设备。
    #[tool(annotations(destructive_hint = true))]
    async fn device_install(&self, Parameters(p): Parameters<Install>) -> CallToolResult {
        let batch = match install::deploy(&self.host, &p.path, &p.instances).await {
            Ok(batch) => batch,
            Err(e) => return reply(Err(e), "install_failed"),
        };
        let a = batch.artifact;
        let mut artifact = match a.contents {
            Contents::QuickApp(app) => {
                json!({"kind":"quickapp","package":app.package,"version_code":app.version_code})
            }
            Contents::Watchface(face) => {
                json!({"kind":"watchface","id":face.id,"version_code":face.version_code})
            }
            Contents::Canopus(module) => {
                json!({"kind":"canopus","id":module.module_id,"version_code":module.version_code})
            }
        };
        artifact["path"] = json!(a.path);
        let devices: Vec<_> = batch.devices.into_iter().map(device_result).collect();
        let mut body = json!({"artifact":artifact,"devices":devices,"failed":batch.failed});
        if batch.failed > 0 {
            body["error"] = json!("install_failed");
            body["message"] = json!(format!("{} 台设备安装失败", batch.failed));
            CallToolResult::structured_error(body)
        } else {
            CallToolResult::structured(body)
        }
    }

    /// 列出实例上已安装的快应用、包名和版本。
    #[tool(annotations(read_only_hint = true))]
    async fn quickapp_list(&self, Parameters(p): Parameters<Instance>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            Ok(json!({"instance":d.name(),"quickapps":d.apps().await?}))
        })
        .await
    }

    /// 按包名请求启动已安装的快应用。用 device_widget_tree 或 device_screenshot 核对实际页面。
    #[tool(annotations(destructive_hint = false))]
    async fn quickapp_launch(&self, Parameters(p): Parameters<Launch>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            d.launch(&p.package, &p.page).await?;
            Ok(json!({"instance":d.name(),"package":p.package,"sent":true}))
        })
        .await
    }

    /// 按包名卸载快应用，并读回列表确认移除。
    #[tool(annotations(destructive_hint = true))]
    async fn quickapp_uninstall(&self, Parameters(p): Parameters<Quickapp>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            d.uninstall(&p.package).await?;
            Ok(json!({"instance":d.name(),"package":p.package,"removed":true,"confirmed":true}))
        })
        .await
    }

    /// 列出已安装的表盘，current 为 null 表示无法确定当前表盘。
    #[tool(annotations(read_only_hint = true))]
    async fn watchface_list(&self, Parameters(p): Parameters<Instance>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            Ok(json!({"instance":d.name(),"watchfaces":d.watchfaces().await?}))
        })
        .await
    }

    /// 按完整 ID 切换表盘并确认当前选择。
    #[tool(annotations(destructive_hint = false))]
    async fn watchface_select(&self, Parameters(p): Parameters<Identifier>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            d.set_watchface(&p.id).await?;
            Ok(json!({"instance":d.name(),"id":p.id,"current":true,"confirmed":true}))
        })
        .await
    }

    /// 卸载表盘并读回列表确认移除。
    #[tool(annotations(destructive_hint = true))]
    async fn watchface_uninstall(&self, Parameters(p): Parameters<Identifier>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            d.uninstall_watchface(&p.id).await?;
            Ok(json!({"instance":d.name(),"id":p.id,"removed":true,"confirmed":true}))
        })
        .await
    }

    /// 读取设备报告的精确 Canopus target_id、框架修订和安全模式。构建模块时用此 target_id 指定固件目标。
    #[tool(annotations(read_only_hint = true))]
    async fn canopus_info(&self, Parameters(p): Parameters<Instance>) -> CallToolResult {
        self.on_device(&p.instance,|d|async move {
            let info=d.canopus_info().await?;
            Ok(json!({"instance":d.name(),"target_id":info.target_id,"framework_revision":info.framework_revision,
                "module_count":info.module_count,"safe_mode":info.safe_mode,"safe_mode_reason":info.safe_mode_reason,"error_code":info.error_code}))
        }).await
    }

    /// 列出模块及当前状态，enabled 为 null 表示启用状态未知。
    #[tool(annotations(read_only_hint = true))]
    async fn canopus_list(&self, Parameters(p): Parameters<Instance>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            Ok(json!({"instance":d.name(),"modules":d.canopus_modules().await?}))
        })
        .await
    }

    /// 对一个模块执行启用、禁用、激活、回滚或取消待生效切换。检查 confirmed 与 reboot_required，不自动重启。
    #[tool(annotations(destructive_hint = true))]
    async fn canopus_manage(&self, Parameters(p): Parameters<ModuleChange>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            let result = match p.action {
                ModuleAction::Enable => d.set_module_enabled(&p.id, true).await?,
                ModuleAction::Disable => d.set_module_enabled(&p.id, false).await?,
                ModuleAction::Activate => d.activate_module(&p.id).await?,
                ModuleAction::Rollback => d.rollback_module(&p.id, false).await?,
                ModuleAction::CancelPending => d.rollback_module(&p.id, true).await?,
            };
            let mut receipt = accepted(Receipt::Canopus(result));
            receipt["instance"] = json!(d.name());
            Ok(receipt)
        })
        .await
    }

    /// 请求移除模块并读回状态。若等待重启，confirmed 会保留为 false。
    #[tool(annotations(destructive_hint = true))]
    async fn canopus_uninstall(&self, Parameters(p): Parameters<Identifier>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            let mut receipt = accepted(Receipt::Canopus(d.remove_module(&p.id).await?));
            receipt["instance"] = json!(d.name());
            Ok(receipt)
        })
        .await
    }
}
