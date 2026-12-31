use anyhow::Result;
use clap::Subcommand;
use emulator::Session;
use std::{io::Write, path::PathBuf};

#[derive(Subcommand)]
pub enum Command {
    /// 列出设备目录，默认从根目录开始
    Ls {
        #[arg(default_value = "/")]
        path: String,
    },
    /// 文件类型、权限、长度和修改时间
    Stat { path: String },
    /// 下载到新的本地文件
    Get {
        /// 设备上要下载的文件路径
        #[arg(value_name = "DEVICE_PATH")]
        path: String,
        /// 保存到本地的新文件，不能与已有文件同名
        #[arg(value_name = "LOCAL_FILE")]
        output: PathBuf,
    },
    /// 上传普通文件，默认不覆盖设备文件
    Put {
        /// 本地要上传的文件
        #[arg(value_name = "LOCAL_FILE")]
        input: PathBuf,
        /// 设备上的完整目标路径，包含文件名
        #[arg(value_name = "DEVICE_PATH")]
        path: String,
        /// 覆盖已有设备文件
        #[arg(long)]
        replace: bool,
    },
    /// 新建设备目录
    Mkdir { path: String },
    /// 同一设备文件系统内移动或重命名，不覆盖已有条目
    Mv { path: String, dest: String },
    /// 删除单个文件或空目录
    Rm { path: String },
}

pub async fn run(d: &Session, command: Command, json: bool) -> Result<()> {
    let mut out = std::io::stdout();
    match command {
        Command::Ls { path } => {
            let entries = d.files().list(&path).await?;
            if json {
                return crate::json(&entries);
            }
            for entry in &entries {
                let kind = match entry.kind {
                    4 => "目录",
                    8 => "文件",
                    10 => "链接",
                    _ => "其他",
                };
                writeln!(out, "{kind}  {}", entry.name.escape_debug())?;
            }
            if entries.is_empty() {
                writeln!(out, "空目录")?;
            }
        }
        Command::Stat { path } => {
            let s = d.files().stat(&path).await?;
            if json {
                return crate::json(
                    &serde_json::json!({"path":path,"mode":s.mode,"size":s.size,"mtime":s.mtime}),
                );
            }
            let kind = if s.directory() {
                "目录"
            } else if s.regular() {
                "文件"
            } else {
                "其他"
            };
            writeln!(
                out,
                "{kind}  {path}  {:04o}  {} B  修改时间 {}",
                s.mode & 0o7777,
                s.size,
                s.mtime
            )?;
        }
        Command::Get { path, output } => {
            let bytes = d.files().get(&path, &output).await?;
            if json {
                return crate::json(&serde_json::json!({"path":output,"bytes":bytes}));
            }
            writeln!(out, "已下载 {bytes} B 到 {}", output.display())?;
        }
        Command::Put {
            input,
            path,
            replace,
        } => {
            let bytes = d.files().put(&input, &path, replace).await?;
            if json {
                return crate::json(&serde_json::json!({"path":path,"bytes":bytes}));
            }
            writeln!(out, "已上传 {bytes} B 到 {path}")?;
        }
        Command::Mkdir { path } => {
            d.files().mkdir(&path).await?;
            if json {
                return crate::json(&serde_json::json!({"path":path}));
            }
            writeln!(out, "已创建 {path}")?;
        }
        Command::Mv { path, dest } => {
            d.files().rename(&path, &dest).await?;
            if json {
                return crate::json(&serde_json::json!({"path":dest}));
            }
            writeln!(out, "已移动到 {dest}")?;
        }
        Command::Rm { path } => {
            d.files().remove(&path).await?;
            if json {
                return crate::json(&serde_json::json!({"path":path}));
            }
            writeln!(out, "已删除 {path}")?;
        }
    }
    Ok(())
}
