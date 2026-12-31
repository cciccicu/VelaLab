use super::{Install, Target};
use anyhow::Result;
use clap::Subcommand;
use emulator::{guest::GuestDataTransfer, install::ResourceKind};
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum Command {
    /// 安装 RPK
    Install(Install),
    /// 查看快应用的安装登记、程序、任务和最近页面
    List { package: Option<String> },
    /// 查看数据位置或备份、还原、清理，需启用设备调试服务
    Data {
        package: String,
        #[command(subcommand)]
        action: Option<AppData>,
    },
    /// 通过调试服务确认应用在前台后发送返回并等待退出，可能唤醒屏幕
    Stop { package: String },
    /// 通过调试服务正常退出，再由内置伴侣启动并核对新任务，可能唤醒屏幕
    Restart {
        /// 快应用包名，可用 quickapp list 查看
        package: String,
        /// 打开的页面路径，省略时使用应用入口
        #[arg(long)]
        page: Option<String>,
    },
    /// 按包名启动，可指定页面
    Launch {
        /// 快应用包名，可用 quickapp list 查看
        package: String,
        /// 打开的页面路径，省略时使用应用入口
        #[arg(long)]
        page: Option<String>,
    },
    /// 按包名卸载
    Remove { package: String },
}

#[derive(Subcommand)]
pub enum AppData {
    /// 应用退出后导出为新的 ZIP 文件
    Export { archive: PathBuf },
    /// 还原同一包名的备份，拒绝覆盖现有数据
    Import { archive: PathBuf },
    /// 删除该包的数据，保留安装的应用
    Clear,
}

impl Command {
    pub(super) async fn run(self, target: Target<'_>, json: bool) -> Result<()> {
        match self {
            Self::Install(args) => {
                target
                    .install(
                        ResourceKind::QuickApp,
                        args.file,
                        args.if_changed,
                        args.details,
                        json,
                    )
                    .await?
            }
            Self::List { package } => {
                let snapshot = target.session()?.quickapps(package.as_deref()).await?;
                if json {
                    return crate::json(&snapshot);
                }
                let incomplete = !snapshot.issues.is_empty();
                super::issues(snapshot.issues);
                if incomplete && snapshot.apps.is_empty() {
                    println!("没有读到匹配的应用记录，清单可能不完整");
                    return Ok(());
                }
                let rows = snapshot
                    .apps
                    .into_iter()
                    .map(|a| {
                        let version = |present, version: Option<i64>| match version {
                            Some(v) => v.to_string(),
                            None if present == Some(false) => "无".into(),
                            None => "未知".into(),
                        };
                        let state = match a.running {
                            None => "未知",
                            Some(false) => "已停止",
                            Some(true) => "运行中",
                        };
                        vec![
                            a.package,
                            a.name.unwrap_or_default(),
                            version(a.program_present, a.program_version),
                            version(a.registered, a.registered_version),
                            a.pid.map_or_else(|| "-".into(), |v| v.to_string()),
                            state.into(),
                            a.last_state.unwrap_or_default(),
                            a.pages.join(" → "),
                            match a.page_shown {
                                Some(true) => "显示",
                                Some(false) => "隐藏",
                                None => "-",
                            }
                            .into(),
                            a.last_transition.unwrap_or_default(),
                        ]
                    })
                    .collect();
                crate::table(
                    &[
                        "包名",
                        "名称",
                        "程序版本",
                        "登记版本",
                        "PID",
                        "任务",
                        "最近状态",
                        "最近页面",
                        "事件",
                        "最近状态时间",
                    ],
                    rows,
                )?;
            }
            Self::Data { package, action } => match action {
                None => {
                    let data = target.session()?.app_data(&package).await?;
                    if json {
                        return crate::json(&data);
                    }
                    println!("{}  程序  {}", data.package, data.program);
                    if let Some(pid) = data.pid {
                        println!("运行中  PID {pid}");
                    }
                    if data.directories.is_empty() {
                        println!("尚未创建数据目录");
                    }
                    for dir in data.directories {
                        println!("数据  {dir}");
                    }
                }
                Some(AppData::Clear) => {
                    let n = target.session()?.clear_app_data(&package).await?;
                    if json {
                        return crate::json(&serde_json::json!({"package":package,"removed":n}));
                    }
                    println!("已清理 {package} 的 {n} 个文件和目录");
                }
                Some(AppData::Export { archive }) => {
                    let stats = target
                        .session()?
                        .export_app_data(&package, &archive)
                        .await?;
                    return transfer(json, "导出", &package, &archive, stats);
                }
                Some(AppData::Import { archive }) => {
                    let stats = target
                        .session()?
                        .import_app_data(&package, &archive)
                        .await?;
                    return transfer(json, "导入", &package, &archive, stats);
                }
            },
            Self::Stop { package } => {
                let outcome = target.session()?.stop_app(&package).await?;
                if json {
                    return crate::json(&serde_json::json!({"package":package,"outcome":outcome}));
                }
                match outcome {
                    emulator::StopOutcome::Stopped => println!("已退出 {package}"),
                    emulator::StopOutcome::AlreadyStopped => println!("{package} 未在运行"),
                }
            }
            Self::Restart { package, page } => {
                let pid = target
                    .session()?
                    .restart_app(&package, page.as_deref())
                    .await?;
                if json {
                    return crate::json(&serde_json::json!({"package":package,"pid":pid}));
                }
                println!("已启动 {package}  PID {pid}");
            }
            Self::Launch { package, page } => {
                target
                    .session()?
                    .launch_app(&package, page.as_deref())
                    .await?;
                if json {
                    return crate::json(&serde_json::json!({"package":package,"queued":true}));
                }
                println!("{package} 启动请求已入队");
            }
            Self::Remove { package } => {
                target.session()?.uninstall_app(&package).await?;
                if json {
                    return crate::json(&serde_json::json!({"removed":package}));
                }
                println!("已卸载 {package}");
            }
        }
        Ok(())
    }
}

fn transfer(
    json: bool,
    op: &str,
    package: &str,
    archive: &std::path::Path,
    stats: GuestDataTransfer,
) -> Result<()> {
    if json {
        return crate::json(&serde_json::json!({
            "package":package, "archive":archive, "files":stats.files,
            "directories":stats.directories, "bytes":stats.bytes
        }));
    }
    println!(
        "已{op} {package}  {} 个目录  {} 个文件  {} B  {}",
        stats.directories,
        stats.files,
        stats.bytes,
        archive.display()
    );
    Ok(())
}
