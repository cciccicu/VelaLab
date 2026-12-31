use anyhow::Result;
use clap::Args;
use emulator::{
    BluetoothState, BootState, Device, OverviewOptions, ScreenState, Started, Status,
    faults::FaultReport,
    guest::{GuestDiagnostics, GuestTasks},
};
use std::io::Write;

#[derive(Args)]
pub struct Options {
    /// 显示会话标识和退出详情，运行中另查调试端口、寄存器、时制、时钟和内存池
    #[arg(long)]
    details: bool,
    /// 列出设备任务、CPU 和栈水位
    #[arg(long)]
    tasks: bool,
    /// 查看设备路径所在文件系统的可用空间，如 /data
    #[arg(long, value_name = "DEVICE_PATH")]
    storage: Option<String>,
    /// 给调试服务发送一个整数，额外检查应答
    #[arg(long)]
    challenge: Option<u32>,
}

impl Options {
    pub async fn run(self, d: &Device) -> Result<()> {
        let challenge = self.challenge.map(|token| (d.session(), token));
        let mut overview = d
            .overview(OverviewOptions {
                tasks: self.tasks,
                registers: self.details,
                hour_cycle: self.details,
                storage: self.storage,
                ..Default::default()
            })
            .await?;
        if overview.status.device.pid.is_none() {
            // --details includes live-only information when available.
            // Explicit --tasks and --storage requests still report errors.
            overview.issues.remove("hour_cycle");
            overview.issues.remove("registers");
        }
        status(overview.status, self.details);
        if let Some(cycle) = overview.hour_cycle {
            println!("设备时制  {} 小时", u8::from(cycle));
        }
        if let Some(config) = overview.config {
            crate::instances::print_setup(config);
        }
        let mut out = std::io::stdout();
        if let Some(r) = overview.resources {
            writeln!(
                out,
                "宿主 QEMU  PID {}  常驻 {} B  累计 CPU {} ms",
                r.pid, r.rss_bytes, r.cpu_ms
            )?;
        }
        if let Some(s) = overview.diagnostics {
            diagnostics(s, self.details, &mut out)?;
        }
        if let Some(report) = overview.faults {
            faults(report, d.model().uart, self.details);
        }
        if let Some(tasks) = overview.tasks {
            print_tasks(tasks, &mut out)?;
        }
        if let Some(fs) = overview.storage {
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
        super::issues(overview.issues);
        if let Some((session, challenge)) = challenge {
            let info = session?.guest_info(challenge).await?;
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
        Ok(())
    }
}

fn val(v: Option<u32>) -> String {
    v.map_or_else(|| "-".into(), |n| n.to_string())
}

fn diagnostics(s: GuestDiagnostics, details: bool, out: &mut impl Write) -> Result<()> {
    writeln!(
        out,
        "调试服务 v{} 已响应  运行 {} ms  设备 CPU {}",
        s.info.version,
        s.info.uptime_ms,
        s.cpu_load.as_deref().unwrap_or("固件未提供")
    )?;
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
    if let Some(e) = s.preferences.setup_errno {
        writeln!(out, "初始化设置失败  errno {e}")?;
    }

    if details {
        if let Some(offset) = s.preferences.time_zone_offset {
            writeln!(out, "时区偏移原值 {offset}")?;
        }
        writeln!(
            out,
            "{}  {}  服务启动于虚拟时钟 {} ms",
            s.info.target, s.kernel, s.info.service_start_ms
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
    }
    Ok(())
}

fn faults(report: FaultReport, uart: u8, details: bool) {
    if let Some(reset) = report.last_reset {
        println!(
            "最近复位  第 {} 次  {}  {}",
            reset.generation, reset.at, reset.reason
        );
    }
    if let Some(sample) = report.live {
        println!("当前 CPU  {}", sample.qmp);
        registers(sample.registers);
    } else if let Some(error) = report.live_error {
        println!("当前 CPU  {error}");
    }
    if details && report.uart.is_empty() {
        println!("uart{uart}.log 末尾 128 KiB 未发现已识别的异常、断言或 panic");
    }
    for fault in report.uart {
        println!("uart{uart}.log  {}", fault.reason);
        if details && let Some(regs) = fault.registers {
            registers(regs);
        }
    }
}

fn print_tasks(tasks: GuestTasks, out: &mut impl Write) -> Result<()> {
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
    Ok(())
}

pub fn started(result: Started) {
    status(result.status, true);
    if let Some(prefs) = result.guest_preferences {
        println!(
            "固件保存的语言和时区  {}  {}",
            prefs.locale.as_deref().unwrap_or("-"),
            prefs.time_zone.as_deref().unwrap_or("-")
        );
    }
}

fn local_time(value: Option<&str>) -> String {
    let Some(value) = value else {
        return "时间未知".into();
    };
    match chrono::DateTime::parse_from_rfc3339(value) {
        Ok(at) => at
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M:%S %:z")
            .to_string(),
        Err(_) => value.into(),
    }
}

fn status(s: Status, details: bool) {
    let d = s.device;
    let running = d.pid.is_some();
    println!(
        "{}  {} ({})  固件 {}  {}",
        d.instance,
        crate::instances::device_name(&d),
        d.model,
        d.version,
        if !running {
            "已停止"
        } else if s.probe.as_ref().is_some_and(|p| p.paused()) {
            "已暂停"
        } else {
            "运行中"
        }
    );

    if let Some(session) = &s.session {
        let label = if running {
            "启动时间"
        } else {
            "上次运行"
        };
        println!("{label}  {}", local_time(s.started.as_deref()));
        if details {
            println!("会话标识  {session}");
        }
    }
    if details && let Some(generation) = s.boot_generation {
        println!("复位代次  {generation}");
    }
    if let Some(exit) = s.exit {
        let reason = match (exit.reason.as_deref(), exit.code) {
            (Some("host-qmp-quit"), Some(0)) => "正常关闭",
            (Some("host-qmp-quit"), _) => "宿主请求关闭，未确认正常退出",
            (Some("guest-shutdown"), _) => "设备请求关机",
            (Some("guest-panicked"), _) => "固件崩溃",
            (Some(reason), _) => reason,
            (None, _) if exit.requested.as_deref() == Some("forced") => "宿主请求强制关闭",
            _ => "原因未知",
        };
        println!("最近退出  {}  {reason}", local_time(exit.at.as_deref()));
        if let Some(code) = exit.code
            && (details || code != 0)
        {
            println!("退出码    {code}");
        }
        if details {
            if let Some(raw) = exit.reason.as_deref()
                && raw != reason
            {
                println!("退出事件  {raw}");
            }
            if let Some(request) = exit.requested {
                println!("退出请求  {request}");
            }
        }
    }
    if running {
        println!(
            "本次调试端口  {}",
            if s.debug.is_some() {
                "已开放"
            } else {
                "未开放"
            }
        );
    }
    if details && let Some(ports) = s.debug {
        println!("GDB  target remote 127.0.0.1:{}", ports.gdb);
        println!("UART  127.0.0.1:{}", ports.uart);
    }
    if let Some(ref p) = s.probe {
        if p.qmp != "running" && !p.paused() {
            println!("虚拟机状态  {}", p.qmp);
        }
        println!(
            "屏幕  {}",
            match p.screen_state() {
                ScreenState::Off => "已熄灭",
                ScreenState::AlwaysOn => "息屏表盘",
                ScreenState::Awake => "已点亮",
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
            if let Some(p) = s.probe
                && !p.bt_page_scan
            {
                println!("蓝牙  尚未开放连接");
            }
            return;
        }
        Some(BootState::Failed { error }) => {
            eprintln!("固件启动检查失败  {error}");
            return;
        }
        Some(BootState::Ready) => println!("固件  已就绪"),
    }
    let connection = match s.bluetooth {
        Some(BluetoothState::AstroBox) => "已交给 AstroBox，请在外部查看连接状态",
        Some(BluetoothState::Connected) => "已连接",
        Some(BluetoothState::Lost) => "连接中断",
        Some(BluetoothState::Disconnected) => "未连接",
        Some(BluetoothState::Connecting) => "连接中",
        None => "未知",
    };
    println!("蓝牙  {connection}");
    if let Some(ref time) = s.time_sent {
        println!("最近入队的校时请求  {time}");
    }
    if let Some(e) = s.clock_error {
        eprintln!("自动校时失败  {e}");
    } else if s.time_sent.is_none() {
        println!("等待首次校时，若设备显示配对请求，请在设备上确认");
    }
}

fn registers(r: emulator::faults::Registers) {
    println!(
        "PC {:#010x}  LR {:#010x}  SP {:#010x}  xPSR {:#010x}  异常号 {}",
        r.pc, r.lr, r.sp, r.xpsr, r.exception
    );
}
