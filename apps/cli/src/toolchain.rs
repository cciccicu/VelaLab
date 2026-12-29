use anyhow::{Result, bail};
use clap::{Args, Subcommand};
use std::path::PathBuf;
use velalab_project::toolchain::manage::{self, Operation};

#[derive(Subcommand)]
pub enum Toolchain {
    /// 查看 VelaLab 管理的工具版本
    List,
    /// 检查工程或指定类型的开发环境
    Check(Selection),
    /// 安装所需工具，省略类型时读取当前工程
    Install(Selection),
    /// 更新受管工具，保留其他版本
    Update(Selection),
    /// 移除一个受管 Toolkit 或 Canopus SDK，多个版本时请指定版本
    Remove { tool: String },
}

#[derive(Args)]
pub struct Selection {
    /// quickapp、canopus、watchface 或 easyface，可加 @版本
    tool: Option<String>,
    /// 指定工程目录或入口
    #[arg(long)]
    project: Option<PathBuf>,
    /// 选择已有工具的路径
    #[arg(long)]
    path: Option<PathBuf>,
    /// 无工程时选择 Canopus 编译语言，默认 c
    #[arg(long, value_parser=["c","rust"],conflicts_with="project")]
    language: Option<String>,
}

fn parse_tool(value: &str) -> Result<(&str, Option<&str>)> {
    match value.split_once('@') {
        Some((_, v)) if v.is_empty() || v.contains('@') => {
            bail!("请用 类型@版本，例如 quickapp@2.0.5")
        }
        Some((name, v)) => Ok((name, Some(v))),
        None => Ok((value, None)),
    }
}

fn list() -> Result<()> {
    let rows = manage::list()?
        .into_iter()
        .map(|tool| {
            let mut versions = if tool.versions.is_empty() {
                "未安装".to_owned()
            } else {
                tool.versions.join("、")
            };
            if tool.builtin {
                versions.push_str("（内置）");
            }
            vec![tool.kind.into(), tool.name.into(), versions]
        })
        .collect();
    crate::table(&["类型", "工具", "受管版本"], rows);
    Ok(())
}

fn remove(value: &str) -> Result<()> {
    let (tool, version) = parse_tool(value)?;
    let id = manage::remove(tool, version)?;
    println!("已移除 {tool} {id}");
    Ok(())
}

impl Selection {
    async fn run(self, operation: Operation) -> Result<()> {
        let (kind, version) = match self.tool.as_deref() {
            Some(tool) => {
                let (kind, version) = parse_tool(tool)?;
                (Some(kind), version)
            }
            None => (None, None),
        };
        let project = self
            .project
            .or_else(|| kind.is_none().then(|| PathBuf::from(".")));
        let report = manage::run(
            operation,
            project,
            kind,
            version,
            self.path.as_deref(),
            self.language.as_deref(),
        )
        .await?;
        report.require_ready()?;
        if report.custom_build {
            println!("quickapp  调试和发布均使用自定义命令，工具和依赖由命令自行管理");
            return Ok(());
        }
        let mut version = report.status.version.unwrap_or_default();
        if let Some(commit) = report.status.canopus.and_then(|d| d.sdk_commit) {
            version.push('+');
            version.extend(commit.chars().take(7));
        }
        println!("{} {version}  已就绪", report.kind);
        Ok(())
    }
}

impl Toolchain {
    pub async fn run(self) -> Result<()> {
        match self {
            Self::List => list(),
            Self::Check(args) => args.run(Operation::Check).await,
            Self::Install(args) => args.run(Operation::Install).await,
            Self::Update(args) => args.run(Operation::Update).await,
            Self::Remove { tool } => remove(&tool),
        }
    }
}
