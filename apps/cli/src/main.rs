// Keep already completed operations and per-device errors visible even if a
// downstream reader closes stdout before the last result.
static OUTPUT_ERROR: std::sync::OnceLock<std::io::Error> = std::sync::OnceLock::new();
fn output(args: std::fmt::Arguments<'_>, newline: bool) {
    use std::io::Write;
    if OUTPUT_ERROR.get().is_some() {
        return;
    }
    let mut out = std::io::stdout().lock();
    if let Err(e) = out.write_fmt(args).and_then(|_| {
        if newline {
            out.write_all(b"\n")
        } else {
            Ok(())
        }
    }) {
        let _ = OUTPUT_ERROR.set(e);
    }
}
macro_rules! print {
    ($($arg:tt)*) => { $crate::output(format_args!($($arg)*), false) };
}
macro_rules! println {
    () => { $crate::output(format_args!(""), true) };
    ($($arg:tt)*) => { $crate::output(format_args!($($arg)*), true) };
}

mod config;
mod device;
mod help;
mod instances;
mod lvgl;
mod project;
mod report;
mod toolchain;
mod watchface;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::process::ExitCode;
use unicode_width::UnicodeWidthStr;

#[derive(Parser)]
#[command(
    name = "velalab", bin_name = "velalab", version, subcommand_value_name = "命令",
    override_help = help::HOME, mut_subcommands = help::localize
)]
struct Cli {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// 在当前目录创建工程，已有同名文件不会被覆盖
    #[command(after_help = help::INIT)]
    Init(CommandGroup<project::Init>),
    /// 构建当前目录或指定工程，输出构建产物的路径
    #[command(
        after_help = help::BUILD
    )]
    Build(project::Build),
    /// 列出表盘或 Canopus 模块的编译目标
    #[command(
        after_help = help::TARGETS
    )]
    Targets(project::Targets),
    /// 查找工程入口，或查看快应用、表盘及模块安装包的信息
    #[command(after_help = help::INSPECT)]
    Inspect(project::Inspect),
    /// 将表盘中的图片、脚本和清单解包到新目录
    #[command(after_help = help::UNPACK)]
    Unpack(project::Unpack),
    /// 查询表盘数据源和运动跳转，生成字体图片
    #[command(after_help = help::WATCHFACE_TOOLS)]
    Watchface(watchface::Tools),
    /// 编码、解码、转码和检查 LVGL 图片
    #[command(after_help = help::LVGL)]
    Lvgl(lvgl::Tools),
    /// 检查和管理各类工程需要的编译工具
    #[command(
        subcommand,
        after_help = help::TOOLCHAIN
    )]
    Toolchain(toolchain::Toolchain),
    /// 查看或修改全局配置（如用户数据目录位置）
    #[command(subcommand)]
    Config(config::Config),
    /// 检查是否有新版本（只读检查，不自动覆盖安装）
    #[command(alias = "update")]
    CheckUpdate(Output),
    /// 官方模拟器（不建议使用），通用镜像与真机固件有差异
    #[command(disable_help_flag = true)]
    Official {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<std::ffi::OsString>,
    },
    /// 查看可用机型和固件，创建、配置或删除模拟器实例
    #[command(
        subcommand,
        after_help = help::EMULATOR
    )]
    Emulator(instances::Emulator),
    /// 控制模拟器、管理设备上的应用和资源、查看调试信息
    #[command(mut_subcommands = device_help, after_help = help::DEVICE)]
    Device {
        /// 用 velalab emulator list 查看实例标识。安装时可用逗号分隔多个标识
        instance: String,
        #[command(subcommand)]
        action: device::Action,
    },
}

// clap only carries required positional arguments into the immediate child's usage.
// Preserve the instance key when a resource command builds its own subcommands.
fn device_help(command: clap::Command) -> clap::Command {
    command.defer(|mut resource| {
        if let Some((parent, name)) = resource.get_bin_name().and_then(|n| n.rsplit_once(' ')) {
            resource.set_bin_name(format!("{parent} <实例> {name}"));
        }
        resource
    })
}

impl Action {
    async fn run(self) -> Result<()> {
        match self {
            Self::Init(args) => args.command.run(args.json),
            Self::Build(args) => tokio::select! {
                signal = tokio::signal::ctrl_c() => {
                    signal?;
                    anyhow::bail!("构建已取消")
                }
                result = args.run() => result,
            },
            Self::Targets(args) => args.run().await,
            Self::Inspect(args) => args.run(),
            Self::Unpack(args) => args.run(),
            Self::Watchface(args) => args.run(),
            Self::Lvgl(args) => args.run(),
            Self::Toolchain(action) => action.run().await,
            Self::Config(action) => action.run().await,
            Self::CheckUpdate(out) => {
                let status = emulator::update::check(true).await?;
                if out.json {
                    return json_line(&status);
                }
                if status.available {
                    println!("发现新版本 VelaLab {}（当前 {}）", status.latest, status.current);
                    if !status.notes.is_empty() {
                        println!("更新内容：");
                        for note in &status.notes {
                            println!("  - {note}");
                        }
                    }
                    println!("下载地址：{}", status.download);
                    println!("发布说明：{}", status.release);
                    #[cfg(windows)]
                    println!("升级命令：irm https://velalab.ccicc.icu/install.ps1 | iex");
                    #[cfg(unix)]
                    println!("升级命令：curl -fsSL https://velalab.ccicc.icu/install.sh | sh");
                } else {
                    println!("当前已是最新版本 VelaLab {}（最新 {}）", status.current, status.latest);
                    if !status.notes.is_empty() {
                        println!("当前版本更新内容：");
                        for note in &status.notes {
                            println!("  - {note}");
                        }
                    }
                }
                Ok(())
            }
            Self::Official { args } => {
                let executable = std::env::current_exe()?;
                let root = executable
                    .parent()
                    .and_then(std::path::Path::parent)
                    .ok_or_else(|| anyhow::anyhow!("无法确定 VelaLab 根目录"))?;
                let status = std::process::Command::new("node")
                    .arg(root.join("libexec/official/cli.mjs"))
                    .args(args)
                    .status()
                    .map_err(|e| anyhow::anyhow!("启动官方模拟器工具失败，请检查 Node.js · {e}"))?;
                anyhow::ensure!(status.success(), "官方模拟器工具已退出 · {status}");
                Ok(())
            }
            Self::Emulator(action) => action.run().await,
            Self::Device { instance, action } => action.run(&instance).await,
        }
    }
}

/// For command families where every leaf produces a report.
#[derive(clap::Args)]
pub(crate) struct CommandGroup<T: Subcommand> {
    /// 输出 JSON
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: T,
}

#[derive(clap::Args)]
pub(crate) struct Output {
    /// 输出 JSON
    #[arg(long)]
    json: bool,
}

fn json_line(value: &impl serde::Serialize) -> Result<()> {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(&mut out, value)?;
    writeln!(out)?;
    out.flush()?;
    Ok(())
}

fn json(value: &impl serde::Serialize) -> Result<()> {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    serde_json::to_writer_pretty(&mut out, value)?;
    writeln!(out)?;
    Ok(())
}

fn table(headers: &[&str], rows: Vec<Vec<String>>) -> Result<()> {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    if rows.is_empty() {
        writeln!(out, "暂无记录")?;
        return Ok(());
    }
    let mut widths = headers.iter().map(|s| s.width()).collect::<Vec<_>>();
    for row in &rows {
        for (width, value) in widths.iter_mut().zip(row) {
            *width = (*width).max(value.width());
        }
    }
    let heading = headers.iter().map(|s| s.to_string()).collect();
    for row in std::iter::once(heading).chain(rows) {
        for (i, value) in row.iter().enumerate() {
            write!(out, "{value}")?;
            if i + 1 < row.len() {
                write!(out, "{}", " ".repeat(widths[i] - value.width() + 2))?;
            }
        }
        writeln!(out)?;
    }
    Ok(())
}

#[tokio::main(worker_threads = 2)]
async fn main() -> ExitCode {
    let result = if std::env::args_os().len() == 1 {
        println!("{}", help::HOME);
        Ok(())
    } else {
        match Cli::try_parse() {
            Ok(cli) => cli.action.run().await,
            Err(error) => return help::display(error),
        }
    };
    if let Some(error) = OUTPUT_ERROR.get() {
        eprintln!("标准输出写入失败，已执行的操作未撤销。{error}");
        if result.is_ok() {
            return ExitCode::FAILURE;
        }
    }
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("错误　{e:#}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;
    use emulator::{MODELS, Model};
    use instances::{Emulator, parse_preset};

    #[test]
    fn only_the_preset_expands_aliases_and_versions() {
        use emulator::Platform;
        use velalab_watchface::catalog::{Platform as FacePlatform, by_id};
        for model in MODELS {
            assert_eq!(Model::resolve(model.board).unwrap().board, model.board);
            if model.astrobox_id.is_empty() {
                assert!(model.alias().is_none());
                continue;
            }
            let target = by_id(model.astrobox_id).unwrap();
            assert!(target.model_numbers.contains(&model.model_number));
            assert!(matches!(
                (model.platform, target.platform),
                (Platform::Bes, FacePlatform::Bes) | (Platform::Xring, FacePlatform::Xring)
            ));
            assert_eq!(
                Model::resolve(model.astrobox_id).unwrap().astrobox_id,
                model.astrobox_id
            );
        }
        assert!(Model::resolve("").is_err());
        assert!(Model::resolve("小米手环 10").is_err());
        assert_eq!(Model::resolve("xmb10nfc").unwrap().board, "o66nfc");
        let Action::Emulator(Emulator::Create {
            preset, instance, ..
        }) = Cli::try_parse_from(["velalab", "emulator", "create", "xmws4@3.201.79", "xmb9"])
            .unwrap()
            .action
        else {
            panic!()
        };
        assert_eq!(parse_preset(&preset).unwrap(), ("o62", Some("3.201.79")));
        assert_eq!(instance, "xmb9");
    }

    #[test]
    fn build_infers_toolchain_and_preserves_the_id_string() {
        Cli::command().debug_assert();
        let Action::Build(build) =
            Cli::try_parse_from(["velalab", "build", "Lab.fprj", "--id", "00017"])
                .unwrap()
                .action
        else {
            panic!()
        };
        assert_eq!(build.id.as_deref(), Some("00017"));
    }

    #[test]
    fn launch_takes_no_build_or_install_options() {
        let mut args = vec![
            "velalab",
            "device",
            "dev",
            "quickapp",
            "launch",
            "org.vela.sample",
        ];
        assert!(Cli::try_parse_from(&args).is_ok());
        args.push("--release");
        assert!(Cli::try_parse_from(args).is_err());
    }
}
