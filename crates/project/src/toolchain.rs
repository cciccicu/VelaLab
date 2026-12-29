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
    pub(crate) fn with_defaults(mut self) -> Self {
        (self.version, self.path) = self.tools();
        self
    }

    pub(crate) fn tools(&self) -> (Option<String>, Option<PathBuf>) {
        crate::config::tools(Some(&self.project), self.version.clone(), self.path.clone())
    }

    pub(crate) async fn canopus_targets(self) -> Result<Vec<CanopusTarget>> {
        sdk::targets(self.with_defaults().canopus()).await
    }

    pub(crate) fn canopus(&self) -> sdk::Request<'_> {
        sdk::Request {
            entry: &self.project.entry,
            version: self.version.as_deref(),
            path: self.path.as_deref(),
        }
    }
}

pub async fn canopus_targets(request: &ToolchainRequest) -> Result<Vec<CanopusTarget>> {
    let request = validate(request.clone()).await?;
    anyhow::ensure!(
        request.provider == "canopus",
        "仅 Canopus 工程有固件构建计划"
    );
    request.canopus_targets().await
}

pub async fn check(request: &ToolchainRequest) -> Result<ToolchainStatus> {
    let request = validate(request.clone()).await?;
    if request.project.custom_build_only() && request.path.is_none() && request.version.is_none() {
        return Ok(status(None, None, vec![]));
    }
    let request = request.with_defaults();
    check_resolved(&request).await.with_context(|| {
        format!(
            "检查 {} 工具链（{}）",
            request.provider,
            request.project.entry.display()
        )
    })
}

pub async fn install(request: &ToolchainRequest) -> Result<ToolchainStatus> {
    let request = validate(request.clone()).await?;
    ensure!(
        !request.project.custom_build_only() || request.path.is_some() || request.version.is_some(),
        "工程使用自定义命令，请单独指定要安装的 Toolkit"
    );
    let request = request.with_defaults();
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
pub(super) async fn validate(mut request: ToolchainRequest) -> Result<ToolchainRequest> {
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
        if request.provider == "easyface" {
            ensure!(
                velalab_watchface::EntryFormat::detect(&actual.entry)
                    == Some(velalab_watchface::EntryFormat::Fprj),
                "EasyFace 只接受 .fprj，其他表盘入口请使用 rust"
            );
        }
        request.project = actual;
        Ok(request)
    })
    .await?
}

pub(crate) async fn check_resolved(request: &ToolchainRequest) -> Result<ToolchainStatus> {
    match request.provider.as_str() {
        "aiot" => {
            aiot::check_toolkit(
                Some(&request.project.root),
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
    if request.provider == "aiot" {
        ensure!(request.path.is_none(), "不能覆盖外部 Toolkit");
        aiot::managed::install(request.version.as_deref(), false).await?;
        return aiot::check_toolkit(None, request.version.as_deref(), None).await;
    }
    let current = check_resolved(request).await?;
    if current.ready || request.provider != "canopus" {
        return Ok(current);
    }
    sdk::install(request.canopus()).await?;
    check_resolved(request).await
}
