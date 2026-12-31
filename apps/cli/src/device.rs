mod audio;
mod canopus;
mod companion;
mod files;
mod hardware;
mod install;
mod interconnect;
mod logs;
mod offline;
mod quickapp;
mod settings;
mod status;
mod terminal;
mod watchface;
mod widgets;
use crate::help;
use anyhow::{Context, Result, ensure};
use clap::{Args, Subcommand, ValueEnum};
use emulator::{Device, Session, local_host, parse_time};
use std::{collections::BTreeMap, io::Write, path::PathBuf};

#[derive(Clone, Copy, ValueEnum)]
pub enum Switch {
    On,
    Off,
}

impl Switch {
    fn enabled(self) -> bool {
        matches!(self, Self::On)
    }
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Button {
    Home,
    Down,
    Sport,
}

#[derive(Subcommand)]
pub enum Action {
    /// 暂停设备处理器，宿主计时继续
    Pause(crate::Output),
    /// 继续当前已暂停的设备
    Resume(crate::Output),
    /// 查看固件实际提供的 NSH 命令和内置程序
    Commands(crate::Output),
    /// 对已关机的实例进行分区和文件操作
    Offline(crate::CommandGroup<offline::Action>),
    /// 开机，默认等待固件就绪
    Start {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
        /// 本次开放 GDB 和串口，配合已启用的调试服务可使用 shell 和 settings
        #[arg(long)]
        debug: bool,
        /// 启动请求发出后立即返回，用 status 查看就绪状态
        #[arg(long)]
        no_wait: bool,
        /// 等待就绪的秒数，至少为 1，超时后后台继续启动
        #[arg(long, conflicts_with = "no_wait", value_parser = clap::value_parser!(u64).range(1..))]
        timeout: Option<u64>,
    },
    /// 关机，失去响应时可强制停止
    Stop {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
        /// 直接结束模拟器进程，未保存的数据可能丢失
        #[arg(long)]
        force: bool,
    },
    /// 保留存档重启
    Restart {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
        /// 本次开放 GDB 和串口，重启后使用 shell 和 settings 需再次指定
        #[arg(long)]
        debug: bool,
        /// 先强制结束模拟器进程，未保存的数据可能丢失
        #[arg(long)]
        force: bool,
        /// 重新启动后立即返回，用 status 查看就绪状态
        #[arg(long)]
        no_wait: bool,
        /// 等待就绪的秒数，至少为 1，超时后后台继续启动
        #[arg(long, conflicts_with = "no_wait", value_parser = clap::value_parser!(u64).range(1..))]
        timeout: Option<u64>,
    },

    /// 查看运行、连接、校时、调试服务、资源和最近的故障
    Status(status::Options),
    /// 查看与传输设备文件
    Files(crate::CommandGroup<files::Command>),
    /// 通过设备调试服务执行 NSH 命令或进入交互终端，需 --debug 启动。--serial 可直接使用固件串口
    Shell {
        /// 通过固件串口执行单条命令，需要 --debug 启动并开放 NSH
        #[arg(long, requires = "command")]
        serial: bool,
        command: Option<String>,
    },
    /// 输出本次 --debug 启动的 GDB 命令文件，加载符号并接入调试端口
    Gdb,
    /// 为快应用事件请求系统 INFO 日志，需开发初始化。每次开机只生效一次，部分固件会覆盖 DEBUG
    EnableAppEvents(crate::Output),
    /// 查看最近日志或跟随固件日志
    Logs(logs::Options),
    /// 保存实时 PNG 截图，默认写入当前工作目录下的 screenshot.png
    Screenshot {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
        output: Option<PathBuf>,
        /// 保留完整矩形画布，包含屏幕轮廓外的像素
        #[arg(long)]
        raw: bool,
    },
    /// 查看控件层次和页面逻辑坐标。屏幕旋转后请对照截图换算触点
    WidgetTree(widgets::Options),
    /// 通过调试服务调用固件亮屏接口，不模拟触摸或按键
    Wake(crate::Output),
    /// 调用固件灭屏，息屏显示由设备设置决定
    ScreenOff,
    /// 开关本次开机的调试常亮，仍可手动灭屏
    KeepAwake {
        #[arg(value_enum)]
        state: Switch,
    },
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
    SetTime {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
        time: String,
        /// 指定 12 或 24 小时制，省略时保留设备偏好
        #[arg(long)]
        hour_cycle: Option<u8>,
    },
    /// 查看固件支持的设置，读写时需启用调试服务并以 --debug 启动
    #[command(subcommand)]
    Settings(settings::Command),
    /// 查看硬件输入、单位和范围。运行时可设置传感器或查询显示、振动和光学状态
    #[command(args_conflicts_with_subcommands = true)]
    Hardware {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
        #[command(subcommand)]
        input: Option<hardware::Command>,
    },
    /// 查看音频状态、向麦克风输入 WAV 或 PCM 文件、捕获和导出播放数据
    #[command(subcommand)]
    Audio(audio::Command),
    /// 安装、启动和调试快应用，管理应用数据
    #[command(after_help = help::QUICKAPP)]
    Quickapp(crate::CommandGroup<quickapp::Command>),
    /// 向快应用发消息或查看本次运行的双向消息
    Interconnect(crate::CommandGroup<interconnect::Command>),
    /// 管理内置伴侣、模拟手机操作或交给 AstroBox
    Companion(crate::CommandGroup<companion::Command>),
    /// 安装、查看、切换或卸载表盘
    #[command(after_help = help::WATCHFACE)]
    Watchface(crate::CommandGroup<watchface::Command>),
    /// 管理设备上的 Canopus 模块
    Canopus(crate::CommandGroup<canopus::Command>),
}

#[derive(Args)]
pub struct Install {
    /// 显示完整包信息和设备回执
    #[arg(long)]
    details: bool,
    /// 本地安装包路径
    file: PathBuf,
    /// 核对设备上的文件，内容一致时跳过，安装后再次核对
    #[arg(long)]
    if_changed: bool,
}

struct Target<'a>(&'a str);
impl Target<'_> {
    fn device(&self) -> Result<Device> {
        let name = self.0;
        ensure!(!name.contains(','), "仅安装支持同时指定多个实例");
        local_host()?
            .device(name)
            .with_context(|| format!("无法打开实例 {name}"))
    }

    fn session(&self) -> Result<Session> {
        self.device()?.session()
    }
}

impl Action {
    pub async fn run(self, name: &str) -> Result<()> {
        let target = Target(name);
        match self {
            Self::Pause(output) => {
                let changed = target.session()?.pause().await?;
                if output.json {
                    return crate::json(&serde_json::json!({"paused":true,"changed":changed}));
                }
                println!(
                    "{}",
                    if changed {
                        "已暂停"
                    } else {
                        "设备已处于暂停状态"
                    }
                );
            }
            Self::Resume(output) => {
                let changed = target.session()?.resume().await?;
                if output.json {
                    return crate::json(&serde_json::json!({"paused":false,"changed":changed}));
                }
                println!(
                    "{}",
                    if changed {
                        "已继续运行"
                    } else {
                        "设备正在运行"
                    }
                );
            }
            Self::Commands(output) => {
                let names = target.session()?.nsh_commands().await?;
                if output.json {
                    return crate::json(&names);
                }
                println!(
                    "NSH 命令  {}",
                    names.commands.into_iter().collect::<Vec<_>>().join("  ")
                );
                println!(
                    "内置程序  {}",
                    names.apps.into_iter().collect::<Vec<_>>().join("  ")
                );
            }
            Self::Offline(group) => group.command.run(&target.device()?, group.json)?,
            Self::Start {
                json,
                no_wait,
                debug,
                timeout,
            } => status::started(
                json,
                target
                    .device()?
                    .start(emulator::StartOptions {
                        wait: !no_wait,
                        wait_timeout: timeout.map(std::time::Duration::from_secs),
                        debug,
                    })
                    .await?,
            )?,
            Self::Restart {
                json,
                force,
                no_wait,
                timeout,
                debug,
            } => status::started(
                json,
                target
                    .device()?
                    .restart(
                        force,
                        emulator::StartOptions {
                            wait: !no_wait,
                            wait_timeout: timeout.map(std::time::Duration::from_secs),
                            debug,
                        },
                    )
                    .await?,
            )?,
            Self::Stop { force, json } => {
                let stopped = target.device()?.stop(force).await?;
                if json {
                    return crate::json(&stopped);
                }
                println!(
                    "已停止 {}  PID {}  {}",
                    stopped.instance, stopped.pid, stopped.reason
                );
            }
            Self::Status(options) => options.run(&target.device()?).await?,
            Self::Files(group) => files::run(&target.session()?, group.command, group.json).await?,
            Self::Logs(options) => options.run(&target.device()?).await?,
            Self::Shell { serial, command } => {
                let d = target.session()?;
                if serial {
                    println!(
                        "{}",
                        d.serial_shell(&command.context("串口需要单条命令")?)
                            .await?
                    );
                } else {
                    terminal::shell(&d, command).await?;
                }
            }
            Self::Gdb => write!(std::io::stdout(), "{}", target.session()?.gdb_script()?)?,
            Self::EnableAppEvents(output) => {
                let handled = target.session()?.enable_app_events().await?;
                if output.json {
                    return crate::json(&serde_json::json!({"handled":handled}));
                }
                if handled {
                    println!("设备已处理本次开机的 INFO 请求，重复调用不会重设日志级别");
                } else {
                    println!("当前固件未配置日志级别控制，未修改");
                }
            }
            Self::Screenshot { output, raw, json } => {
                let shot = target
                    .session()?
                    .with_raw_screen(raw)
                    .screenshot(output.as_deref())
                    .await?;
                if json {
                    return crate::json(&shot);
                }
                println!(
                    "{}  {}×{}  {}  {}",
                    shot.instance,
                    shot.screen[0],
                    shot.screen[1],
                    if shot.raw {
                        "矩形画布"
                    } else {
                        "屏幕轮廓"
                    },
                    shot.captured
                );
                println!("{}", shot.path.display());
            }
            Self::WidgetTree(options) => options.run(&target.session()?).await?,
            Self::Wake(output) => {
                let sent = target.session()?.wake().await?.sent;
                if output.json {
                    return crate::json(&serde_json::json!({"sent":sent}));
                }
                println!(
                    "{}",
                    if sent {
                        "已发送亮屏请求"
                    } else {
                        "屏幕原本已点亮"
                    }
                );
            }
            Self::ScreenOff => {
                target.session()?.screen_off().await?;
                println!("已请求灭屏");
            }
            Self::KeepAwake { state } => {
                target.session()?.keep_awake(state.enabled()).await?;
                println!(
                    "已{}调试常亮",
                    if state.enabled() { "开启" } else { "关闭" }
                );
            }
            Self::Tap {
                x,
                y,
                duration,
                raw,
            } => {
                target
                    .session()?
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
                target
                    .session()?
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
                target.session()?.button(key, duration).await?;
            }
            Self::Crown { steps } => target.session()?.crown(steps).await?,
            Self::Hardware { input, json } => hardware::run(&target.device()?, input, json).await?,
            Self::Audio(command) => command.run(&target.session()?).await?,
            Self::Settings(command) => command.run(&target.device()?).await?,
            Self::SetTime {
                time,
                hour_cycle,
                json,
            } => {
                let time_sent = target
                    .session()?
                    .set_time(
                        parse_time(&time)?,
                        hour_cycle.map(emulator::HourCycle::try_from).transpose()?,
                    )
                    .await?;
                if json {
                    return crate::json(&serde_json::json!({"time_sent":time_sent}));
                }
                println!("校时请求已入队  {time_sent}");
            }
            Self::Quickapp(group) => group.command.run(target, group.json).await?,
            Self::Interconnect(group) => group.command.run(&target.session()?, group.json).await?,
            Self::Companion(group) => group.command.run(&target.session()?, group.json).await?,
            Self::Watchface(group) => group.command.run(target, group.json).await?,
            Self::Canopus(group) => group.command.run(target, group.json).await?,
        }
        Ok(())
    }
}

fn issues(items: BTreeMap<String, emulator::OperationError>) {
    for (key, reason) in items {
        let item = match key.as_str() {
            "resources" => "宿主资源",
            "diagnostics" => "设备诊断",
            "config" => "调试服务配置",
            "faults" => "故障记录",
            "registers" => "CPU 寄存器",
            "hour_cycle" => "设备时制",
            "storage" => "文件系统",
            "tasks" => "任务表",
            "registration" => "应用登记",
            "guest" => "调试服务",
            "programs" => "程序清单",
            "logs" => "应用日志",
            "environment" => "模块环境",
            "supervisor" => "Supervisor",
            "modules" => "模块清单",
            package => package,
        };
        eprintln!("{item} 不可用  {reason}");
    }
}

fn receipt(status: emulator::install::InstallStatus, reboot: bool) -> &'static str {
    use emulator::install::InstallStatus::*;
    match (status, reboot) {
        (Skipped, _) => "已跳过，内容一致",
        (Confirmed, true) => "已确认，需要重启",
        (Confirmed, false) => "已确认",
        (Accepted, true) => "已接收，等待重启生效",
        (Accepted, false) => "已接收，设备尚未确认结果",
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
