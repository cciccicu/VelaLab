mod quickapp;
mod sensor;
mod tools;
use anyhow::{Context, Result, ensure};
use clap::{Subcommand, ValueEnum};
use emulator::{BluetoothState, BootState, Device, Started, Status, local_host, parse_time};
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
    /// 系统视图、快应用状态和页面路由
    Navigation,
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
        /// 等待就绪的秒数，超时后后台继续启动
        #[arg(long, conflicts_with = "no_wait", value_parser = clap::value_parser!(u64).range(1..))]
        timeout: Option<u64>,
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
        /// 等待就绪的秒数，超时后后台继续启动
        #[arg(long, conflicts_with = "no_wait", value_parser = clap::value_parser!(u64).range(1..))]
        timeout: Option<u64>,
    },
    /// 查看设备、连接和最近一次校时状态
    Status,
    /// 查看最近复位、串口异常和当前 CPU 寄存器，无需 Guest Tools
    Faults,
    /// 管理实例原生 Guest Tools 和在线文件
    #[command(subcommand)]
    Tools(tools::Command),
    /// 在固件开放的 NSH 串口执行一条命令，须先使用 --debug 启动
    Nsh { command: String },
    /// 查看最近的日志
    Logs {
        /// 读取固件保存的日志，省略时查看串口、模拟器和蓝牙输出
        #[arg(long, value_enum)]
        source: Option<LogSource>,
        /// 从运行中的设备读取一批日志，需要 Guest Tools
        #[arg(long, requires = "source", conflicts_with = "follow")]
        online: bool,
        /// 从运行中的固件持续读新日志，需要 Guest Tools
        #[arg(long, short = 'f', requires = "source")]
        follow: bool,
        /// 固件错误级别、断言和 JS 异常
        #[arg(long, requires = "source")]
        errors: bool,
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
    WidgetTree {
        /// 显示 LVGL 显示层、交互标志和裁剪前坐标
        #[arg(long)]
        details: bool,
        /// 仅显示裁剪后矩形包含该屏幕像素的控件，不发送触摸
        #[arg(long, num_args = 2, value_names = ["X", "Y"])]
        at: Vec<u16>,
        /// 持续采样，页面内容变化时输出，Ctrl+C 结束
        #[arg(long)]
        watch: bool,
    },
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
    Install {
        file: PathBuf,
        /// 用 Guest Tools 核对 RPK 程序文件或表盘二进制，内容一致时跳过，安装后再次核对
        #[arg(long)]
        if_changed: bool,
    },
    /// 管理设备上的快应用
    #[command(subcommand)]
    Quickapp(quickapp::Command),
    /// 管理设备上的表盘
    #[command(subcommand)]
    Watchface(Watchface),
    /// 管理设备上的 Canopus 模块
    #[command(subcommand)]
    Canopus(Canopus),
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
    /// 通过 Guest Tools 区分表盘内的 Supervisor 资源、运行节点与持久数据
    Status,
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

fn started(result: Started) {
    status(result.status);
    if let Some(prefs) = result.guest_preferences {
        println!(
            "固件保存的语言和时区  {}  {}",
            prefs.locale.as_deref().unwrap_or("-"),
            prefs.time_zone.as_deref().unwrap_or("-")
        );
    }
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
        if p.qmp != "running" {
            println!("虚拟机状态  {}", p.qmp);
        }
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

async fn install(name: &str, file: PathBuf, if_changed: bool) -> Result<()> {
    let names = name.split(',').map(str::to_owned).collect::<Vec<_>>();
    ensure!(!names.iter().any(String::is_empty), "安装目标名称不能为空");
    let batch = emulator::install::deploy(&local_host()?, &file, &names, if_changed).await?;
    for d in batch.devices {
        match d.outcome {
            Ok(r) => {
                let installed = r.observed;
                let ack = receipt(
                    installed.confirmed(),
                    installed.reboot_required() == Some(true),
                );
                if let Some(v) = r.verification {
                    let status = if v.skipped {
                        "内容一致，未重装".to_owned()
                    } else {
                        format!("安装{ack}")
                    };
                    println!(
                        "{}  {}  已核对 {} 个文件 {} B",
                        d.instance, status, v.files, v.bytes
                    );
                } else {
                    println!("{}  安装{}", d.instance, ack);
                }
            }
            Err(e) => eprintln!("部署到 {} 失败，{}", d.instance, e.message),
        }
    }
    ensure!(batch.failed == 0, "{} 台设备安装失败", batch.failed);
    Ok(())
}

impl Action {
    pub async fn run(self, name: &str) -> Result<()> {
        if let Self::Install { file, if_changed } = self {
            return install(name, file, if_changed).await;
        }
        ensure!(!name.contains(','), "仅安装支持同时指定多个实例");
        let d = local_host()?
            .device(name)
            .with_context(|| format!("无法打开实例 {name}"))?;
        match self {
            Self::Install { .. } => unreachable!(),
            Self::Start {
                no_wait,
                debug,
                timeout,
            } => started(
                d.start(emulator::StartOptions {
                    wait: !no_wait,
                    wait_timeout: timeout.map(std::time::Duration::from_secs),
                    debug,
                })
                .await?,
            ),
            Self::Restart {
                force,
                no_wait,
                timeout,
                debug,
            } => started(
                d.restart(
                    force,
                    emulator::StartOptions {
                        wait: !no_wait,
                        wait_timeout: timeout.map(std::time::Duration::from_secs),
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
            Self::Faults => {
                let report = d.faults().await?;
                println!("运行会话  {}", report.session);
                if let Some(reset) = report.last_reset {
                    println!(
                        "本次运行第 {} 次复位  {}  {}",
                        reset.generation, reset.at, reset.reason
                    );
                }
                if let Some(sample) = report.live {
                    println!("当前 CPU  {}", sample.qmp);
                    registers(sample.registers);
                } else if let Some(error) = report.live_error {
                    println!("当前 CPU  {error}");
                } else {
                    println!("实例已停止");
                }
                if report.uart.is_empty() {
                    println!("串口末尾 128 KiB 未发现已识别的异常、断言或 panic");
                }
                for fault in report.uart {
                    println!("串口记录  {}", fault.reason);
                    if let Some(regs) = fault.registers {
                        registers(regs);
                    }
                }
            }
            Self::Tools(op) => tools::run(&d, op).await?,
            Self::Nsh { command } => println!("{}", d.nsh(&command).await?),
            Self::Logs {
                lines,
                source: Some(source),
                follow,
                online,
                errors,
            } => {
                let source = match source {
                    LogSource::Quickapp => emulator::LogSource::Quickapp,
                    LogSource::Navigation => emulator::LogSource::Navigation,
                    LogSource::System => emulator::LogSource::System,
                };
                if follow || online {
                    let mut cursor = None;
                    loop {
                        let n = if cursor.is_none() { lines } else { 500 };
                        let batch = d.guest_log(source, n, errors, cursor.as_ref()).await?;
                        if cursor.is_none() || batch.gap {
                            println!("【{}】", batch.cursor.path());
                        }
                        if batch.gap {
                            eprintln!("日志已轮转、设备重启或已超过追踪窗口");
                        }
                        if cursor.is_some() && batch.truncated {
                            eprintln!("本批日志超过 500 条，仅显示最新记录");
                        }
                        print_entries(batch.entries)?;
                        if online {
                            return Ok(());
                        }
                        cursor = Some(batch.cursor);
                        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                    }
                }
                let log = d.firmware_log(source, lines, errors)?;
                println!("【{}】", log.path);
                if log.entries.is_empty() {
                    println!("没有匹配的日志");
                }
                print_entries(log.entries)?;
            }
            Self::Logs {
                lines,
                source: None,
                ..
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
                let shot = d
                    .session()?
                    .with_raw_screen(raw)
                    .screenshot(output.as_deref())
                    .await?;
                println!("{}", shot.path.display());
            }
            Self::WidgetTree { details, watch, at } => {
                let session = d.session()?;
                let mut after = None;
                loop {
                    let mut tree = if watch {
                        session.wait_for_widgets(None, after.as_deref()).await?
                    } else {
                        session.inspect().await?
                    };
                    if let [x, y] = at.as_slice() {
                        tree.retain_at([*x, *y])?;
                    }
                    if details || watch {
                        println!("【{:?}  {}】", tree.layer, tree.revision);
                    }
                    let mut depths = HashMap::new();
                    for n in tree.nodes {
                        let depth = n.parent.and_then(|p| depths.get(&p)).map_or(0, |d| d + 1);
                        depths.insert(n.id, depth);
                        let hidden = if n.visible == Some(false) {
                            "（隐藏）"
                        } else {
                            ""
                        };
                        print!(
                            "{}{}{} {:?} {}",
                            "  ".repeat(depth),
                            n.kind,
                            hidden,
                            n.bounds,
                            n.text.as_deref().unwrap_or("")
                        );
                        if details {
                            print!("  #{}", n.id);
                            if let Some(bounds) = n.unclipped_bounds {
                                print!(" 原始 {bounds:?}");
                            }
                            if !n.properties.is_empty() {
                                print!(" {:?}", n.properties);
                            }
                        }
                        println!();
                    }
                    if !watch {
                        break;
                    }
                    after = Some(tree.revision);
                    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                }
            }
            Self::Wake => println!(
                "{}",
                if d.session()?.wake().await?.panel_visible {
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
                d.session()?
                    .with_raw_screen(raw)
                    .tap([x, y], duration)
                    .await?;
            }
            Self::Swipe {
                x,
                y,
                to_x,
                to_y,
                duration,
                raw,
            } => {
                d.session()?
                    .with_raw_screen(raw)
                    .swipe([x, y], [to_x, to_y], duration)
                    .await?;
            }
            Self::Button { button, duration } => {
                let key = match button {
                    Button::Home => emulator::Button::Home,
                    Button::Down => emulator::Button::Down,
                    Button::Sport => emulator::Button::Sport,
                };
                d.session()?.button(key, duration).await?;
            }
            Self::Crown { steps } => d.session()?.crown(steps).await?,
            Self::Sensor { input } => sensor::run(&d.session()?, input).await?,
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
            Self::Status => {
                let state = d.canopus_environment().await?;
                if state.installers.is_empty() {
                    println!("市场表盘中未发现 Supervisor 资源");
                }
                for (face, targets) in state.installers {
                    println!("表盘 {face} 携带  {}", targets.join("  "));
                }
                println!(
                    "/dev/canopus  {}",
                    if state.device_node {
                        "存在，使用 canopus info 确认响应和目标"
                    } else {
                        "不存在，尚未观察到 Supervisor 运行节点"
                    }
                );
                println!(
                    "/data/canopus  {}",
                    if state.data_directory {
                        "存在"
                    } else {
                        "不存在"
                    }
                );
                if let Some(bytes) = state.registry_bytes {
                    println!("注册表  {bytes} B");
                }
                for dir in state.module_data {
                    println!("模块数据  {dir}");
                }
                for dir in state.resources {
                    println!("模块资源  {dir}");
                }
                for file in state.inbox {
                    println!("收件箱  {file}");
                }
                return Ok(());
            }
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
                    println!("Supervisor 最近错误码  {}", info.error_code);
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

fn registers(r: emulator::faults::Registers) {
    println!(
        "PC {:#010x}  LR {:#010x}  SP {:#010x}  xPSR {:#010x}  异常号 {}",
        r.pc, r.lr, r.sp, r.xpsr, r.exception
    );
}

fn print_entries(entries: impl IntoIterator<Item = emulator::LogEntry>) -> Result<()> {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    for entry in entries {
        write!(out, "[{}] [{}] ", entry.time, entry.task)?;
        if let Some(level) = entry.level {
            write!(out, "[{level}] ")?;
        }
        write!(out, "[{}] ", entry.core)?;
        if let Some(tag) = entry.tag {
            write!(out, "[{tag}] ")?;
        }
        writeln!(out, "{}", entry.message)?;
    }
    Ok(())
}
