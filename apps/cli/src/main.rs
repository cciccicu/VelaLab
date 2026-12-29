mod device;
mod instances;
mod project;
mod toolchain;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::process::ExitCode;
use unicode_width::UnicodeWidthStr;

#[derive(Parser)]
#[command(name = "velalab", version, about = "VelaLab 穿戴设备开发工具")]
struct Cli {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// 在当前目录初始化工程
    #[command(subcommand)]
    Init(project::Init),
    /// 构建一个工程，默认使用当前目录
    Build(project::Build),
    /// 列出表盘或 Canopus 编译目标
    Targets(project::Targets),
    /// 查看工程或安装包信息
    Inspect(project::Inspect),
    /// 解包表盘
    Unpack(project::Unpack),
    /// 管理开发环境
    #[command(subcommand)]
    Toolchain(toolchain::Toolchain),
    /// 查看预设，管理模拟器实例
    #[command(subcommand)]
    Emulator(instances::Emulator),
    /// 操作指定实例，安装时可用逗号分隔多个名称
    #[command(mut_subcommands = device_help)]
    Device {
        name: String,
        #[command(subcommand)]
        action: device::Action,
    },
}

// clap only carries required positional arguments into the immediate child's usage.
// Preserve the instance name when a resource command builds its own subcommands.
fn device_help(command: clap::Command) -> clap::Command {
    command.defer(|mut resource| {
        if let Some((parent, name)) = resource.get_bin_name().and_then(|n| n.rsplit_once(' ')) {
            resource.set_bin_name(format!("{parent} <NAME> {name}"));
        }
        resource
    })
}

impl Action {
    async fn run(self) -> Result<()> {
        match self {
            Self::Init(args) => args.run(),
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
            Self::Toolchain(action) => action.run().await,
            Self::Emulator(action) => action.run().await,
            Self::Device { name, action } => action.run(&name).await,
        }
    }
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
    match Cli::parse().action.run().await {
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
    use emulator::MODELS;
    use instances::{Emulator, parse_preset, resolve_board};

    #[test]
    fn only_the_preset_expands_aliases_and_versions() {
        use emulator::Platform;
        use velalab_watchface::catalog::{Platform as FacePlatform, by_id};
        for model in MODELS {
            let target = by_id(model.astrobox_id).unwrap();
            assert!(target.model_numbers.contains(&model.model_number));
            assert!(matches!(
                (model.platform, target.platform),
                (Platform::Bes, FacePlatform::Bes) | (Platform::Xring, FacePlatform::Xring)
            ));
            assert_eq!(resolve_board(model.board), Some(model.board));
            let board = resolve_board(model.astrobox_id).unwrap();
            assert!(
                MODELS
                    .iter()
                    .any(|m| m.board == board && m.astrobox_id == model.astrobox_id)
            );
        }
        let Action::Emulator(Emulator::Create { preset, name, .. }) =
            Cli::try_parse_from(["velalab", "emulator", "create", "xmws4@3.201.79", "xmb9"])
                .unwrap()
                .action
        else {
            panic!()
        };
        assert_eq!(parse_preset(&preset).unwrap(), ("o62", Some("3.201.79")));
        assert_eq!(name, "xmb9");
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
