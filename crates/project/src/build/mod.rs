//! A successful process exit alone is never a build result. Providers must
//! validate fresh outputs before they can be published to the destination.
use crate::{
    self as project, ProjectKind,
    toolchain::{self, ToolchainRequest},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{fs::File, path::PathBuf};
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
    /// Defaults to dist/ for built-in providers. Custom commands keep their own output.
    pub output_dir: Option<PathBuf>,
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
    request.toolchain = toolchain::validate(request.toolchain).await?;
    if request.toolchain.project.kind == ProjectKind::Canopus {
        request.toolchain = request.toolchain.with_defaults();
    }
    let lock = project::writer(&request.toolchain.project.root)?;
    let artifact = build_resolved(&request, lock).await.with_context(|| {
        format!(
            "构建 {}（{}）",
            request.toolchain.project.entry.display(),
            request.profile
        )
    })?;
    Ok(vec![artifact])
}

async fn build_resolved(request: &BuildRequest, lock: File) -> Result<Artifact> {
    let kind = request.toolchain.project.kind;
    ensure!(
        request
            .output_dir
            .as_ref()
            .is_none_or(|p| !p.as_os_str().is_empty()),
        "请指定输出目录"
    );
    ensure!(
        kind == ProjectKind::Watchface || request.watchface_id.is_none(),
        "只有表盘工程可指定 watchface_id"
    );
    if kind == ProjectKind::QuickApp {
        ensure!(
            request.target.is_none(),
            "快应用由 manifest.json 声明设备类型，不单独指定构建目标"
        );
        return quick_app::build(request).await;
    }
    ensure!(request.profile == "release", "此工具链仅提供 release 构建");
    let out = match &request.output_dir {
        Some(dir) => std::path::absolute(dir)?,
        None => request.toolchain.project.root.join("dist"),
    };
    if kind == ProjectKind::Watchface {
        let report =
            toolchain::manage::for_project(toolchain::manage::Operation::Check, &request.toolchain)
                .await?;
        report.require_ready()?;
        return watchface::build(request, &out, report.status.path.as_deref(), lock).await;
    }
    let selection = request
        .target
        .as_deref()
        .context("请指定完整的 Canopus 固件目标")?;
    let result = velalab_canopus::compile(request.toolchain.canopus(), selection, &out).await?;
    Ok(Artifact {
        path: result.path,
        kind,
        target: result.target,
    })
}
