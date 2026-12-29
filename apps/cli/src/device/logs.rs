use anyhow::{Context, Result};
use clap::{Args, ValueEnum};
use emulator::Device;
use std::io::Write;

#[derive(Clone, Copy, ValueEnum)]
pub enum LogSource {
    Quickapp,
    /// 系统视图、快应用状态和页面路由
    Navigation,
    System,
}

#[derive(Args)]
pub struct Options {
    /// 按分类读取固件日志，省略时查看串口、模拟器和蓝牙输出
    #[arg(long, value_enum)]
    source: Option<LogSource>,
    /// 从运行中的固件持续读新日志，需要 Guest Tools
    #[arg(long, short = 'f', requires = "source")]
    follow: bool,
    /// 固件错误级别、断言和 JS 异常
    #[arg(long, requires = "source")]
    errors: bool,
    #[arg(short = 'n', long, default_value_t = 40)]
    lines: usize,
}

impl Options {
    pub async fn run(self, d: &Device) -> Result<()> {
        let Self {
            source,
            lines,
            follow,
            errors,
        } = self;
        let Some(source) = source else {
            let logs = d.logs(lines)?;
            for (title, body) in [
                ("设备", logs.uart),
                ("模拟器", logs.qemu),
                ("蓝牙", logs.companion),
            ] {
                if !body.is_empty() {
                    writeln!(std::io::stdout(), "【{title}】\n{}", body.trim_end())?;
                }
            }
            return Ok(());
        };
        let source = match source {
            LogSource::Quickapp => emulator::LogSource::Quickapp,
            LogSource::Navigation => emulator::LogSource::Navigation,
            LogSource::System => emulator::LogSource::System,
        };

        let live = follow.then(|| d.session()).transpose()?;
        let mut cursor = None;
        loop {
            let n = if cursor.is_none() { lines } else { 500 };
            let batch = match &live {
                Some(session) => session.read_log(source, n, errors, cursor.as_ref()).await?,
                None => d.read_log(source, n, errors, None).await?,
            };
            if cursor.is_none() || batch.gap {
                writeln!(
                    std::io::stdout(),
                    "【{}  {}】",
                    if batch.live { "实时" } else { "存档" },
                    batch.path
                )?;
            }
            if batch.gap {
                eprintln!("记录不连续，日志已轮转、设备重启或已超过追踪窗口");
            }
            if batch.truncated {
                eprintln!("日志已截断，仅显示最近记录");
            }
            if !follow && batch.entries.is_empty() {
                writeln!(std::io::stdout(), "没有匹配的日志")?;
            }
            print_entries(batch.entries)?;
            if !follow {
                return Ok(());
            }
            cursor = Some(batch.cursor.context("实时日志未返回续读位置")?);
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        }
    }
}

fn print_entries(entries: impl IntoIterator<Item = emulator::LogEntry>) -> Result<()> {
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
