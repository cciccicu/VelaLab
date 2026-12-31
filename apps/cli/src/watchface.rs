//! Authoring tools. The separate device watchface commands operate on installed faces.
use anyhow::Result;
use clap::{Args, Subcommand};
use std::path::PathBuf;
use velalab_watchface::{self as face, TargetCapabilities, ValueType};

#[derive(Args)]
pub struct Tools {
    /// 输出 JSON
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// 列出数据源名称、FPRJ 编号、XML 名称和 Lua 订阅键
    Sources(Filter),
    /// 列出可直接跳转的运动项目和编号
    Workouts(Filter),
    /// 将字体中的字符按顺序渲染为基线对齐的 PNG 图片
    Glyphs {
        /// TTF 或 OTF 字体文件
        font: PathBuf,
        /// 输出到新目录
        #[arg(short, long)]
        output: PathBuf,
        /// 像素字号
        #[arg(long, default_value_t = 40, value_parser = clap::value_parser!(u16).range(1..=1024))]
        size: u16,
        /// 图片帧的字符顺序
        #[arg(long, default_value = "0123456789-")]
        chars: String,
        /// 十六进制 RRGGBB 或 RRGGBBAA
        #[arg(long, default_value = "ffffff")]
        color: String,
    },
}

#[derive(Args)]
struct Filter {
    /// 按表盘目标筛选，例如 xmb10。省略时列出全集
    #[arg(long)]
    target: Option<String>,
}

impl Filter {
    fn capabilities(&self) -> Result<Option<TargetCapabilities>> {
        self.target
            .as_deref()
            .map(|id| face::target_capabilities(face::resolve_target(id)?))
            .transpose()
    }
}

impl Tools {
    pub fn run(self) -> Result<()> {
        match self.action {
            Action::Sources(filter) => {
                let items = match filter.capabilities()? {
                    Some(target) => target.sources()?,
                    None => face::DATA_SOURCES.iter().collect(),
                };
                if self.json {
                    return crate::json(&items);
                }
                crate::table(
                    &[
                        "数据源",
                        "类型",
                        "FPRJ",
                        "XML",
                        "Lua 订阅键",
                        "固定标签（按值排序）",
                    ],
                    items
                        .into_iter()
                        .map(|item| {
                            vec![
                                item.name.into(),
                                match item.value_type {
                                    ValueType::Integer => "整数",
                                    ValueType::Decimal => "小数",
                                    ValueType::Text => "文本",
                                }
                                .into(),
                                item.code.into(),
                                item.manifest.unwrap_or("—").into(),
                                item.dataman.unwrap_or("—").into(),
                                item.abbreviations
                                    .map(|labels| labels.join("、"))
                                    .unwrap_or_default(),
                            ]
                        })
                        .collect(),
                )
            }
            Action::Workouts(filter) => {
                let items = match filter.capabilities()? {
                    Some(target) => target.workouts()?,
                    None => face::WORKOUTS.iter().collect(),
                };
                if self.json {
                    return crate::json(&items);
                }
                crate::table(
                    &["编号", "跳转目标"],
                    items
                        .into_iter()
                        .map(|item| vec![item.id.to_string(), format!("workout:{}", item.name)])
                        .collect(),
                )
            }
            Action::Glyphs {
                font,
                output,
                size,
                chars,
                color,
            } => {
                let sheet = face::render_glyphs(&font, &output, size, &chars, &color)?;
                if self.json {
                    return crate::json(&sheet);
                }
                println!(
                    "已生成 {} 张 {}×{} 图片  {}",
                    sheet.chars.chars().count(),
                    sheet.width,
                    sheet.height,
                    sheet.output.display()
                );
                println!("字符  {}  基线  {} px", sheet.chars, sheet.baseline);
                println!("位图列表  {}", sheet.bitmap_list);
                Ok(())
            }
        }
    }
}
