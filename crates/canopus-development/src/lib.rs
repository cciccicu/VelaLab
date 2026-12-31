//! Cross-version Canopus development for a selected stock-firmware device.
//! Building, fetching and installing a Manager are separate operations.
mod activate;
mod develop;
mod developer;
mod download;
mod manager;
mod module;
mod observe;
mod open;
mod project;
mod release;
mod services;
mod target;

pub use activate::Channel;
use anyhow::Result;
use clap::Subcommand;
pub use develop::Develop;
pub use project::Project;
use serde_json::{Value, json};
pub use target::Target;
#[cfg(test)]
use velalab_emulator::Host;

#[cfg(test)]
#[derive(clap::Parser)]
struct Args {
    instance: String,
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand, serde::Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub enum Action {
    /// 按设备固件解析目标，不下载或启动设备
    Resolve,
    /// 读取运行中的服务和模块
    Probe,
    /// 分别检查应用、表盘和客户机服务
    CheckServices,
    /// 比对已安装的管理器
    CheckManager { channel: activate::Channel },
    /// 下载并核对社区版管理器
    Fetch,
    /// 安装社区版管理器
    InstallCommunity,
    /// 安装已在本地构建的开发版管理器
    InstallDeveloper,
    /// 向开发版管理器部署模块包
    Deploy { path: std::path::PathBuf },
    /// 打开已激活模块的界面
    Open { module: String },
    /// 按当前运行的目标构建模块
    Build(project::Project),
    /// 准备工程工具和开发版管理器，不安装或启动
    PrepareProject(develop::Develop),
    /// 构建、部署并激活新模块
    Develop(develop::Develop),
    /// 选择并运行已安装的管理器
    Resume { channel: activate::Channel },
    /// 从源码或已有资源构建开发版管理器
    PrepareDeveloper {
        /// 使用本地已编译的资源目录
        #[arg(long)]
        resources: Option<std::path::PathBuf>,
    },
}

/// An incomplete workflow carries its completed stages and any device acknowledgement.
#[derive(Debug)]
pub struct Failure {
    pub cause: velalab_emulator::OperationError,
    pub report: Value,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.cause.fmt(f)
    }
}
impl std::error::Error for Failure {}

impl Failure {
    fn at(mut report: Value, error: anyhow::Error) -> Self {
        if let Some(failure) = error.downcast_ref::<velalab_emulator::install::Failure>() {
            report["failure"] = json!(failure);
        }
        Self {
            cause: velalab_emulator::OperationError::classify(&error),
            report,
        }
    }
}

impl From<anyhow::Error> for Failure {
    fn from(error: anyhow::Error) -> Self {
        Self::at(json!({}), error)
    }
}

pub async fn execute(device: &velalab_emulator::Device, action: Action) -> Result<Value, Failure> {
    let target = Target::resolve(device)?;
    let result = match action {
        Action::Resolve => {
            let mut result = json!(target);
            if let Some(note) = developer::resource_note(&target) {
                result["pinned_resource_note"] = json!(note);
            }
            result
        }
        Action::Fetch => {
            let file = release::fetch(&target).await?;
            json!({"target": target, "bytes": file.bytes.len(), "package": file})
        }
        Action::PrepareDeveloper { resources } => {
            let file = developer::prepare(&target, resources, None).await?;
            json!({"target": target, "bytes": file.bytes.len(), "package": file})
        }
        Action::InstallCommunity => {
            let session = device.session()?;
            manager::install(&session, &release::fetch(&target).await?.bytes, None).await?
        }
        Action::InstallDeveloper => {
            let session = device.session()?;
            manager::install(&session, &developer::load(&target)?.bytes, None).await?
        }
        Action::Resume { channel } => {
            activate::resume(&device.session()?, &target, channel, None).await?
        }
        Action::Build(project) => json!(project.build(&device.session()?, &target).await?),
        Action::PrepareProject(request) => request.prepare_project(&target).await?,
        Action::Develop(request) => request.run(&device.session()?, &target).await?,
        Action::Deploy { path } => {
            json!(module::deploy(&device.session()?, &target, &path, None).await?)
        }
        Action::Open { module } => open::navigate(&device.session()?, &target, &module).await?,
        Action::CheckManager { channel } => {
            let (id, expected) = channel.expected(&target)?;
            manager::check(&device.session()?, id, &expected).await?
        }
        Action::CheckServices => json!(services::check(&device.session()?).await),
        Action::Probe => {
            let session = device.session()?;
            let status = session.canopus_status().await?;
            let matches = status
                .supervisor
                .as_ref()
                .and_then(|s| s.target_id.as_ref())
                .map(|id| *id == target.target_id);
            json!({
                "session": session.id(), "expected": target,
                "target_matches": matches, "status": status
            })
        }
    };
    Ok(result)
}

/// Read both independent paired services, even when the first returns an
/// error. An empty app registry is not proof that the list is responsive on
/// this fixture: PulsePad and one Manager must already have been installed.
#[cfg(test)]
#[tokio::test]
#[ignore = "requires the paired can10dev fixture on 3.1.33 with PulsePad and a Manager"]
async fn live_paired_lists() -> Result<()> {
    use anyhow::ensure;

    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let device = Host::at_root(&root)?.device("can10dev")?;
    let target = Target::resolve(&device)?;
    ensure!(
        target.board == "o66" && target.target_id == "xiaomi-band-10-3.1.33",
        "请使用手环 10 的 3.1.33 实例"
    );
    let report = services::check(&device.session()?).await;
    println!("{}", serde_json::to_string(&report)?);
    report.require_paired_fixture()
}

#[test]
fn errors_preserve_readback_and_prior_steps() {
    use velalab_emulator::install::{Failure, ReadbackFailure};
    let report = json!({"tap":{"sent":true}, "confirmed":false});
    let ack = ReadbackFailure {
        id: "lab_water".into(),
        reboot_required: Some(true),
        reason: "readback timeout".into(),
    };
    let failure = Failure::from(anyhow::Error::new(ack));
    let error = anyhow::Error::new(failure).context("module install");
    let result = crate::Failure::at(report, error);
    let report = result.report;
    assert_eq!(report["tap"]["sent"], true);
    assert_eq!(report["confirmed"], false);
    assert_eq!(
        result.cause.code,
        velalab_emulator::ErrorCode::ReadbackFailed
    );
    let receipt = &report["failure"]["receipt"]["Readback"];
    assert_eq!(receipt["id"], "lab_water");
    assert_eq!(receipt["reboot_required"], true);
    let ordinary = crate::Failure::from(anyhow::anyhow!("no reply"));
    assert!(ordinary.report.get("failure").is_none());
    assert_eq!(ordinary.cause.message, "no reply");
}
