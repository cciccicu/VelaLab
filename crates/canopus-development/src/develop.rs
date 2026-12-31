//! A deliberately explicit first run. Preserve every acknowledgement if
//! a later step fails. Existing modules require a separate update decision.
use super::{activate, developer, manager, module, project::Project, target::Target};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::path::PathBuf;
use velalab_emulator::{Session, install::InstallStatus};
use velalab_project::toolchain::CanopusTarget;

#[derive(serde::Deserialize, clap::Args)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Develop {
    #[command(flatten)]
    #[serde(flatten)]
    pub project: Project,
    /// 本地开发版管理器资源目录，仅在没有缓存时使用
    #[arg(long)]
    pub resources: Option<PathBuf>,
    /// 按工程选择准备缺失的工具和 SDK
    #[arg(long)]
    #[serde(default)]
    pub prepare_tools: bool,
}

impl Develop {
    // No Session here. A matching instance AP is enough to cache tools
    // and a Manager, never to establish a running Supervisor or deploy.
    pub(super) async fn prepare_project(self, target: &Target) -> Result<Value, crate::Failure> {
        let mut report = json!({
            "target": target,
            "target_source": "instance_ap",
            "supervisor_target": null,
            "prepared": false
        });
        match self.prepare(target, &mut report).await {
            Ok(_) => report["prepared"] = json!(true),
            Err(error) => return Err(crate::Failure::at(report, error)),
        }
        Ok(report)
    }

    async fn prepare(
        &self,
        target: &Target,
        report: &mut Value,
    ) -> Result<(CanopusTarget, developer::Developer)> {
        // Reject an unsupported project, explicit target or SDK before any
        // watchface installation. Resolve again after the live CPC2 check.
        let tools = self.project.tools(target, self.prepare_tools).await?;
        report["tools"] = json!(tools);
        tools
            .require_ready()
            .context("需先准备所选模块 SDK 与工具")?;
        let (plan, initial) = self.project.resolve(target).await?;
        report["project"] = json!(initial);
        report["module_plan"] = json!({"selection": plan.target, "output_dir": plan.output_dir});
        let face = developer::prepare(target, self.resources.clone(), Some(tools)).await?;
        report["package"] = json!(face);
        Ok((initial, face))
    }

    pub(super) async fn run(
        self,
        session: &Session,
        target: &Target,
    ) -> Result<Value, crate::Failure> {
        let mut report =
            json!({"session": session.id(), "target": target.target_id, "active": false});
        if let Some(note) = target.startup_note {
            report["startup_note"] = json!(note);
        }
        if let Err(error) = self.steps(session, target, &mut report).await {
            return Err(crate::Failure::at(report, error));
        }
        Ok(report)
    }

    async fn steps(self, session: &Session, target: &Target, report: &mut Value) -> Result<()> {
        // A first run needs both services. Check them before potentially
        // downloading a toolchain or spending minutes building a Manager.
        let boot = manager::boot_generation(session).await?;
        report["boot_generation"] = json!(boot);
        let guest = session
            .guest_info(3)
            .await
            .context("首次开发运行需要 Guest Tools 核验表盘和前台控件，尚未准备工具或安装表盘")?;
        report["guest"] = json!(guest);
        let faces = session.watchfaces().await?;
        report["watchface_count"] = json!(faces.len());
        manager::check_channel(&faces, developer::FACE_ID)?;
        manager::check_boot(session, boot)
            .await
            .context("检查后检查开机代次失败，未准备工具或安装表盘")?;
        let (initial, face) = self.prepare(target, report).await?;
        let id = &initial.module_id;
        let version = initial.module_version_code;
        manager::check_boot(session, boot)
            .await
            .context("准备后检查开机代次失败，未安装")?;
        report["manager"] = manager::install(session, &face.bytes, Some(boot)).await?;
        match activate::resume(session, target, activate::Channel::Developer, Some(boot)).await {
            Ok(start) => report["startup"] = start,
            Err(e) => {
                report["startup"] = e.report;
                return Err(e.cause.into());
            }
        }
        ensure!(report["startup"]["confirmed"] == true, "未确认 Supervisor");
        module::require_launch(session, boot, target, &face.sha256)?;
        if let Some(existing) = session
            .canopus_modules()
            .await?
            .into_iter()
            .find(|m| m.id == *id)
        {
            report["existing"] = json!(existing);
            anyhow::bail!("模块 {id} 已存在，未构建或覆盖。更新请显式使用 build 和 deploy");
        }
        let output = self.project.build(session, target).await?;
        report["build"] = json!(output);
        ensure!(
            output.instance_target.module_id == *id
                && output.instance_target.module_version_code == version,
            "工程标识或版本已变化，未部署"
        );
        let [file] = output.artifacts.as_slice() else {
            anyhow::bail!("未构建出唯一的模块包")
        };
        manager::check_boot(session, boot)
            .await
            .context("构建后检查开机代次失败，未部署")?;
        let first = module::FirstInstall {
            project: &initial,
            boot,
        };
        let install = module::deploy(session, target, &file.path, Some(first)).await?;
        report["deploy"] = json!(install);
        ensure!(
            install.installation.status == InstallStatus::Confirmed,
            "未读回目标版本，检查部署回执及重启提示"
        );
        manager::check_boot(session, boot)
            .await
            .context("部署后检查开机代次失败，未启用")?;
        let enabled = session.set_module_enabled(id, true).await?;
        report["enable"] = json!(enabled);
        ensure!(
            enabled.confirmed
                && enabled.observed.is_some_and(|row| row.id == *id
                    && row.version == version
                    && row.enabled == Some(true)
                    && !row.update_pending),
            "未确认模块已启用，检查回执及重启提示"
        );
        // Enable controls boot intent. Develop also explicitly requests
        // activation now, and keeps both independent receipts.
        manager::check_boot(session, boot)
            .await
            .context("启用后检查开机代次失败，未请求激活")?;
        let activation = session.activate_module(id).await?;
        report["activate"] = json!(activation);
        let rows = session.canopus_modules().await?;
        report["modules"] = json!(rows);
        ensure!(
            activation.confirmed && rows.iter().any(|row| module::running(row, id, version)),
            "未确认目标版本已激活，检查实际模块状态和重启提示"
        );
        manager::check_boot(session, boot)
            .await
            .context("激活后检查开机代次失败")?;
        report["active"] = json!(true);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use velalab_emulator::Module;

    #[tokio::test]
    async fn preparation_rejects_an_unrelated_target_before_accessing_tools() -> Result<()> {
        use crate::{Action, Args};
        use clap::Parser;
        use velalab_emulator::Model;
        let target = Target::select(Model::find("q66")?, "4.100.179")?;
        let args = Args::try_parse_from([
            "canopus_dev",
            "offline",
            "prepare-project",
            "missing",
            "--prepare-tools",
            "--target",
            "xiaomi-band-11-4.100.211",
        ])?;
        let Action::PrepareProject(request) = args.action else {
            unreachable!()
        };
        let error = request.prepare_project(&target).await.unwrap_err();
        let report = error.report;
        assert_eq!(report["prepared"], false);
        assert_eq!(report["target_source"], "instance_ap");
        assert!(report["supervisor_target"].is_null());
        assert!(error.cause.message.contains("4.100.211"));
        for step in ["tools", "project", "package", "manager", "build", "deploy"] {
            assert!(report.get(step).is_none());
        }
        Ok(())
    }

    #[test]
    fn enabled_or_pending_packages_are_not_a_successful_first_run() {
        let id = "lab_water";
        let mut row = Module {
            id: id.into(),
            slot: 0,
            version: 1,
            state: 5,
            state_name: "enabled".into(),
            enabled: Some(true),
            lifecycle_class: 0,
            flags: 0,
            has_alternate: false,
            update_pending: false,
            activation_error: 0,
        };
        assert!(!module::running(&row, id, 1));
        row.state = 9;
        row.state_name = "active".into();
        assert!(module::running(&row, id, 1));
        assert!(!module::running(&row, id, 2));
        assert!(!module::running(&row, "other", 1));
        row.update_pending = true;
        assert!(!module::running(&row, id, 1));
        row.update_pending = false;
        row.activation_error = -1;
        assert!(!module::running(&row, id, 1));
    }
}
