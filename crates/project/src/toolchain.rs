//! Build providers and shared toolchain management.
pub mod manage;
use crate::{self as project, Project, ProjectKind};
use anyhow::{Context, Result, ensure};
use manage::{Operation, Report};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use velalab_canopus::sdk;
pub use velalab_canopus::{
    Target as CanopusTarget,
    sdk::{check_canopus_sdk, install_canopus_sdk},
};
pub use velalab_toolchain::{Source, ToolchainStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Aiot,
    Rust,
    Canopus,
    EasyFace,
}

impl Provider {
    pub fn kind(self) -> &'static str {
        match self {
            Self::Aiot => "quickapp",
            Self::Rust => "watchface",
            Self::Canopus => "canopus",
            Self::EasyFace => "easyface",
        }
    }

    fn validate(self, project: &Project) -> Result<()> {
        let expected = match self {
            Self::Aiot => ProjectKind::QuickApp,
            Self::Rust | Self::EasyFace => ProjectKind::Watchface,
            Self::Canopus => ProjectKind::Canopus,
        };
        ensure!(
            project.kind == expected,
            "所选工程与 {} 不匹配",
            self.kind()
        );
        if self == Self::EasyFace {
            require_fprj(project)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolchainRequest {
    pub project: Project,
    pub provider: Provider,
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
        request.provider == Provider::Canopus,
        "仅 Canopus 工程有固件构建计划"
    );
    request.canopus_targets().await
}

pub async fn check(request: &ToolchainRequest) -> Result<Report> {
    let request = validate(request.clone()).await?;
    manage::for_project(Operation::Check, &request).await
}

pub async fn install(request: &ToolchainRequest) -> Result<Report> {
    let request = validate(request.clone()).await?;
    manage::for_project(Operation::Install, &request).await
}

fn require_fprj(project: &Project) -> Result<()> {
    use velalab_watchface::EntryFormat;
    ensure!(
        EntryFormat::detect(&project.entry) == Some(EntryFormat::Fprj),
        "EasyFace 只接受 .fprj，其他表盘入口请使用 rust"
    );
    Ok(())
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
        request.provider.validate(&actual)?;
        request.project = actual;
        Ok(request)
    })
    .await?
}
