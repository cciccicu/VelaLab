//! Select development tools before a project exists or infer them from an entry.
use super::{Provider, Source, ToolchainRequest, ToolchainStatus};
use crate::{Project, select_project_async};
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use std::path::{Path, PathBuf};
use velalab_canopus::sdk;
use velalab_quickapp as aiot;
use velalab_toolchain::{easyface, status};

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
        "easyface" => easyface::versions(),
        "canopus" => Ok(sdk::managed_versions()?
            .into_iter()
            .map(str::to_owned)
            .collect()),
        _ => bail!("仅可管理 quickapp、canopus 和 easyface 的受管版本"),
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
        Installed {
            kind: "easyface",
            name: "EasyFace",
            versions: managed_versions("easyface")?,
            builtin: false,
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
        "easyface" => easyface::remove(id)?,
        _ => unreachable!(),
    }
    Ok(id.to_owned())
}

#[derive(Serialize)]
pub struct Report {
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canopus: Option<sdk::Details>,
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
    let kind = kind
        .or_else(|| project.as_ref().map(|p| p.kind.as_str()))
        .ok_or(crate::SelectionError::MissingKind)?;
    let provider = match kind {
        "quickapp" => Provider::Aiot,
        "watchface" => Provider::Rust,
        "easyface" => Provider::EasyFace,
        "canopus" => Provider::Canopus,
        _ => bail!("未知类型 {kind}，请使用 quickapp、watchface、canopus 或 easyface"),
    };
    if let Some(p) = &project {
        provider.validate(p)?;
    }
    if language.is_some() {
        ensure!(
            provider == Provider::Canopus && project.is_none(),
            "仅未指定工程的 canopus 可选择语言"
        );
    }
    execute(
        operation,
        provider,
        project.as_ref(),
        version,
        path,
        language,
    )
    .await
}

pub(crate) async fn for_project(
    operation: Operation,
    request: &ToolchainRequest,
) -> Result<Report> {
    execute(
        operation,
        request.provider,
        Some(&request.project),
        request.version.as_deref(),
        request.path.as_deref(),
        None,
    )
    .await
    .with_context(|| {
        format!(
            "{} 工具链（{}）",
            request.provider.kind(),
            request.project.entry.display()
        )
    })
}

async fn execute(
    operation: Operation,
    provider: Provider,
    project: Option<&Project>,
    version: Option<&str>,
    path: Option<&Path>,
    language: Option<&str>,
) -> Result<Report> {
    let kind = provider.kind();
    if project.is_some_and(Project::custom_build_only) && version.is_none() && path.is_none() {
        ensure!(
            operation == Operation::Check,
            "工程使用自定义命令。如需管理共享 Toolkit，请单独指定 quickapp 类型并省略工程路径"
        );
        return Ok(Report {
            kind,
            canopus: None,
            status: status(Source::Custom, None, None, vec![]),
        });
    }
    let (version, path) = crate::config::tools(
        project,
        version.map(str::to_owned),
        path.map(Path::to_owned),
    );
    let version = version.as_deref();
    let path = path.as_deref();
    let _lock = if operation == Operation::Check {
        None
    } else {
        project.map(|p| crate::writer(&p.root)).transpose()?
    };
    let mut canopus = None;
    let status = match provider {
        Provider::Aiot => {
            let root = if operation == Operation::Check {
                project.map(|p| p.root.as_path())
            } else {
                ensure!(path.is_none(), "不能覆盖外部 Toolkit，请单独检查已有工具");
                aiot::managed::install(version, operation == Operation::Update).await?;
                None
            };
            aiot::check_toolkit(root, version, path).await?
        }
        Provider::Canopus => {
            let lang = language.unwrap_or("c");
            let report = if operation == Operation::Update {
                sdk::update_managed(version, project.map(|p| p.entry.as_path()), lang).await?
            } else if let Some(project) = project {
                let req = sdk::Request {
                    entry: &project.entry,
                    version,
                    path,
                };
                let current = sdk::check(req).await?;
                if operation == Operation::Install && !current.status.ready {
                    sdk::install(req).await?;
                    sdk::check(req).await?
                } else {
                    current
                }
            } else if operation == Operation::Install {
                sdk::install_canopus_sdk(lang, version, path).await?
            } else {
                sdk::check_canopus_sdk(lang, version, path).await?
            };
            canopus = Some(report.details);
            report.status
        }
        Provider::Rust => {
            let installed = env!("CARGO_PKG_VERSION");
            ensure!(
                operation != Operation::Update,
                "内置表盘编译器 {installed} 随 VelaLab 更新"
            );
            let mut missing = Vec::new();
            if path.is_some() {
                missing.push("内置表盘编译器不接受外部路径".into());
            }
            if version.is_some_and(|v| v != installed) {
                missing.push(format!(
                    "内置表盘编译器版本为 {installed}，请使用匹配版本的 VelaLab"
                ));
            }
            status(Source::Builtin, None, Some(installed.into()), missing)
        }
        Provider::EasyFace => match operation {
            Operation::Check => easyface::check(version, path)?,
            Operation::Install => {
                let source = path.context("请指定包含 Compiler.exe 的 EasyFace 源目录")?;
                easyface::install(version, source).await?
            }
            Operation::Update => bail!("EasyFace 使用本地导入，请指定新版本目录进行安装"),
        },
    };
    Ok(Report {
        kind,
        canopus,
        status,
    })
}
