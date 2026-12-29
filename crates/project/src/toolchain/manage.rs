//! Select development tools before a project exists or infer them from an entry.
use super::{ToolchainRequest, ToolchainStatus};
use crate::{ProjectKind, select_project_async};
use anyhow::{Result, bail, ensure};
use serde::Serialize;
use std::path::{Path, PathBuf};
use velalab_canopus::sdk;
use velalab_toolchain::{aiot, easyface, status};

#[derive(Clone, Copy, PartialEq)]
pub enum Operation {
    Check,
    Install,
    Update,
}

#[derive(Serialize)]
pub struct Installed {
    pub kind: &'static str,
    pub name: &'static str,
    pub versions: Vec<String>,
    pub builtin: bool,
}

fn managed_versions(kind: &str) -> Result<Vec<String>> {
    match kind {
        "quickapp" => aiot::managed::versions(),
        "canopus" => Ok(sdk::managed_versions()?
            .into_iter()
            .map(str::to_owned)
            .collect()),
        _ => bail!("仅可管理 quickapp 和 canopus 的受管版本"),
    }
}

pub fn list() -> Result<Vec<Installed>> {
    Ok(vec![
        Installed {
            kind: "quickapp",
            name: "AIoT Toolkit",
            versions: managed_versions("quickapp")?,
            builtin: false,
        },
        Installed {
            kind: "canopus",
            name: "Canopus SDK",
            versions: managed_versions("canopus")?,
            builtin: false,
        },
        Installed {
            kind: "watchface",
            name: "Rust 表盘编译器",
            versions: vec![env!("CARGO_PKG_VERSION").into()],
            builtin: true,
        },
    ])
}

pub fn remove(kind: &str, version: Option<&str>) -> Result<String> {
    let versions = managed_versions(kind)?;
    ensure!(!versions.is_empty(), "尚未安装受管 {kind}");
    let id = match version {
        Some(id) => id,
        None if versions.len() == 1 => &versions[0],
        None => bail!(
            "已安装多个版本，请指定 {kind} 版本。可用版本为 {}",
            versions.join("、")
        ),
    };
    match kind {
        "quickapp" => aiot::managed::remove(id)?,
        "canopus" => sdk::remove_managed(id)?,
        _ => unreachable!(),
    }
    Ok(id.to_owned())
}

#[derive(Serialize)]
pub struct Report {
    pub kind: String,
    pub custom_build: bool,
    pub external: bool,
    #[serde(flatten)]
    pub status: ToolchainStatus,
}

impl Report {
    pub fn require_ready(&self) -> Result<()> {
        ensure!(
            self.status.ready,
            "{} 环境未就绪\n  {}",
            self.kind,
            self.status.missing.join("\n  ")
        );
        Ok(())
    }
}

pub async fn run(
    operation: Operation,
    project: Option<PathBuf>,
    kind: Option<&str>,
    version: Option<&str>,
    path: Option<&Path>,
    language: Option<&str>,
) -> Result<Report> {
    let project = match project {
        Some(entry) => Some(select_project_async(entry).await?),
        None => None,
    };
    let actual = project.as_ref().map(|p| p.kind);
    let kind = kind
        .or_else(|| actual.map(|k| k.as_str()))
        .ok_or(crate::SelectionError::MissingKind)?;
    let expected = match kind {
        "quickapp" => ProjectKind::QuickApp,
        "watchface" | "easyface" => ProjectKind::Watchface,
        "canopus" => ProjectKind::Canopus,
        _ => bail!("未知类型 {kind}，请使用 quickapp、watchface、canopus 或 easyface"),
    };
    ensure!(
        actual.is_none_or(|k| k == expected),
        "所选工程与 {kind} 不匹配"
    );
    if let Some(lang) = language {
        ensure!(
            kind == "canopus" && project.is_none(),
            "仅未指定工程的 canopus 可选择语言"
        );
        ensure!(
            matches!(lang, "c" | "rust"),
            "Canopus 编译语言应为 c 或 rust"
        );
    }
    if kind == "quickapp"
        && project
            .as_ref()
            .is_some_and(crate::Project::custom_build_only)
        && version.is_none()
        && path.is_none()
    {
        ensure!(
            operation == Operation::Check,
            "工程使用自定义命令。如需管理共享 Toolkit，请单独指定 quickapp 类型并省略工程路径"
        );
        return Ok(Report {
            kind: kind.to_owned(),
            custom_build: true,
            external: false,
            status: status(None, None, vec![]),
        });
    }
    let (version, path) = crate::config::tools(
        project.as_ref(),
        version.map(str::to_owned),
        path.map(Path::to_owned),
    );
    let version = version.as_deref();
    let path = path.as_deref();
    ensure!(
        operation != Operation::Update || path.is_none(),
        "不能更新指定路径的外部工具"
    );
    let status = match kind {
        "quickapp" => {
            if operation == Operation::Check {
                aiot::check_toolkit(project.as_ref().map(|p| p.root.as_path()), version, path)
                    .await?
            } else {
                ensure!(path.is_none(), "不能覆盖外部 Toolkit，请单独检查已有工具");
                aiot::managed::install(version, operation == Operation::Update).await?;
                aiot::check_toolkit(None, version, None).await?
            }
        }
        "canopus" => {
            let selected = if operation == Operation::Update {
                Some(sdk::update_managed(version).await?)
            } else {
                path.map(Path::to_owned)
            };
            if let Some(project) = project {
                let req = ToolchainRequest {
                    project,
                    provider: "canopus".into(),
                    version: version.map(str::to_owned),
                    path: selected,
                };
                if operation == Operation::Install {
                    super::install(&req).await?
                } else {
                    super::check(&req).await?
                }
            } else {
                let lang = language.unwrap_or("c");
                if operation == Operation::Install {
                    sdk::install_canopus_sdk(lang, version, selected.as_deref()).await?
                } else {
                    sdk::check_canopus_sdk(lang, version, selected.as_deref()).await?
                }
            }
        }
        "watchface" => {
            let installed = env!("CARGO_PKG_VERSION");
            ensure!(
                path.is_none()
                    && version.is_none_or(|v| v == installed)
                    && operation != Operation::Update,
                "内置表盘编译器 {installed} 随 VelaLab 更新"
            );
            status(None, Some(installed.into()), vec![])
        }
        "easyface" => {
            ensure!(
                operation == Operation::Check,
                "EasyFace 由用户提供，请指定 Compiler.exe 路径进行检查"
            );
            easyface(version, path)?
        }
        _ => unreachable!(),
    };
    Ok(Report {
        kind: kind.to_owned(),
        custom_build: false,
        external: kind == "easyface" || path.is_some(),
        status,
    })
}
