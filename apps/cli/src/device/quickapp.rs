use anyhow::Result;
use clap::Subcommand;
use emulator::{Device, guest::GuestDataTransfer};
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum Command {
    /// 查看已安装的快应用
    List,
    /// 查看数据位置或备份、还原、清理（需 Guest Tools）
    Data {
        package: String,
        #[command(subcommand)]
        action: Option<AppData>,
    },
    /// 用 Guest Tools 核对安装列表、运行任务和最近的页面
    Status { package: Option<String> },
    /// 向已确认的前台应用发送返回，确认任务退出
    Stop { package: String },
    /// 正常退出后通过已配对的设备服务启动，核对新任务
    /// 授权开发初始化后，按需为本次启动开启 INFO 日志
    Restart {
        package: String,
        #[arg(long, default_value = "")]
        page: String,
    },
    /// 按包名启动，可指定页面
    Launch {
        package: String,
        #[arg(long, default_value = "")]
        page: String,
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
    pub(super) async fn run(self, d: &Device) -> Result<()> {
        match self {
            Self::List => crate::table(
                &["包名", "名称", "版本"],
                d.apps()
                    .await?
                    .into_iter()
                    .map(|a| vec![a.package, a.name, a.version.to_string()])
                    .collect(),
            ),
            Self::Data { package, action } => match action {
                None => {
                    let data = d.guest_app_data(&package).await?;
                    println!("程序  {}", data.program);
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
                    let n = d.guest_clear_data(&package).await?;
                    println!("已清理 {package} 的 {n} 个文件和目录");
                }
                Some(AppData::Export { archive }) => report(
                    "导出",
                    &package,
                    d.guest_export_data(&package, &archive).await?,
                ),
                Some(AppData::Import { archive }) => report(
                    "导入",
                    &package,
                    d.guest_import_data(&package, &archive).await?,
                ),
            },
            Self::Status { package } => {
                let snapshot = d.guest_apps().await?;
                if let Some(e) = snapshot.log_error {
                    eprintln!("未能读取生命周期日志  {e}");
                }
                let mut rows = Vec::new();
                for a in snapshot.apps {
                    if package.as_ref().is_some_and(|p| p != &a.app.package) {
                        continue;
                    }
                    let state = if a.pid.is_none() {
                        "已停止"
                    } else {
                        match a.last_state.as_deref() {
                            Some("foreground") => "前台",
                            Some("background") => "后台",
                            Some("stopped") | None => "运行中",
                            Some(s) => s,
                        }
                    };
                    rows.push(vec![
                        a.app.package,
                        a.app.version.to_string(),
                        a.pid.map(|p| p.to_string()).unwrap_or_else(|| "-".into()),
                        state.into(),
                        a.pages.join(" → "),
                        match a.page_shown {
                            Some(true) => "显示",
                            Some(false) => "隐藏",
                            None => "-",
                        }
                        .into(),
                        a.last_transition.unwrap_or_default(),
                    ]);
                }
                if let Some(requested) = package
                    && rows.is_empty()
                {
                    println!("未安装  {requested}");
                } else {
                    crate::table(
                        &[
                            "包名",
                            "版本",
                            "PID",
                            "状态",
                            "页面",
                            "页面事件",
                            "最近状态时间",
                        ],
                        rows,
                    );
                }
            }
            Self::Stop { package } => {
                if d.guest_stop_app(&package).await? {
                    println!("已退出 {package}");
                } else {
                    println!("{package} 未在运行");
                }
            }
            Self::Restart { package, page } => {
                let pid = d.guest_restart_app(&package, &page).await?;
                println!("已启动 {package}  PID {pid}");
            }
            Self::Launch { package, page } => {
                d.launch(&package, &page).await?;
                println!("已请求启动 {package}");
            }
            Self::Remove { package } => {
                d.uninstall(&package).await?;
                println!("已卸载 {package}");
            }
        }
        Ok(())
    }
}

fn report(op: &str, package: &str, stats: GuestDataTransfer) {
    println!(
        "已{op} {package}  {} 个目录  {} 个文件  {} B",
        stats.directories, stats.files, stats.bytes
    );
}
