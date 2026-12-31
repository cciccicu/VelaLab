use anyhow::{Context, Result};
use clap::{Args, ValueEnum};
use emulator::Device;
use std::io::Write;

#[derive(Clone, Copy, ValueEnum)]
pub enum LogSource {
    /// 快应用控制台、脚本异常和调用栈
    Quickapp,
    /// 系统视图、快应用状态和页面路由
    Navigation,
    /// 全部系统日志
    System,
}

#[derive(Args)]
pub struct Options {
    /// 输出 JSON，--follow 每批输出一行
    #[arg(long)]
    json: bool,
    /// 按分类读取固件日志，省略时查看最近一次运行的串口、模拟器和蓝牙输出
    #[arg(long, value_enum, value_name = "分类")]
    source: Option<LogSource>,
    /// 持续读取新日志，需指定 --source 并启用设备调试服务
    #[arg(long, short = 'f', requires = "source")]
    follow: bool,
    /// 只看固件错误、断言和脚本异常，需指定 --source
    #[arg(long, requires = "source")]
    errors: bool,
    /// 每个来源最多返回的记录数，范围 1 到 500
    #[arg(short = 'n', long, default_value_t = 40)]
    lines: usize,
}

impl Options {
    pub async fn run(self, d: &Device) -> Result<()> {
        let Self {
            json,
            source,
            lines,
            follow,
            errors,
        } = self;
        let Some(source) = source else {
            let logs = d.logs(lines)?;
            if json {
                return crate::json(&logs);
            }
            let label = if logs.running {
                "当前运行"
            } else {
                "上次运行 · 已结束"
            };
            writeln!(
                std::io::stdout(),
                "【{label}  {}  {}】  {}",
                logs.instance,
                logs.session,
                logs.path.display()
            )?;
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
            let show =
                cursor.is_none() || batch.gap || batch.truncated || !batch.entries.is_empty();
            if json && show {
                // The continuation cursor is private to this invocation of --follow.
                let report = serde_json::json!({
                    "path":batch.path,"live":batch.live,"entries":batch.entries,
                    "gap":batch.gap,"truncated":batch.truncated
                });
                if !follow {
                    return crate::json(&report);
                }
                crate::json_line(&report)?;
            } else if show {
                if cursor.is_none() || batch.gap {
                    writeln!(
                        std::io::stdout(),
                        "【{}  {}】",
                        if batch.live { "实时" } else { "存档" },
                        batch.path
                    )?;
                }
                if batch.gap {
                    eprintln!("无法确认日志续读位置，部分记录可能重复或缺失");
                }
                if batch.truncated {
                    eprintln!("日志已截断，仅显示最近记录");
                }
                if !follow && batch.entries.is_empty() {
                    writeln!(std::io::stdout(), "没有匹配的日志")?;
                }
                print_entries(batch.entries)?;
            }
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
