use super::{Target, receipt, yes_no};
use anyhow::Result;
use clap::Subcommand;
use emulator::install::ResourceKind;
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum Command {
    /// 跨版本开发、准备管理器、构建和部署新模块
    #[command(subcommand)]
    Dev(velalab_canopus_development::Action),
    /// 安装 Canopus 模块
    Install {
        file: PathBuf,
        /// 显示完整包信息和设备回执
        #[arg(long)]
        details: bool,
    },
    /// 查看安装资源、环境、Supervisor 应答和模块状态
    Status {
        /// 显示 Supervisor 协议参数和完整模块状态
        #[arg(long)]
        details: bool,
    },
    /// 启用模块
    Enable { id: String },
    /// 禁用模块
    Disable { id: String },
    /// 请求激活模块
    Activate { id: String },
    /// 切换到另一代模块，可能启用之前取消的更新
    SwitchGeneration { id: String },
    /// 取消待生效的版本切换
    CancelPending { id: String },
    /// 移除模块
    Remove { id: String },
}

impl Command {
    pub(super) async fn run(self, target: Target<'_>, json: bool) -> Result<()> {
        let result = match self {
            Self::Dev(action) => {
                return match velalab_canopus_development::execute(&target.device()?, action).await {
                    Ok(report) => crate::report::show(json, &report),
                    Err(failure) => {
                        if failure.report.as_object().is_some_and(|r| !r.is_empty()) {
                            crate::report::show(json, &failure.report)?;
                        }
                        Err(failure.into())
                    }
                };
            }
            Self::Install { file, details } => {
                return target
                    .install(ResourceKind::Canopus, file, false, details, json)
                    .await;
            }
            Self::Status { details } => {
                let value = target.session()?.canopus_status().await?;
                if details {
                    return crate::report::show(json, &value);
                }
                if json {
                    use serde_json::json;
                    let supervisor = value.supervisor.as_ref().map(|info| {
                        json!({
                            "target_id": info.target_id,
                            "framework_revision": info.framework_revision,
                            "module_count": info.module_count,
                            "safe_mode": info.safe_mode,
                            "error_code": info.error_code
                        })
                    });
                    let modules =
                        value.modules.as_ref().map(|modules| {
                            modules.iter().map(|m| {
                            json!({
                                "id": m.id, "version": m.version, "state_name": m.state_name,
                                "enabled": m.enabled, "update_pending": m.update_pending,
                                "activation_error": m.activation_error
                            })
                        }).collect::<Vec<_>>()
                        });
                    return crate::json(&json!({
                        "environment": value.environment, "supervisor": supervisor,
                        "modules": modules, "issues": value.issues
                    }));
                }
                return status(value);
            }
            Self::Enable { id } => target.session()?.set_module_enabled(&id, true).await?,
            Self::Disable { id } => target.session()?.set_module_enabled(&id, false).await?,
            Self::Activate { id } => target.session()?.activate_module(&id).await?,
            Self::SwitchGeneration { id } => {
                target.session()?.switch_module_generation(&id).await?
            }
            Self::CancelPending { id } => target.session()?.cancel_pending_module(&id).await?,
            Self::Remove { id } => target.session()?.remove_module(&id).await?,
        };
        if json {
            return crate::json(&serde_json::json!({
                "id":result.id,"confirmed":result.confirmed,"reboot_required":result.reboot_required
            }));
        }
        println!(
            "{}  {}",
            result.id,
            receipt(
                emulator::install::InstallStatus::from_ack(result.confirmed),
                result.reboot_required == Some(true)
            )
        );
        Ok(())
    }
}

fn status(summary: emulator::CanopusStatus) -> Result<()> {
    super::issues(summary.issues);
    if let Some(state) = summary.environment {
        if state.installers.is_empty() {
            println!("市场表盘中未发现 Supervisor 资源");
        }
        for (face, targets) in state.installers {
            println!("表盘 {face} 携带  {}", targets.join("  "));
        }
        println!(
            "/dev/canopus  {}",
            if state.device_node {
                "存在"
            } else {
                "不存在，尚未观察到 Supervisor 运行节点"
            }
        );
        println!(
            "/data/canopus  {}",
            if state.data_directory {
                "存在"
            } else {
                "不存在"
            }
        );
        if let Some(bytes) = state.registry_bytes {
            println!("注册表  {bytes} B");
        }
        for dir in state.module_data {
            println!("模块数据  {dir}");
        }
        for dir in state.resources {
            println!("模块资源  {dir}");
        }
        for file in state.inbox {
            println!("收件箱  {file}");
        }
    }
    if let Some(info) = summary.supervisor {
        println!(
            "编译目标  {}\n框架修订  {}\n模块数量  {}\n安全模式  {}",
            info.target_id.as_deref().unwrap_or("未知"),
            info.framework_revision,
            info.module_count,
            yes_no(Some(info.safe_mode))
        );
        if info.error_code != 0 {
            println!("Supervisor 最近错误码  {}", info.error_code);
        }
    }
    if let Some(modules) = summary.modules {
        crate::table(
            &["模块", "版本", "状态", "已启用", "待更新", "激活错误码"],
            modules
                .into_iter()
                .map(|m| {
                    vec![
                        m.id,
                        m.version.to_string(),
                        m.state_name,
                        yes_no(m.enabled),
                        yes_no(Some(m.update_pending)),
                        m.activation_error.to_string(),
                    ]
                })
                .collect(),
        )?;
    }
    Ok(())
}
