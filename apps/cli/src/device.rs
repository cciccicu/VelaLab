mod sensor;
use anyhow::{Context, Result, bail, ensure};
use clap::{Subcommand, ValueEnum};
use emulator::{BluetoothState, BootState, Device, Status, local_host, parse_time};
use std::{collections::HashMap, path::PathBuf};

#[derive(Clone, Copy, ValueEnum)]
pub enum Button {
    Home,
    Down,
    Sport,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum LogSource {
    Quickapp,
    System,
}

#[derive(Subcommand)]
pub enum Action {
    /// 开机，默认等待固件就绪
    Start {
        /// 本次开机启用本机 GDB 和交互串口
        #[arg(long)]
        debug: bool,
        #[arg(long)]
        no_wait: bool,
    },
    /// 关机，失去响应时可强制停止
    Stop {
        #[arg(long)]
        force: bool,
    },
    /// 保留存档重启
    Restart {
        /// 本次开机启用本机 GDB 和交互串口
        #[arg(long)]
        debug: bool,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        no_wait: bool,
    },
    /// 查看设备、连接和最近一次校时状态
    Status,
    /// 在固件开放的 NSH 串口执行一条命令，须先使用 --debug 启动
    Nsh { command: String },
    /// 查看最近的日志
    Logs {
        /// 读取固件保存的日志，省略时查看串口、模拟器和蓝牙输出
        #[arg(long, value_enum)]
        source: Option<LogSource>,
        #[arg(short = 'n', long, default_value_t = 40)]
        lines: usize,
    },
    /// 保存实时 PNG 截图，默认写入实例目录下的 screenshot.png
    Screenshot {
        output: Option<PathBuf>,
        /// 保留完整矩形画布，包含屏幕轮廓外的像素
        #[arg(long)]
        raw: bool,
    },
    /// 查看当前页面的控件层次和像素坐标
    WidgetTree,
    /// 唤醒屏幕
    Wake,
    /// 点按或长按，单位为像素和毫秒
    Tap {
        x: u16,
        y: u16,
        #[arg(long, default_value_t = 100)]
        duration: u32,
        /// 允许触摸画布内、屏幕轮廓外的像素
        #[arg(long)]
        raw: bool,
    },
    /// 从起点滑到终点，单位为像素和毫秒
    Swipe {
        x: u16,
        y: u16,
        to_x: u16,
        to_y: u16,
        #[arg(long, default_value_t = 300)]
        duration: u32,
        /// 允许滑过画布内、屏幕轮廓外的像素
        #[arg(long)]
        raw: bool,
    },
    /// 按下实体键，可指定按住的毫秒数
    Button {
        button: Button,
        #[arg(long, default_value_t = 100)]
        duration: u32,
    },
    /// 旋转表冠，负数向上滚动
    Crown {
        #[arg(allow_negative_numbers = true)]
        steps: i16,
    },
    /// 设置时间，支持 HH:MM、"YYYY-MM-DD HH:MM:SS" 或带时区的 RFC 3339
    SetTime { time: String },
    /// 查看可控传感器和电源输入，指定子命令可修改
    Sensor {
        #[command(subcommand)]
        input: Option<sensor::Command>,
    },
    /// 安装快应用、表盘或 Canopus 模块
    Install { file: PathBuf },
    /// 管理设备上的快应用
    #[command(subcommand)]
    Quickapp(Quickapp),
    /// 管理设备上的表盘
    #[command(subcommand)]
    Watchface(Watchface),
    /// 管理设备上的 Canopus 模块
    #[command(subcommand)]
    Canopus(Canopus),
}

#[derive(Subcommand)]
pub enum Quickapp {
    /// 查看已安装的快应用
    List,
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
pub enum Watchface {
    /// 查看表盘和当前选择
    List,
    /// 切换表盘
    Set { id: String },
    /// 卸载表盘
    Remove { id: String },
}

#[derive(Subcommand)]
pub enum Canopus {
    /// 查看固件编译目标与运行环境
    Info,
    /// 查看模块及状态
    List,
    /// 启用模块
    Enable { id: String },
    /// 禁用模块
    Disable { id: String },
    /// 请求激活模块
    Activate { id: String },
    /// 回退到上一版本，或取消待生效的切换
    Rollback {
        id: String,
        #[arg(long)]
        cancel_pending: bool,
    },
    /// 移除模块
    Remove { id: String },
}

fn status(s: Status) {
    let d = s.device;
    if let Some(ports) = s.debug {
        println!("GDB  target remote 127.0.0.1:{}", ports.gdb);
        println!("UART  127.0.0.1:{}", ports.uart);
    }
    println!(
        "{}  {} ({})  固件 {}  {}",
        d.instance,
        d.model,
        d.board,
        d.version,
        if d.pid.is_some() {
            "运行中"
        } else {
            "已停止"
        }
    );
    if let Some(p) = s.probe {
        println!(
            "屏幕  {}",
            if p.panel_visible {
                "已点亮"
            } else {
                "已熄灭"
            }
        );
    }
    if let Some(e) = s.qmp_error {
        eprintln!("设备未响应  {e}");
    }
    if let Some(e) = s.worker_error {
        eprintln!("管理进程未响应  {e}");
        return;
    }
    match s.boot {
        None => return,
        Some(BootState::Starting) => {
            println!("固件  启动中");
            return;
        }
        Some(BootState::Failed { error }) => {
            eprintln!("固件启动检查失败  {error}");
            return;
        }
        Some(BootState::Ready) => println!("固件  已就绪"),
    }
    let connection = match s.bluetooth {
        Some(BluetoothState::Connected) => "已连接",
        Some(BluetoothState::Lost) => "连接中断",
        Some(BluetoothState::Disconnected) => "未连接",
        Some(BluetoothState::Connecting) => "连接中",
        None => "未知",
    };
    println!("蓝牙  {connection}");
    if let Some(ref time) = s.time_sent {
        println!("最近发送的时间  {time}");
    }
    if let Some(e) = s.clock_error {
        eprintln!("自动校时失败  {e}");
    } else if s.time_sent.is_none() {
        println!("等待首次校时，若设备显示配对请求，请在设备上确认");
    }
}

fn receipt(confirmed: bool, reboot: bool) -> &'static str {
    match (confirmed, reboot) {
        (true, true) => "已确认，需要重启",
        (true, false) => "已确认",
        (false, true) => "已接收，等待重启生效",
        (false, false) => "已接收，设备尚未确认结果",
    }
}

async fn install(name: &str, file: PathBuf) -> Result<()> {
    let names = name.split(',').map(str::to_owned).collect::<Vec<_>>();
    ensure!(!names.iter().any(String::is_empty), "安装目标名称不能为空");
    let batch = emulator::install::deploy(&local_host()?, &file, &names).await?;
    for d in batch.devices {
        match d.outcome {
            Ok(r) => println!(
                "{}  安装{}",
                d.instance,
                receipt(r.confirmed(), r.reboot_required() == Some(true))
            ),
            Err(e) => eprintln!("部署到 {} 失败，{}", d.instance, e.message),
        }
    }
    ensure!(batch.failed == 0, "{} 台设备安装失败", batch.failed);
    Ok(())
}

impl Action {
    pub async fn run(self, name: &str) -> Result<()> {
        if let Self::Install { file } = self {
            return install(name, file).await;
        }
        ensure!(!name.contains(','), "仅安装支持同时指定多个实例");
        let d = local_host()?
            .device(name)
            .with_context(|| format!("无法打开实例 {name}"))?;
        match self {
            Self::Install { .. } => unreachable!(),
            Self::Start { no_wait, debug } => status(
                d.start(emulator::StartOptions {
                    wait: !no_wait,
                    debug,
                })
                .await?,
            ),
            Self::Restart {
                force,
                no_wait,
                debug,
            } => status(
                d.restart(
                    force,
                    emulator::StartOptions {
                        wait: !no_wait,
                        debug,
                    },
                )
                .await?,
            ),
            Self::Stop { force } => {
                d.stop(force).await?;
                println!("已停止 {name}");
            }
            Self::Status => status(d.status().await?),
            Self::Nsh { command } => println!("{}", d.nsh(&command).await?),
            Self::Logs {
                lines,
                source: Some(source),
            } => {
                let source = match source {
                    LogSource::Quickapp => emulator::LogSource::Quickapp,
                    LogSource::System => emulator::LogSource::System,
                };
                let log = d.firmware_log(source, lines)?;
                println!("【{}】", log.path);
                if log.entries.is_empty() {
                    println!("没有匹配的日志");
                }
                for entry in log.entries {
                    print!("[{}] [{}] ", entry.time, entry.task);
                    if let Some(level) = entry.level {
                        print!("[{level}] ");
                    }
                    print!("[{}] ", entry.core);
                    if let Some(tag) = entry.tag {
                        print!("[{tag}] ");
                    }
                    println!("{}", entry.message);
                }
            }
            Self::Logs {
                lines,
                source: None,
            } => {
                let logs = d.logs(lines)?;
                for (title, body) in [
                    ("设备", logs.uart),
                    ("模拟器", logs.qemu),
                    ("蓝牙", logs.companion),
                ] {
                    if !body.is_empty() {
                        println!("【{title}】\n{}", body.trim_end());
                    }
                }
            }
            Self::Screenshot { output, raw } => {
                let shot = d.with_raw_screen(raw).screenshot(output.as_deref()).await?;
                println!("{}", shot.path.display());
            }
            Self::WidgetTree => {
                let tree = d.inspect().await?;
                let mut depths = HashMap::new();
                for n in tree.nodes {
                    let depth = n.parent.and_then(|p| depths.get(&p)).map_or(0, |d| d + 1);
                    depths.insert(n.id, depth);
                    let hidden = if n.visible == Some(false) {
                        "（隐藏）"
                    } else {
                        ""
                    };
                    println!(
                        "{}{}{} {:?} {}",
                        "  ".repeat(depth),
                        n.kind,
                        hidden,
                        n.bounds,
                        n.text.as_deref().unwrap_or("")
                    );
                }
            }
            Self::Wake => println!(
                "{}",
                if d.wake().await?.panel_visible {
                    "已亮屏"
                } else {
                    "已发送唤醒，屏幕尚未点亮"
                }
            ),
            Self::Tap {
                x,
                y,
                duration,
                raw,
            } => {
                d.with_raw_screen(raw).tap([x, y], duration).await?;
            }
            Self::Swipe {
                x,
                y,
                to_x,
                to_y,
                duration,
                raw,
            } => {
                d.with_raw_screen(raw)
                    .swipe([x, y], [to_x, to_y], duration)
                    .await?;
            }
            Self::Button { button, duration } => {
                let key = match button {
                    Button::Home => emulator::Button::Home,
                    Button::Down => emulator::Button::Down,
                    Button::Sport => emulator::Button::Sport,
                };
                d.button(key, duration).await?;
            }
            Self::Crown { steps } => d.crown(steps).await?,
            Self::Sensor { input } => sensor::run(&d, input).await?,
            Self::SetTime { time } => {
                println!("已发送时间  {}", d.set_time(parse_time(&time)?).await?)
            }
            Self::Quickapp(action) => action.run(&d).await?,
            Self::Watchface(action) => action.run(&d).await?,
            Self::Canopus(action) => action.run(&d).await?,
        }
        Ok(())
    }
}

impl Quickapp {
    async fn run(self, d: &Device) -> Result<()> {
        match self {
            Self::List => crate::table(
                &["包名", "名称", "版本"],
                d.apps()
                    .await?
                    .into_iter()
                    .map(|a| vec![a.package, a.name, a.version.to_string()])
                    .collect(),
            ),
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

fn yes_no(v: Option<bool>) -> String {
    match v {
        Some(true) => "是",
        Some(false) => "否",
        None => "未知",
    }
    .into()
}

impl Watchface {
    async fn run(self, d: &Device) -> Result<()> {
        match self {
            Self::List => crate::table(
                &["ID", "名称", "版本", "当前"],
                d.watchfaces()
                    .await?
                    .into_iter()
                    .map(|f| {
                        vec![
                            f.id,
                            f.title.unwrap_or_default(),
                            f.version_code.map_or_else(|| "-".into(), |v| v.to_string()),
                            yes_no(f.current),
                        ]
                    })
                    .collect(),
            ),
            Self::Set { id } => {
                d.set_watchface(&id).await?;
                println!("已切换到 {id}");
            }
            Self::Remove { id } => {
                d.uninstall_watchface(&id).await?;
                println!("已卸载 {id}");
            }
        }
        Ok(())
    }
}

impl Canopus {
    async fn run(self, d: &Device) -> Result<()> {
        let result = match self {
            Self::Info => {
                let info = d.canopus_info().await?;
                println!(
                    "编译目标  {}\n框架修订  {}\n模块数量  {}\n安全模式  {}",
                    info.target_id.as_deref().unwrap_or("未知"),
                    info.framework_revision,
                    info.module_count,
                    yes_no(Some(info.safe_mode))
                );
                if info.error_code != 0 {
                    bail!("设备报告错误 {}", info.error_code);
                }
                return Ok(());
            }
            Self::List => {
                crate::table(
                    &["模块", "版本", "状态", "已启用", "待更新"],
                    d.canopus_modules()
                        .await?
                        .into_iter()
                        .map(|m| {
                            vec![
                                m.id,
                                m.version.to_string(),
                                m.state_name,
                                yes_no(m.enabled),
                                yes_no(Some(m.update_pending)),
                            ]
                        })
                        .collect(),
                );
                return Ok(());
            }
            Self::Enable { id } => d.set_module_enabled(&id, true).await?,
            Self::Disable { id } => d.set_module_enabled(&id, false).await?,
            Self::Activate { id } => d.activate_module(&id).await?,
            Self::Rollback { id, cancel_pending } => d.rollback_module(&id, cancel_pending).await?,
            Self::Remove { id } => d.remove_module(&id).await?,
        };
        println!(
            "{}  {}",
            result.id,
            receipt(result.confirmed, result.reboot_required == Some(true))
        );
        Ok(())
    }
}
