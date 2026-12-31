use anyhow::{Context, Result};
use clap::{Args, Subcommand, ValueEnum};
use std::path::PathBuf;
use velalab_images::lvgl::{self, Compression, Container, Format};
use velalab_watchface::{resolve_target, target_capabilities};

#[derive(Args)]
pub struct Tools {
    /// 显示每张图片的完整编码参数
    #[arg(long, global = true)]
    details: bool,
    /// 以 JSON 输出图片信息和生成结果
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// 将 PNG、JPEG 或 BMP 编码为 LVGL 图片，可递归转换目录
    Encode {
        #[command(flatten)]
        files: Files,
        /// 使用表盘目标的原生透明格式，例如 xmb10
        #[arg(long, conflicts_with_all = ["format", "container", "helper_palette"])]
        target: Option<String>,
        /// 像素格式，默认 i8
        #[arg(short, long, value_enum, ignore_case = true)]
        format: Option<Format>,
        /// 图片头版本和压缩方式，默认 v8
        #[arg(long, value_enum)]
        container: Option<Encoding>,
        /// 按 Pillow 规则生成调色板
        #[arg(long)]
        helper_palette: bool,
    },
    /// 将 LVGL 图片解码为 PNG
    Decode(Files),
    /// 按输出扩展名在 .bin 和 .rle 之间无损转换
    Transcode(Files),
    /// 查看 LVGL 图片尺寸、格式和压缩方式
    Inspect { input: PathBuf },
}

#[derive(Args)]
struct Files {
    input: PathBuf,
    /// 输出文件。批量编码时指定新目录
    #[arg(short, long)]
    output: PathBuf,
}

#[derive(Clone, Copy, ValueEnum)]
enum Encoding {
    V8,
    V8Rle,
    V9,
    V9Rle,
    V9Lz4,
}

impl Tools {
    pub fn run(self) -> Result<()> {
        let (output, image) = match self.action {
            Action::Inspect { input } => {
                let image = lvgl::inspect_file(&input)?;
                if self.details {
                    return crate::report::show(self.json, &image);
                }
                if self.json {
                    return crate::json(&image.summary());
                }
                return print_info(&image);
            }
            Action::Decode(Files { input, output }) => {
                let info = lvgl::decode_file(&input, &output)?;
                (output, info)
            }
            Action::Transcode(Files { input, output }) => {
                let info = lvgl::transcode_file(&input, &output)?;
                (output, info)
            }
            Action::Encode {
                files: Files { input, output },
                target,
                format,
                container,
                helper_palette,
            } => {
                let format = match target {
                    Some(id) => target_capabilities(resolve_target(&id)?)?
                        .profile
                        .native_alpha()?,
                    None => format.unwrap_or(Format::I8),
                };
                let container = match container.unwrap_or(Encoding::V8) {
                    Encoding::V8 => Container::V8,
                    Encoding::V8Rle => Container::V8Rle,
                    Encoding::V9 => Container::V9(Compression::None),
                    Encoding::V9Rle => Container::V9(Compression::Rle),
                    Encoding::V9Lz4 => Container::V9(Compression::Lz4),
                };
                let options = lvgl::Options {
                    format,
                    container,
                    helper_palette,
                };
                if input.is_dir() {
                    let images = lvgl::encode_directory(&input, &output, options)?;
                    if self.details {
                        return crate::report::show(
                            self.json,
                            &serde_json::json!({"output":output,"count":images.len(),"images":images}),
                        );
                    }
                    if self.json {
                        return crate::json(
                            &serde_json::json!({"output":output,"count":images.len()}),
                        );
                    }
                    println!("已转换 {} 张图片  {}", images.len(), output.display());
                    return Ok(());
                }
                let info = lvgl::encode_file(&input, &output, options)?;
                (output, info)
            }
        };
        if self.details {
            return crate::report::show(
                self.json,
                &serde_json::json!({"output":output,"image":image}),
            );
        }
        if self.json {
            return crate::json(&serde_json::json!({"output":output,"image":image.summary()}));
        }
        println!("已生成 {}", output.display());
        print_info(&image)?;
        Ok(())
    }
}

fn print_info(image: &lvgl::Info) -> Result<()> {
    let compression = match image.compression {
        Compression::None => "无压缩",
        Compression::Rle => "RLE",
        Compression::Lz4 => "LZ4",
    };
    let format = image
        .format
        .to_possible_value()
        .context("缺少 LVGL 图片格式名称")?;
    println!(
        "LVGL v{}  {}×{}  {}  {compression}  {} 字节",
        image.version,
        image.width,
        image.height,
        format.get_name(),
        image.bytes
    );
    Ok(())
}
