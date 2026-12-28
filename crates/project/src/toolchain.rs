//! Build providers and shared toolchain management.
pub mod manage;
use crate::{self as project, Project, ProjectKind};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use velalab_canopus::sdk;
pub use velalab_canopus::{
    Target as CanopusTarget,
    sdk::{check_canopus_sdk, install_canopus_sdk},
};
pub use velalab_toolchain::ToolchainStatus;
use velalab_toolchain::{aiot, easyface, status};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolchainRequest {
    pub project: Project,
    /// Explicit provider. Examples: aiot, canopus, rust, easyface.
    pub provider: String,
    pub version: Option<String>,
    pub path: Option<PathBuf>,
}

impl ToolchainRequest {
    pub(crate) fn canopus(&self) -> sdk::Request<'_> {
        sdk::Request {
            entry: &self.project.entry,
            version: self.version.as_deref(),
            path: self.path.as_deref(),
        }
    }
}

pub async fn canopus_targets(request: &ToolchainRequest) -> Result<Vec<CanopusTarget>> {
    let request = resolve(request).await?;
    anyhow::ensure!(
        request.provider == "canopus",
        "仅 Canopus 工程有固件构建计划"
    );
    sdk::targets(request.canopus()).await
}

pub async fn check(request: &ToolchainRequest) -> Result<ToolchainStatus> {
    let request = resolve(request).await?;
    check_resolved(&request).await.with_context(|| {
        format!(
            "检查 {} 工具链（{}）",
            request.provider,
            request.project.entry.display()
        )
    })
}

pub async fn install(request: &ToolchainRequest) -> Result<ToolchainStatus> {
    let request = resolve(request).await?;
    let _lock = project::writer(&request.project.root)?;
    install_resolved(&request).await.with_context(|| {
        format!(
            "安装 {} 工具链（{}）",
            request.provider,
            request.project.entry.display()
        )
    })
}

// Recheck even when a Rust caller constructs the public Project manually.
pub(super) async fn resolve(request: &ToolchainRequest) -> Result<ToolchainRequest> {
    let mut request = request.clone();
    tokio::task::spawn_blocking(move || {
        let entry = project::absolute(&request.project.entry)?;
        let actual = project::from_entry(&entry)
            .with_context(|| format!("无效的工程入口 {}", entry.display()))?;
        ensure!(
            actual.kind == request.project.kind
                && actual.root == project::absolute(&request.project.root)?,
            "工程根目录或类型与 {} 不符",
            entry.display()
        );
        ensure!(
            matches!(
                (actual.kind, request.provider.as_str()),
                (ProjectKind::QuickApp, "aiot")
                    | (ProjectKind::Canopus, "canopus")
                    | (ProjectKind::Watchface, "rust" | "easyface")
            ),
            "工程 {:?} 不支持 provider {:?}，请显式选择匹配的工具链",
            actual.kind,
            request.provider
        );
        request.project = actual;
        Ok(request)
    })
    .await?
}

pub(crate) async fn check_resolved(request: &ToolchainRequest) -> Result<ToolchainStatus> {
    match request.provider.as_str() {
        "aiot" => {
            aiot::check(
                &request.project.root,
                request.version.as_deref(),
                request.path.as_deref(),
            )
            .await
        }
        "canopus" => sdk::check(request.canopus()).await,
        "easyface" => easyface(request.version.as_deref(), request.path.as_deref()),
        "rust" => {
            // Reports linkage, not the result of compiling any particular face.
            let mut missing = Vec::new();
            if request.path.is_some() {
                missing.push("Rust 表盘编译器随库链接，不能指定可执行文件".into());
            }
            let version = env!("CARGO_PKG_VERSION");
            if request.version.as_ref().is_some_and(|v| v != version) {
                missing.push(format!(
                    "内置 Rust 接口版本为 {version}，请使用匹配版本的 VelaLab"
                ));
            }
            Ok(status(None, Some(version.into()), missing))
        }
        provider => bail!("不支持的工具链 {provider:?}"),
    }
}

async fn install_resolved(request: &ToolchainRequest) -> Result<ToolchainStatus> {
    let current = check_resolved(request).await?;
    if current.ready {
        return Ok(current);
    }
    match request.provider.as_str() {
        "aiot" => {
            ensure!(request.path.is_none(), "不能覆盖外部 Toolkit");
            aiot::managed::install(
                Some(&request.project.root),
                request.version.as_deref(),
                false,
            )
            .await?
        }
        "canopus" => sdk::install(request.canopus()).await?,
        // These providers have no downloadable package. Never substitute one
        // for the other or run a closed compiler as an installation probe.
        _ => return Ok(current),
    }
    check_resolved(request).await
}
