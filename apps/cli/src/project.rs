use anyhow::{Result, ensure};
use clap::{Args, Subcommand};
use std::path::{Path, PathBuf};
use velalab_project::{
    ProjectKind,
    build::{self, BuildOptions},
    detect_projects,
    init::{InitOptions, init},
};

fn label(kind: ProjectKind) -> &'static str {
    match kind {
        ProjectKind::QuickApp => "快应用",
        ProjectKind::Watchface => "表盘",
        ProjectKind::Canopus => "Canopus",
    }
}

#[derive(Subcommand)]
pub enum Init {
    /// 创建快应用工程
    Quickapp {
        /// 快应用包名
        #[arg(long)]
        id: Option<String>,
        #[command(flatten)]
        sdk: Sdk,
    },
    /// 创建表盘工程
    Watchface {
        /// 数字表盘 ID
        #[arg(long)]
        id: Option<String>,
        /// 表盘目标，默认 xmb10
        #[arg(long)]
        target: Option<String>,
    },
    /// 创建 Canopus 模块工程
    Canopus {
        /// 模块 ID
        #[arg(long)]
        id: Option<String>,
        #[arg(long, value_parser=["c","rust","c-ui","rust-ui"])]
        template: Option<String>,
        /// 固件目标
        #[arg(long)]
        target: Option<String>,
        #[command(flatten)]
        sdk: Sdk,
    },
}

#[derive(Args)]
pub struct Sdk {
    /// 已有工具的路径
    #[arg(long = "tool-path", value_name = "PATH")]
    path: Option<PathBuf>,
    /// 指定工具版本
    #[arg(long = "tool-version", value_name = "VERSION")]
    version: Option<String>,
}

impl Init {
    pub fn run(self) -> Result<()> {
        let options = match self {
            Self::Quickapp { id, sdk } => InitOptions::QuickApp {
                package: id,
                toolkit_version: sdk.version,
                toolkit_path: sdk.path,
            },
            Self::Watchface { id, target } => InitOptions::Watchface { id, target },
            Self::Canopus {
                id,
                template,
                target,
                sdk,
            } => InitOptions::Canopus {
                id,
                template,
                target,
                sdk_version: sdk.version,
                sdk_path: sdk.path,
            },
        };
        let p = init(Path::new("."), options)?;
        println!("已初始化{}工程  {}", label(p.kind), p.entry.display());
        Ok(())
    }
}

#[derive(Args)]
pub struct Build {
    /// 以 JSON 输出产物清单
    #[arg(long)]
    json: bool,
    /// 工程目录或入口文件
    #[arg(default_value = ".")]
    project: PathBuf,
    /// 构建发布版快应用，表盘和 Canopus 默认构建发布版
    #[arg(long)]
    release: bool,
    /// 表盘资源目标或 Canopus 固件目标
    #[arg(long)]
    target: Option<String>,
    /// 表盘编译器，默认使用内置 Rust 编译器
    #[arg(long,value_parser=["rust","easyface"])]
    compiler: Option<String>,
    /// 覆盖表盘 ID，保留前导零
    #[arg(long)]
    pub id: Option<String>,
    /// 将产物输出到指定目录，快应用省略时保留构建器的原始位置
    #[arg(short, long)]
    output: Option<PathBuf>,
    #[command(flatten)]
    sdk: Sdk,
}

impl Build {
    pub async fn run(self) -> Result<()> {
        let request = BuildOptions {
            release: self.release,
            target: self.target,
            watchface_compiler: self.compiler,
            watchface_id: self.id,
            output_dir: self.output,
            tool_version: self.sdk.version,
            tool_path: self.sdk.path,
        }
        .resolve(self.project)
        .await?;
        let artifacts = build::build(&request).await?;
        if self.json {
            return crate::json(&artifacts);
        }
        for artifact in artifacts {
            println!("{}  {}", label(artifact.kind), artifact.path.display());
        }
        Ok(())
    }
}

#[derive(Args)]
pub struct Targets {
    /// 以 JSON 输出完整目标信息
    #[arg(long)]
    json: bool,
    /// 省略时根据工程选择
    #[arg(value_parser=["watchface","canopus"])]
    kind: Option<String>,
    /// 根据指定工程的布局或固件清单筛选目标
    #[arg(long)]
    project: Option<PathBuf>,
    #[command(flatten)]
    sdk: Sdk,
}

fn supported(value: bool) -> String {
    if value { "支持" } else { "—" }.into()
}

impl Targets {
    pub async fn run(self) -> Result<()> {
        let kind = match self.kind.as_deref() {
            Some("watchface") => Some(ProjectKind::Watchface),
            Some("canopus") => Some(ProjectKind::Canopus),
            _ => None,
        };
        let path = self
            .project
            .or_else(|| kind.is_none().then(|| PathBuf::from(".")));
        let targets = build::targets(path, kind, self.sdk.version, self.sdk.path).await?;
        if self.json {
            return crate::json(&targets);
        }
        match targets {
            build::Targets::Watchface(items) => crate::table(
                &[
                    "目标",
                    "设备",
                    "分辨率",
                    "屏幕",
                    "原生分支上限",
                    "候选项上限",
                    "条件与当前天气同页",
                    "文字旋转",
                    "Lua 入口",
                    "Lua 独立页",
                ],
                items
                    .into_iter()
                    .map(|t| {
                        vec![
                            t.id.into(),
                            t.name.into(),
                            format!("{}×{}", t.profile.canvas.0, t.profile.canvas.1),
                            match t.profile.shape {
                                velalab_watchface::ScreenShape::Pill => "pill",
                                velalab_watchface::ScreenShape::Round => "round",
                                velalab_watchface::ScreenShape::RoundedRect => "rounded-rect",
                            }
                            .into(),
                            t.max_branches.to_string(),
                            t.max_choices.to_string(),
                            supported(t.conditional_weather),
                            supported(t.rotated_system_text),
                            supported(t.lua_entry),
                            supported(t.lua_shortcuts),
                        ]
                    })
                    .collect(),
            )?,
            build::Targets::Canopus(items) => crate::table(
                &["目标", "固件", "语言"],
                items
                    .into_iter()
                    .map(|t| vec![t.target_id, t.firmware_version, t.language])
                    .collect(),
            )?,
            build::Targets::CanopusSdk(ids) => {
                crate::table(&["固件目标"], ids.into_iter().map(|id| vec![id]).collect())?
            }
        }
        Ok(())
    }
}

#[derive(Args)]
pub struct Inspect {
    /// 目录、工程入口或安装包
    #[arg(default_value = ".")]
    path: PathBuf,
    /// 核对 Canopus 包中的固件目标
    #[arg(long)]
    target: Option<String>,
    /// 输出表盘的页面、控件、图片和脚本清单（JSON）
    #[arg(long, conflicts_with = "target")]
    details: bool,
    /// 以 JSON 输出工程或安装包信息
    #[arg(long)]
    json: bool,
}

impl Inspect {
    pub fn run(self) -> Result<()> {
        use artifacts::Contents;
        if self.details {
            return crate::json(&velalab_project::inspect_watchface(&self.path)?);
        }
        if self.path.is_dir()
            || self.path.ends_with("velalab.json")
            || velalab_project::entry_kind(&self.path).is_some()
            || self.path.extension().is_some_and(|e| e == "code-workspace")
        {
            ensure!(self.target.is_none(), "--target 仅适用于 Canopus 安装包");
            let projects = detect_projects(&self.path)?;
            ensure!(!projects.is_empty(), "未识别到工程 {}", self.path.display());
            if self.json {
                return crate::json(&projects);
            }
            crate::table(
                &["类型", "工程入口"],
                projects
                    .into_iter()
                    .map(|p| vec![label(p.kind).into(), p.entry.display().to_string()])
                    .collect(),
            )?;
            return Ok(());
        }
        let package = artifacts::inspect_artifact(&self.path, self.target.as_deref())?;
        if self.json {
            return crate::json(&package);
        }
        println!("{}  {} 字节", package.path.display(), package.bytes);
        match package.contents {
            Contents::QuickApp(app) => {
                println!(
                    "快应用  {}\n版本  {} ({})",
                    app.package,
                    app.version_name.as_deref().unwrap_or("-"),
                    app.version_code
                );
                println!(
                    "JavaScript  {}",
                    if app.bytecode { "字节码" } else { "源码" }
                );
            }
            Contents::Watchface(face) => {
                println!("表盘  {}", face.id);
                println!("版本  {}", face.version_code);
            }
            Contents::Canopus(module) => {
                println!("Canopus  {}", module.module_id);
                if let Some(version) = module.version {
                    println!("版本  {version}");
                }
                for t in module.artifacts {
                    println!("目标  {}", t.target_id);
                }
            }
        }
        Ok(())
    }
}

#[derive(Args)]
pub struct Unpack {
    file: PathBuf,
    /// 以 JSON 输出目标目录和清单路径
    #[arg(long)]
    json: bool,
    /// 新目录，默认使用文件名（去除扩展名）
    #[arg(short, long)]
    output: Option<PathBuf>,
}

impl Unpack {
    pub fn run(self) -> Result<()> {
        let out = velalab_project::unpack_watchface(&self.file, self.output)?;
        if self.json {
            return crate::json(
                &serde_json::json!({"output":out,"manifest":out.join("manifest.json")}),
            );
        }
        println!("已解包到 {}", out.display());
        Ok(())
    }
}
