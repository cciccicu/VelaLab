use anyhow::{Result, bail, ensure};
use clap::{Args, Subcommand};
use std::path::PathBuf;
use velalab_project::toolchain::{
    Source,
    manage::{self, Operation},
};

#[derive(Subcommand)]
pub enum Toolchain {
    /// 查看 VelaLab 管理的工具版本
    List,
    /// 检查工程或指定类型的开发环境
    Check {
        /// quickapp、canopus、watchface 或 easyface，可加 @版本
        tool: Option<String>,
        /// 使用外部工具
        #[arg(long)]
        tool_path: Option<PathBuf>,
        #[command(flatten)]
        selection: Selection,
    },
    /// 安装所需工具，省略类型时读取当前工程
    Install {
        /// quickapp、canopus、easyface 或内置的 watchface，可加 @版本
        tool: Option<String>,
        /// 导入 EasyFace 的本地目录，保留源文件，跳过 adb.exe
        #[arg(
            long,
            value_name = "目录",
            requires = "tool",
            conflicts_with = "tool_path"
        )]
        from: Option<PathBuf>,
        /// 使用已有 Canopus SDK 安装编译环境
        #[arg(long)]
        tool_path: Option<PathBuf>,
        #[command(flatten)]
        selection: Selection,
    },
    /// 更新受管工具，保留其他版本
    Update {
        /// quickapp 或 canopus，可加 @版本
        tool: Option<String>,
        #[command(flatten)]
        selection: Selection,
    },
    /// 移除一个受管工具，多个版本时请指定版本
    Remove {
        /// quickapp、canopus 或 easyface，可加 @版本
        tool: String,
    },
}

#[derive(Args)]
pub struct Selection {
    /// 指定工程目录或入口
    #[arg(long)]
    project: Option<PathBuf>,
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
    crate::table(&["类型", "工具", "受管版本"], rows)?;
    Ok(())
}

fn remove(value: &str) -> Result<()> {
    let (tool, version) = parse_tool(value)?;
    let id = manage::remove(tool, version)?;
    println!("已移除 {tool} {id}");
    Ok(())
}

impl Selection {
    async fn run(
        self,
        operation: Operation,
        tool: Option<String>,
        path: Option<PathBuf>,
    ) -> Result<()> {
        let (kind, version) = match tool.as_deref() {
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
            path.as_deref(),
            self.language.as_deref(),
        )
        .await?;
        if let Err(error) = report.require_ready() {
            if operation == Operation::Check
                && report.status.source == Source::Managed
                && report.status.path.is_none()
            {
                let spec = version.map(|v| format!("@{v}")).unwrap_or_default();
                let from = if report.kind == "easyface" {
                    " --from <目录>"
                } else {
                    ""
                };
                bail!(
                    "{error}\n可使用 velalab toolchain install {}{spec}{from}",
                    report.kind
                );
            }
            return Err(error);
        }
        let source = match report.status.source {
            Source::Custom => {
                println!("quickapp  调试和发布均使用自定义命令，工具和依赖由命令自行管理");
                return Ok(());
            }
            Source::Builtin => "内置",
            Source::External => "外部",
            Source::Managed => "受管",
        };
        let mut version = report.status.version.unwrap_or_default();
        if let Some(commit) = report.canopus.and_then(|d| d.sdk_commit) {
            version.push('+');
            version.extend(commit.chars().take(7));
        }
        println!("{} {version}  {source}  已就绪", report.kind);
        if let Some(path) = report.status.path {
            println!("工具路径  {}", path.display());
        }
        Ok(())
    }
}

impl Toolchain {
    pub async fn run(self) -> Result<()> {
        match self {
            Self::List => list(),
            Self::Check {
                tool,
                selection,
                tool_path,
            } => selection.run(Operation::Check, tool, tool_path).await,
            Self::Install {
                tool,
                selection,
                tool_path,
                from,
            } => {
                let easyface = tool
                    .as_deref()
                    .is_some_and(|s| s.split('@').next() == Some("easyface"));
                ensure!(from.is_none() || easyface, "--from 仅适用于 easyface");
                ensure!(
                    !easyface || tool_path.is_none(),
                    "导入 EasyFace 请用 --from 指定目录"
                );
                selection
                    .run(Operation::Install, tool, from.or(tool_path))
                    .await
            }
            Self::Update { tool, selection } => selection.run(Operation::Update, tool, None).await,
            Self::Remove { tool } => remove(&tool),
        }
    }
}
