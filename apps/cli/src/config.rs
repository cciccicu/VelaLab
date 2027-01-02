use anyhow::{Result, bail};
use clap::Subcommand;
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum Config {
    /// 查看当前用户数据目录和全局配置位置
    Show {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
    },
    /// 移动或切换用户数据目录（实例、固件缓存和受管工具链）
    SetDataDir {
        /// 目标目录的绝对路径
        path: PathBuf,
        /// 仅切换配置，不迁移原目录中的已有数据
        #[arg(long)]
        no_move: bool,
        /// 输出 JSON
        #[arg(long)]
        json: bool,
    },
    /// 恢复为系统默认用户数据目录
    ResetDataDir {
        /// 仅恢复配置，不迁移当前目录中的已有数据
        #[arg(long)]
        no_move: bool,
        /// 输出 JSON
        #[arg(long)]
        json: bool,
    },
}

async fn ensure_no_running_instances() -> Result<()> {
    let host = emulator::local_host()?;
    let mut running: Vec<String> = host
        .devices()?
        .into_iter()
        .filter_map(|item| item.ok())
        .filter(|info| info.pid.is_some())
        .map(|info| info.instance)
        .collect();
    if official::SUPPORTED_HOST {
        for entry in official::list().await? {
            if let Ok((device, status)) = entry.result
                && status.pid.is_some()
            {
                running.push(device.instance());
            }
        }
    }
    if !running.is_empty() {
        bail!(
            "请先停止运行中的模拟器实例再迁移数据目录：{}",
            running.join(", ")
        );
    }
    Ok(())
}

impl Config {
    pub async fn run(self) -> Result<()> {
        match self {
            Self::Show { json } => {
                let status = velalab_paths::home_status()?;
                if json {
                    crate::json_line(&status)?;
                } else {
                    println!("当前数据目录  {}", status.current.display());
                    println!("默认数据目录  {}", status.default.display());
                    if let Some(configured) = &status.configured {
                        println!("已保存配置    {}", configured.display());
                    }
                    if let Some(env_dir) = &status.env_override {
                        println!("VELALAB_HOME  {}（当前会话优先生效）", env_dir.display());
                    }
                    println!("全局配置文件  {}", status.config_file.display());
                }
                Ok(())
            }
            Self::SetDataDir {
                path,
                no_move,
                json,
            } => {
                let migrate = !no_move;
                if migrate {
                    ensure_no_running_instances().await?;
                }
                let report = velalab_paths::move_home(&path, migrate)?;
                print_move_report(&report, json)
            }
            Self::ResetDataDir { no_move, json } => {
                let migrate = !no_move;
                if migrate {
                    ensure_no_running_instances().await?;
                }
                let default = velalab_paths::default_home()?;
                let report = velalab_paths::move_home(&default, migrate)?;
                print_move_report(&report, json)
            }
        }
    }
}

fn print_move_report(report: &velalab_paths::MoveHomeReport, json: bool) -> Result<()> {
    if json {
        crate::json_line(report)?;
    } else {
        println!("原数据目录    {}", report.previous.display());
        println!("新数据目录    {}", report.current.display());
        println!(
            "处理方式      {}",
            match report.method.as_str() {
                "rename" => "已移动目录并更新全局配置",
                "copy" => "已跨盘复制并更新全局配置",
                "empty_source" => "原目录为空，已切换到新目录",
                _ => "仅切换全局配置，未移动原数据",
            }
        );
        println!("全局配置文件  {}", report.config_file.display());
        if let Some(err) = &report.cleanup_error {
            println!("清理提示      {err}");
        }
        println!("提示：MCP 与 VS Code 扩展会在下次操作自动生效；如已打开桌面端界面，请重启桌面端。");
    }
    Ok(())
}
