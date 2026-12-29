use anyhow::Result;
use clap::Subcommand;
use emulator::{Device, guest::GuestSettings};
use std::{io::Write, path::PathBuf};

#[derive(Subcommand)]
pub enum Command {
    /// 使用调试实例内的原厂 NSH，省略命令时保持交互
    Shell { command: Option<String> },
    /// 设备内核、负载、内存池、时钟、原生任务和宿主进程占用
    Diag,
    /// 实时任务列表，含 CPU、优先级和栈水位
    Tasks,
    /// 读取所在文件系统的块大小和可用空间
    Storage {
        #[arg(default_value = "/data")]
        path: String,
    },
    /// 列出设备目录，默认从根目录开始
    Ls {
        #[arg(default_value = "/")]
        path: String,
    },
    /// 文件类型、权限、长度和修改时间
    Stat { path: String },
    /// 下载到新的本地文件
    Get { path: String, output: PathBuf },
    /// 上传普通文件，分帧写入同目录临时文件后改名
    Put {
        input: PathBuf,
        path: String,
        #[arg(long)]
        replace: bool,
    },
    /// 新建设备目录
    Mkdir { path: String },
    /// 同一设备文件系统内移动或重命名，不覆盖已有条目
    Mv { path: String, dest: String },
    /// 删除单个文件或空目录
    Rm { path: String },
    /// 关机时安装并启用，后续开机自动运行
    Enable {
        /// 允许首次虚拟配对确认，跳过新手教程并同步语言，默认 zh_CN
        #[arg(long,num_args=0..=1,default_missing_value="zh_CN",value_name="LOCALE")]
        setup: Option<String>,
    },
    /// 关机时恢复原始启动卷，保留设置
    Disable,
    /// 关机时移除服务和设置，保留设备上的用户文件
    Remove,
    /// 检查本实例的启用设置，无需设备响应
    Status,
    /// 输出本次 --debug 启动的 GDB 命令文件，加载设备端源码符号并接入本机端口
    Gdb,
    /// 向设备发送可选整数，读取回显和两种运行时钟
    Info { challenge: Option<u32> },
}

pub async fn run(d: &Device, command: Command) -> Result<()> {
    let mut out = std::io::stdout();
    let val = |v: Option<u32>| v.map(|n| n.to_string()).unwrap_or_else(|| "-".into());
    match command {
        Command::Shell { command } => shell(d, command).await?,
        Command::Gdb => write!(out, "{}", d.guest_gdb()?)?,
        Command::Tasks => {
            let tasks = d.guest_tasks().await?;
            writeln!(
                out,
                "  PID  组号  优先级     CPU  栈已用/容量 (B)   状态和任务名"
            )?;
            for t in tasks.entries {
                writeln!(
                    out,
                    "{:5} {:5} {:>6} {:>8} {:>7}/{:<7}  {}  {}",
                    t.pid,
                    val(t.group),
                    t.priority,
                    t.usage.cpu_load.as_deref().unwrap_or("-"),
                    val(t.usage.stack_used_bytes),
                    val(t.usage.stack_bytes),
                    t.state,
                    t.name
                )?;
            }
            if !tasks.missing.is_empty() {
                writeln!(out, "采样期间消失的任务  {:?}", tasks.missing)?;
            }
        }
        Command::Storage { path } => {
            let fs = d.guest_storage(&path).await?;
            writeln!(
                out,
                "{}  文件系统 {:#x}  块 {} B",
                fs.path, fs.fs_type, fs.block_bytes
            )?;
            writeln!(
                out,
                "容量 {} B  空闲 {} B  可用 {} B",
                fs.total_bytes, fs.free_bytes, fs.available_bytes
            )?;
        }
        Command::Diag => {
            let s = d.guest_diagnostics().await?;
            writeln!(
                out,
                "设备语言 {}  新手引导 {}",
                s.preferences.locale.as_deref().unwrap_or("未设置"),
                match s.preferences.tutorial {
                    Some(true) => "启用",
                    Some(false) => "关闭",
                    None => "未设置",
                }
            )?;
            if let Some(zone) = &s.preferences.time_zone {
                writeln!(out, "已保存时区 {zone}")?;
            }
            if let Some(offset) = s.preferences.time_zone_offset {
                writeln!(out, "时区偏移原值 {offset}")?;
            }
            if let Some(e) = s.preferences.setup_errno {
                writeln!(out, "初始化设置失败  errno {e}")?;
            }
            writeln!(
                out,
                "{}  {}  CPU {}",
                s.info.target,
                s.kernel,
                s.cpu_load.as_deref().unwrap_or("固件未提供")
            )?;
            writeln!(
                out,
                "velalab  CPU {}  栈水位 {} / {} B  {}",
                s.service.cpu_load.as_deref().unwrap_or("-"),
                val(s.service.stack_used_bytes),
                val(s.service.stack_bytes),
                match s.service.stack_in_extension {
                    Some(true) => "栈位于扩展 RAM",
                    Some(false) => "栈在扩展 RAM 之外",
                    None => "栈位置未知",
                }
            )?;
            writeln!(
                out,
                "设备运行 {} ms  QEMU 虚拟时间 {} ms",
                s.info.uptime_ms, s.info.virtual_ms
            )?;
            writeln!(
                out,
                "设备 Unix 时间 {} ms  宿主 Unix 时间 {} ms",
                s.info.realtime_ms, s.host_time_ms
            )?;
            for heap in &s.heaps {
                writeln!(
                    out,
                    "{}  已用 {} / {} B  空闲 {} B  最大空闲块 {} B",
                    heap.name,
                    heap.used_bytes,
                    heap.total_bytes,
                    heap.free_bytes,
                    heap.largest_free_bytes
                )?;
            }
            writeln!(
                out,
                "宿主 QEMU  PID {}  常驻 {} B  累计 CPU {} ms",
                s.qemu_pid, s.qemu_rss_bytes, s.qemu_cpu_ms
            )?;
        }
        Command::Ls { path } => {
            let entries = d.guest_list(&path).await?;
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
            let s = d.guest_stat(&path).await?;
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
        Command::Get { path, output } => writeln!(
            out,
            "已下载 {} B 到 {}",
            d.guest_get(&path, &output).await?,
            output.display()
        )?,
        Command::Put {
            input,
            path,
            replace,
        } => writeln!(
            out,
            "已上传 {} B 到 {path}",
            d.guest_put(&input, &path, replace).await?
        )?,
        Command::Mkdir { path } => {
            d.guest_mkdir(&path).await?;
            writeln!(out, "已创建 {path}")?;
        }
        Command::Mv { path, dest } => {
            d.guest_rename(&path, &dest).await?;
            writeln!(out, "已移动到 {dest}")?;
        }
        Command::Rm { path } => {
            d.guest_remove(&path).await?;
            writeln!(out, "已删除 {path}")?;
        }
        Command::Enable { setup } => {
            d.configure_guest(Some(GuestSettings {
                enabled: true,
                setup,
            }))?;
            writeln!(out, "Guest Tools 已启用，开机后自动运行")?;
        }
        Command::Disable => {
            d.disable_guest()?;
            writeln!(out, "Guest Tools 已关闭")?;
        }
        Command::Remove => {
            d.configure_guest(None)?;
            writeln!(out, "Guest Tools 已移除")?;
        }
        Command::Status => match d.guest_settings()? {
            None => writeln!(out, "Guest Tools 未安装")?,
            Some(settings) => {
                let state = if settings.enabled {
                    "已启用"
                } else {
                    "已关闭"
                };
                writeln!(out, "Guest Tools {state}")?;
                match settings.setup {
                    Some(locale) => {
                        writeln!(out, "初始化设置  自动确认首次虚拟配对，目标语言 {locale}")?
                    }
                    None => writeln!(out, "初始化设置  手动确认首次配对")?,
                }
            }
        },
        Command::Info { challenge } => {
            let info = d.guest_info(challenge.unwrap_or_default()).await?;
            writeln!(
                out,
                "{}  Guest Tools v{}  回显 {}  请求数 {}",
                info.target, info.version, info.echo, info.requests
            )?;
            writeln!(
                out,
                "设备运行 {} ms  QEMU 虚拟时间 {} ms  服务启动于虚拟时钟 {} ms",
                info.uptime_ms, info.virtual_ms, info.service_start_ms
            )?;
        }
    }
    Ok(())
}

async fn shell(d: &Device, command: Option<String>) -> Result<()> {
    if let Some(command) = command {
        let output = d.guest_command(&command).await?;
        let mut stdout = std::io::stdout();
        stdout.write_all(&output)?;
        stdout.flush()?;
        return Ok(());
    }
    let mut term = d.guest_terminal().await?;
    let result = interact(&mut term).await;
    // A broken output pipe or unreadable stdin must not keep the firmware
    // terminal busy until its idle lease runs out.
    if result.is_err() {
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), term.close()).await;
    }
    result
}

async fn interact(term: &mut emulator::guest::GuestTerminal) -> Result<()> {
    use std::{
        io::{self, BufRead},
        sync::mpsc,
        time::Duration,
    };
    let mut stdout = io::stdout();
    // Keep draining the device while a line editor owns stdin. A
    // detached reader won't keep the CLI alive after remote EOF.
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            if tx.send(line).is_err() {
                return;
            }
        }
        let _ = tx.send(Ok("exit".into()));
    });
    let mut pending = Vec::new();
    let mut delay = 10;
    loop {
        if pending.is_empty()
            && let Ok(line) = rx.try_recv()
        {
            pending = line?.into_bytes();
            pending.push(b'\n');
        }
        let frame = term.step(&pending).await?;
        pending.drain(..frame.written);
        if !frame.output.is_empty() {
            stdout.write_all(&frame.output)?;
            stdout.flush()?;
        }
        if frame.closed {
            return Ok(());
        }
        if frame.written == 0 && frame.output.is_empty() {
            tokio::time::sleep(Duration::from_millis(delay)).await;
            delay = (delay * 2).min(250);
        } else {
            delay = 10;
        }
    }
}
