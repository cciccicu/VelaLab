//! Project-derived defaults shared by interactive and programmatic clients.
use super::BuildRequest;
use crate::{
    ProjectKind, SelectionError, select_project_async,
    toolchain::{self, CanopusTarget, ToolchainRequest},
};
use anyhow::{Result, bail, ensure};
use std::path::PathBuf;
use velalab_watchface::TargetCapabilities;

#[derive(Default)]
pub struct BuildOptions {
    pub release: bool,
    pub target: Option<String>,
    pub watchface_compiler: Option<String>,
    pub watchface_id: Option<String>,
    pub output_dir: Option<PathBuf>,
    pub tool_version: Option<String>,
    pub tool_path: Option<PathBuf>,
}

impl BuildOptions {
    pub async fn resolve(self, path: PathBuf) -> Result<BuildRequest> {
        let project = select_project_async(path).await?;
        let kind = project.kind;
        let config = project.config.as_ref();
        ensure!(
            kind == ProjectKind::Watchface
                || (self.watchface_id.is_none() && self.watchface_compiler.is_none()),
            "id 和 compiler 仅适用于表盘构建"
        );
        let mut target = self.target;
        let mut watchface_id = self.watchface_id;
        let provider = match kind {
            ProjectKind::QuickApp => "aiot",
            ProjectKind::Canopus => {
                target = target.or_else(|| config.and_then(|c| c.target.clone()));
                "canopus"
            }
            ProjectKind::Watchface => {
                watchface_id = watchface_id.or_else(|| config.and_then(|c| c.id.clone()));
                ensure!(watchface_id.is_some(), SelectionError::MissingWatchfaceId);
                target = target.or_else(|| config.and_then(|c| c.target.clone()));
                self.watchface_compiler.as_deref().unwrap_or("rust")
            }
        };
        let toolchain = ToolchainRequest {
            project,
            provider: provider.into(),
            version: self.tool_version,
            path: self.tool_path,
        };
        if kind == ProjectKind::Canopus && target.is_none() {
            let available = toolchain::canopus_targets(&toolchain).await?;
            match available.as_slice() {
                [only] => target = Some(only.target_id.clone()),
                [] => bail!("当前 SDK 没有适用于此工程的固件目标"),
                _ => bail!(SelectionError::MultipleTargets(
                    available.into_iter().map(|t| t.target_id).collect()
                )),
            }
        }
        let profile = if kind == ProjectKind::QuickApp && !self.release {
            "debug"
        } else {
            "release"
        };
        Ok(BuildRequest {
            toolchain,
            profile: profile.into(),
            target,
            output_dir: self.output_dir,
            watchface_id,
        })
    }
}

pub enum Targets {
    Watchface(Vec<TargetCapabilities>),
    Canopus(Vec<CanopusTarget>),
    CanopusSdk(Vec<String>),
}

/// Project-specific targets or, when only a kind is supplied, the full catalog.
pub async fn targets(
    path: Option<PathBuf>,
    kind: Option<ProjectKind>,
    version: Option<String>,
    tool_path: Option<PathBuf>,
) -> Result<Targets> {
    let project = match path {
        Some(path) => Some(select_project_async(path).await?),
        None => None,
    };
    let kind = kind
        .or_else(|| project.as_ref().map(|p| p.kind))
        .ok_or(SelectionError::MissingKind)?;
    ensure!(
        project.as_ref().is_none_or(|p| p.kind == kind),
        "工程类型与指定目标类型不符"
    );
    match kind {
        ProjectKind::Watchface => {
            ensure!(
                tool_path.is_none() && version.is_none(),
                "内置表盘目标无需指定 SDK"
            );
            let items = match project {
                Some(p) => {
                    tokio::task::spawn_blocking(move || {
                        velalab_watchface::project_targets(&p.entry)
                    })
                    .await??
                }
                None => velalab_watchface::targets()?,
            };
            Ok(Targets::Watchface(items))
        }
        ProjectKind::Canopus => {
            if let Some(project) = project {
                let request = ToolchainRequest {
                    project,
                    provider: "canopus".into(),
                    version,
                    path: tool_path,
                };
                Ok(Targets::Canopus(
                    toolchain::canopus_targets(&request).await?,
                ))
            } else {
                let status =
                    toolchain::check_canopus_sdk("c", version.as_deref(), tool_path.as_deref())
                        .await?;
                let ids = status
                    .canopus
                    .map(|sdk| sdk.sdk_target_ids)
                    .unwrap_or_default();
                ensure!(
                    !ids.is_empty(),
                    "未找到可用的 Canopus SDK 目标。{}",
                    status.missing.join("，")
                );
                Ok(Targets::CanopusSdk(ids))
            }
        }
        ProjectKind::QuickApp => bail!("快应用的目标由工程 manifest.json 中的 deviceTypeList 指定"),
    }
}
