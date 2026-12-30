//! The extension selects concrete entries. Project discovery, tool selection
//! and build defaults stay in the shared project library.
use anyhow::{Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, from_value, json, to_value};
use std::path::PathBuf;
use tokio::task::spawn_blocking;
use velalab_project::{
    Project, ProjectKind,
    build::{self, BuildOptions, Targets},
    detect_projects_in,
    init::{InitOptions, init},
    toolchain::manage::{self, Operation},
};

#[derive(Deserialize)]
struct Discover {
    roots: Vec<PathBuf>,
}

fn project_info(project: Project) -> Result<Value> {
    let mut info = to_value(&project)?;
    info["target"] = to_value(project.default_target())?;
    Ok(info)
}

#[derive(Deserialize)]
struct Init {
    root: PathBuf,
    kind: ProjectKind,
    id: Option<String>,
    target: Option<String>,
    template: Option<String>,
}

impl Init {
    fn create(self) -> Result<Value> {
        let options = match self.kind {
            ProjectKind::QuickApp => InitOptions::QuickApp {
                package: self.id,
                toolkit_version: None,
                toolkit_path: None,
            },
            ProjectKind::Watchface => InitOptions::Watchface {
                id: self.id,
                target: self.target,
            },
            ProjectKind::Canopus => InitOptions::Canopus {
                id: self.id,
                template: self.template,
                target: self.target,
                sdk_version: None,
                sdk_path: None,
            },
        };
        project_info(init(&self.root, options)?)
    }
}

#[derive(Deserialize)]
struct Selection {
    entry: Option<PathBuf>,
    kind: Option<ProjectKind>,
}

async fn targets(selection: Selection) -> Result<Value> {
    let targets = build::targets(selection.entry, selection.kind, None, None).await?;
    let items: Vec<_> = match targets {
        Targets::Watchface(items) => items
            .into_iter()
            .map(|t| {
                let (w, h) = t.profile.canvas;
                json!({"id": t.id, "name": t.name, "detail": format!("{w} × {h}")})
            })
            .collect(),
        Targets::Canopus(items) => items
            .into_iter()
            .map(|t| {
                json!({
                    "id": t.target_id, "name": t.target_id,
                    "detail": format!("固件 {} · {}", t.firmware_version, t.language)
                })
            })
            .collect(),
        Targets::CanopusSdk(ids) => ids
            .into_iter()
            .map(|id| json!({"id": id, "name": id, "detail": ""}))
            .collect(),
    };
    Ok(Value::Array(items))
}

#[derive(Deserialize)]
struct Tools {
    entry: Option<PathBuf>,
    kind: Option<String>,
    language: Option<String>,
    from: Option<PathBuf>,
}

#[derive(Deserialize)]
struct Build {
    entry: PathBuf,
    #[serde(default)]
    release: bool,
    target: Option<String>,
    output: Option<PathBuf>,
    id: Option<String>,
    compiler: Option<String>,
}

pub async fn handle(method: &str, params: Value) -> Result<Value> {
    match method {
        "project/discover" => {
            let Discover { roots } = from_value(params)?;
            let projects = spawn_blocking(move || detect_projects_in(&roots)).await??;
            Ok(Value::Array(
                projects
                    .into_iter()
                    .map(project_info)
                    .collect::<Result<_>>()?,
            ))
        }
        "project/init" => {
            let init: Init = from_value(params)?;
            spawn_blocking(move || init.create()).await?
        }
        "project/targets" => targets(from_value(params)?).await,
        "project/check" | "project/installTools" => {
            let tools: Tools = from_value(params)?;
            let operation = if method == "project/check" {
                Operation::Check
            } else {
                Operation::Install
            };
            ensure!(
                tools.from.is_none()
                    || (operation == Operation::Install
                        && tools.kind.as_deref() == Some("easyface")),
                "仅安装 EasyFace 时可指定导入目录"
            );
            let report = manage::run(
                operation,
                tools.entry,
                tools.kind.as_deref(),
                None,
                tools.from.as_deref(),
                tools.language.as_deref(),
            )
            .await?;
            Ok(to_value(report)?)
        }
        "project/build" => {
            let build: Build = from_value(params)?;
            let request = BuildOptions {
                release: build.release,
                target: build.target,
                output_dir: build.output,
                watchface_id: build.id,
                watchface_compiler: build.compiler,
                ..Default::default()
            }
            .resolve(build.entry)
            .await?;
            Ok(to_value(build::build(&request).await?)?)
        }
        _ => bail!("未知的工程操作 {method}"),
    }
}
