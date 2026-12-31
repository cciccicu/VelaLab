//! Standalone JSON interface to the watchface compiler.
use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};
use velalab_images::lvgl;
use velalab_watchface::{
    CompileRequest, compile, compile_for_target, compile_pair, inspect_details, inspect_summary,
    render_glyphs, resolve_target, target_capabilities, targets, unpack,
};

#[derive(Parser)]
#[command(
    version,
    about = "离线编译 VWF (.vwf)、.fprj、表盘 manifest.xml 与 wfDef.json，检查和解包表盘"
)]
struct Cli {
    /// 缩进显示 JSON
    #[arg(long, global = true)]
    pretty: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 列出资源 ID、设备名称、画布和屏幕形状
    Targets {
        /// 展开预览尺寸、编译选项和固件能力
        #[arg(long)]
        details: bool,
        /// 根据工程声明的机型和画布筛选目标，不读取任何图片
        #[arg(short, long)]
        project: Option<PathBuf>,
    },
    /// 列出数据源别名、.fprj 编号、XML 名称与可选的 Lua dataman 键
    Sources {
        /// 只列出指定资源目标允许的绑定，实际测量值取决于设备和输入
        #[arg(long)]
        target: Option<String>,
    },
    /// 列出 workout:名称 或 workout:编号 可直接跳转的运动项目
    Workouts {
        /// 按资源目标筛选项目，只能打开运动列表的设备返回空数组
        #[arg(long)]
        target: Option<String>,
    },
    /// 编译指定工程，写入单个文件或在新目录中生成一对相同的文件
    Compile {
        /// VWF (.vwf)、.fprj、表盘 manifest.xml 或 wfDef.json 文件
        #[arg(short, long)]
        project: PathBuf,
        /// AstroBox 资源 ID，例如 xmb10。仅 .fprj 可按工程 DeviceType 省略
        #[arg(long)]
        target: Option<String>,
        /// 保留前导零的十进制表盘 ID，最多 12 位
        #[arg(long)]
        id: String,
        /// 精确路径（.face 或 resource.bin）
        #[arg(
            short,
            long,
            required_unless_present = "output_dir",
            conflicts_with = "output_dir"
        )]
        output: Option<PathBuf>,
        /// 新目录，生成 工程名.face 与 resource.bin
        #[arg(long, required_unless_present = "output")]
        output_dir: Option<PathBuf>,
    },
    /// 校验整个文件，输出表盘信息
    Inspect {
        input: PathBuf,
        /// 展开页面、元素、记录偏移、图片和脚本清单
        #[arg(long)]
        details: bool,
        /// 检查 ZIP 分发容器及其内层运行时资源
        #[arg(long)]
        package: bool,
    },
    /// 将预览、图集帧、Lua 和清单写入新目录
    Unpack {
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        /// 从 ZIP 分发容器读取，同时保存原始 resource.bin
        #[arg(long)]
        package: bool,
    },
    /// 转换 LVGL v8 / v9 图片
    Lvgl {
        /// 展开编码参数和每张图片的转换结果
        #[arg(long, global = true)]
        details: bool,
        #[command(subcommand)]
        command: Lvgl,
    },
    /// 用本地字体生成统一基线和尺寸的数字 PNG 帧
    Glyphs {
        /// 用户提供的 TTF 或 OTF 字体文件
        font: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        /// 像素字号
        #[arg(long, default_value_t = 40, value_parser = clap::value_parser!(u16).range(1..=1024))]
        size: u16,
        /// 按位图列表顺序给出字符，默认 0 至 9 和减号
        #[arg(long, default_value = "0123456789-")]
        chars: String,
        /// 十六进制 RRGGBB 或 RRGGBBAA
        #[arg(long, default_value = "ffffff")]
        color: String,
    },
}

#[derive(Subcommand)]
enum Lvgl {
    /// 转换 PNG、JPEG、BMP 图片，输入目录时递归转换到新目录
    Encode {
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        /// 选用设备的原生透明格式，未指定目标或格式时用 I8
        #[arg(long, conflicts_with_all=["format","rle","helper_palette","v9","lz4"])]
        target: Option<String>,
        #[arg(short, long, value_enum, ignore_case = true)]
        format: Option<lvgl::Format>,
        /// 使用 LVGL v9 12 字节头和对齐行，默认使用 v8
        #[arg(long)]
        v9: bool,
        /// 生成 LVGL v9 LZ4 .bin 文件
        #[arg(long, requires = "v9", conflicts_with = "rle")]
        lz4: bool,
        /// 生成 .rle 文件，v8 仅支持 I8
        #[arg(long)]
        rle: bool,
        /// 按 Pillow 规则生成调色板，半透明图使用八叉树量化
        #[arg(long)]
        helper_palette: bool,
    },
    /// 转换 LVGL .bin 或 .rle 到 PNG
    Decode {
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// 检查图片头、尺寸和长度
    Inspect { input: PathBuf },
    /// 无损切换 LVGL 压缩方式，输出 .bin 去掉压缩，输出 .rle 使用游程压缩
    Transcode {
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
    },
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) if !err.use_stderr() => {
            return if err.print().is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
        Err(err) => {
            use clap::error::{ContextKind as C, ErrorKind as E};
            let reason = match err.kind() {
                E::UnknownArgument => "未知参数",
                E::InvalidSubcommand => "未知子命令",
                E::ArgumentConflict => "参数不能同时使用",
                E::MissingRequiredArgument => "缺少必需参数",
                E::MissingSubcommand | E::DisplayHelpOnMissingArgumentOrSubcommand => {
                    "请指定子命令"
                }
                E::InvalidValue | E::ValueValidation => "参数值无效",
                _ => "命令行参数有误",
            };
            let detail = [
                C::InvalidSubcommand,
                C::InvalidArg,
                C::PriorArg,
                C::InvalidValue,
            ]
            .into_iter()
            .filter_map(|c| err.get(c))
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ");
            eprintln!(
                "{}",
                json!({"error":format!("{reason} {detail}，可用 --help 查看用法"),
                "valid_values": err.get(C::ValidValue).map(ToString::to_string)})
            );
            return ExitCode::from(2);
        }
    };
    match run(cli.command).and_then(|value| {
        let mut out = io::stdout().lock();
        if cli.pretty {
            serde_json::to_writer_pretty(&mut out, &value)?;
        } else {
            serde_json::to_writer(&mut out, &value)?;
        }
        writeln!(out)?;
        Ok(())
    }) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}", json!({"error":format!("{e:#}")}));
            ExitCode::FAILURE
        }
    }
}

fn run(cmd: Command) -> Result<Value> {
    match cmd {
        Command::Targets { project, details } => {
            let items = match project {
                Some(entry) => velalab_watchface::project_targets(&entry)?,
                None => targets()?,
            };
            if details {
                Ok(json!(items))
            } else {
                Ok(json!(items.iter().map(|t| t.summary()).collect::<Vec<_>>()))
            }
        }
        Command::Sources { target } => match target {
            Some(id) => Ok(json!(target_capabilities(resolve_target(&id)?)?.sources()?)),
            None => Ok(json!(velalab_watchface::DATA_SOURCES)),
        },
        Command::Workouts { target } => match target {
            Some(id) => Ok(json!(
                target_capabilities(resolve_target(&id)?)?.workouts()?
            )),
            None => Ok(json!(velalab_watchface::WORKOUTS)),
        },
        Command::Compile {
            project,
            target,
            id,
            output,
            output_dir,
        } => {
            let project = std::path::absolute(project)?;
            let target = target.as_deref().map(resolve_target).transpose()?;
            if let Some(output) = output {
                let request = CompileRequest {
                    project,
                    output,
                    watchface_id: id,
                };
                let artifact = match target {
                    Some(t) => compile_for_target(&request, t)?,
                    None => compile(&request)?,
                };
                return Ok(json!(artifact));
            }
            let dir = output_dir.context("请指定 --output 或 --output-dir")?;
            let artifact = compile_pair(&project, &id, &dir, target)?;
            Ok(json!({
                "face":artifact,
                "resource_bin":dir.join("resource.bin"),
            }))
        }
        Command::Inspect {
            input,
            package,
            details,
        } => {
            if details {
                return inspect_details(&input, package);
            }
            let info = inspect_summary(&input, package)?;
            Ok(json!({
                "kind":"watchface", "id":info.watchface_id, "version_code":info.version_code,
                "path":std::path::absolute(&input)?, "bytes":info.bytes
            }))
        }
        Command::Unpack {
            input,
            output,
            package,
        } => {
            unpack(&input, &output, package)?;
            Ok(json!({"manifest":output.join("manifest.json"),"output":output}))
        }
        Command::Lvgl { command, details } => match command {
            Lvgl::Inspect { input } => image_info(&lvgl::inspect_file(&input)?, details),
            Lvgl::Transcode { input, output } => {
                let image = lvgl::transcode_file(&input, &output)?;
                Ok(json!({"output":output,"image":image_info(&image,details)?}))
            }
            Lvgl::Decode { input, output } => {
                let image = lvgl::decode_file(&input, &output)?;
                Ok(json!({"output":output,"image":image_info(&image,details)?}))
            }
            Lvgl::Encode {
                input,
                output,
                format,
                target,
                v9,
                lz4,
                rle,
                helper_palette,
            } => {
                let format = match target {
                    Some(id) => target_capabilities(resolve_target(&id)?)?
                        .profile
                        .native_alpha()?,
                    None => format.unwrap_or(lvgl::Format::I8),
                };
                let container = match (v9, rle, lz4) {
                    (true, true, _) => lvgl::Container::V9(lvgl::Compression::Rle),
                    (true, _, true) => lvgl::Container::V9(lvgl::Compression::Lz4),
                    (true, _, _) => lvgl::Container::V9(lvgl::Compression::None),
                    (_, true, _) => lvgl::Container::V8Rle,
                    _ => lvgl::Container::V8,
                };
                let options = lvgl::Options {
                    format,
                    container,
                    helper_palette,
                };
                if input.is_dir() {
                    let images = lvgl::encode_directory(&input, &output, options)?;
                    let mut result = json!({"output":output,"count":images.len()});
                    if details {
                        result["images"] = serde_json::to_value(images)?;
                    }
                    Ok(result)
                } else {
                    let image = lvgl::encode_file(&input, &output, options)?;
                    Ok(json!({"output":output,"image":image_info(&image,details)?}))
                }
            }
        },
        Command::Glyphs {
            font,
            output,
            size,
            chars,
            color,
        } => Ok(serde_json::to_value(render_glyphs(
            &font, &output, size, &chars, &color,
        )?)?),
    }
}

fn image_info(info: &lvgl::Info, details: bool) -> Result<Value> {
    Ok(if details {
        serde_json::to_value(info)?
    } else {
        serde_json::to_value(info.summary())?
    })
}
