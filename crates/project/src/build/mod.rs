//! A successful process exit alone is never a build result. Providers must
//! validate fresh outputs before they can be published to the destination.
use crate::{
    self as project, ProjectKind,
    toolchain::{self, ToolchainRequest},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use velalab_toolchain::paths::publish;

mod options;
pub use options::{BuildOptions, Targets, targets};
mod quick_app;
mod watchface;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildRequest {
    pub toolchain: ToolchainRequest,
    pub profile: String,
    pub target: Option<String>,
    pub output_dir: PathBuf,
    pub watchface_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Artifact {
    pub path: PathBuf,
    pub kind: ProjectKind,
    pub target: Option<String>,
}

pub async fn build(request: &BuildRequest) -> Result<Vec<Artifact>> {
    let mut request = request.clone();
    request.toolchain = toolchain::resolve(&request.toolchain).await?;
    let _lock = project::writer(&request.toolchain.project.root)?;
    build_resolved(&request).await.with_context(|| {
        format!(
            "构建 {}（{}，{}）",
            request.toolchain.project.entry.display(),
            request.toolchain.provider,
            request.profile
        )
    })
}

async fn build_resolved(request: &BuildRequest) -> Result<Vec<Artifact>> {
    let kind = request.toolchain.project.kind;
    ensure!(!request.output_dir.as_os_str().is_empty(), "请指定输出目录");
    ensure!(
        kind == ProjectKind::Watchface || request.watchface_id.is_none(),
        "只有表盘工程可指定 watchface_id"
    );
    match kind {
        ProjectKind::QuickApp => ensure!(
            matches!(request.profile.as_str(), "debug" | "release"),
            "快应用 profile 应为 debug 或 release"
        ),
        _ => ensure!(request.profile == "release", "此工具链仅提供 release 构建"),
    }
    let status = toolchain::check_resolved(&request.toolchain).await?;
    ensure!(
        status.ready,
        "工具链未就绪，请先检查或显式安装。{}",
        status.missing.join("；")
    );
    let out = std::path::absolute(&request.output_dir)?;
    let artifact = match kind {
        ProjectKind::QuickApp => quick_app::build(request, &out, &status).await?,
        ProjectKind::Canopus => {
            let selection = request
                .target
                .as_deref()
                .context("请指定完整的 Canopus 固件目标")?;
            let result =
                velalab_canopus::compile(request.toolchain.canopus(), selection, &out, &status)
                    .await?;
            Artifact {
                path: result.path,
                kind,
                target: result.target,
            }
        }
        ProjectKind::Watchface => watchface::build(request, &out, status.path.as_deref()).await?,
    };
    Ok(vec![artifact])
}
