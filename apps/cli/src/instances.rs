use anyhow::{Context, Result, ensure};
use clap::Subcommand;
use emulator::{MODELS, QuickAppNote, ScreenShape, local_host};
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum Emulator {
    /// 查看设备代号、AstroBox 别名和可选固件
    Presets,
    /// 查看已创建的实例
    List,
    /// 从原厂固件创建独立实例，不预装快应用
    Create {
        /// 小米设备代号或 AstroBox 资源 ID，可指定固件版本
        #[arg(value_name = "PRESET[@VERSION]")]
        preset: String,
        name: String,
        /// 指定本地原厂全量固件
        #[arg(long)]
        ota: Option<PathBuf>,
        /// 启用 Guest Tools，允许首次虚拟配对确认，跳过新手教程并同步语言（默认 zh_CN）
        #[arg(long,num_args=0..=1,default_missing_value="zh_CN",value_name="LOCALE")]
        tools: Option<String>,
    },
    /// 删除已停止的实例和它的全部存档
    Delete { name: String },
}

pub(super) fn resolve_board(preset: &str) -> Option<&'static str> {
    let mut models = MODELS
        .iter()
        .filter(|m| m.board == preset || m.astrobox_id == preset);
    let first = models.next()?;
    if models.next().is_none() {
        return Some(first.board);
    }
    // Never use catalog order to pick the standard variant of a shared resource.
    Some(match preset {
        "xmb9" => "n66",
        "xmb9p" => "n67",
        "xmws3" => "n62",
        "xmws4" => "o62",
        "xmws5" => "p62",
        "xmrw6" => "p65",
        _ => return None,
    })
}

pub(super) fn parse_preset(input: &str) -> Result<(&'static str, Option<&str>)> {
    let (preset, version) = match input.split_once('@') {
        Some((p, v)) => {
            ensure!(
                !v.is_empty() && !v.contains('@'),
                "请指定有效固件版本，例如 n67@3.1.190"
            );
            (p, Some(v))
        }
        None => (input, None),
    };
    let board = resolve_board(preset)
        .with_context(|| format!("无法确定预设 {preset}，请查看 velalab emulator presets"))?;
    Ok((board, version))
}

impl Emulator {
    pub async fn run(self) -> Result<()> {
        match self {
            Self::Presets => crate::table(
                &["预设", "设备", "别名", "屏幕", "固件（首项为默认）"],
                MODELS
                    .iter()
                    .map(|m| {
                        let alias = if resolve_board(m.astrobox_id) == Some(m.board) {
                            m.astrobox_id
                        } else {
                            "-"
                        };
                        vec![
                            m.board.into(),
                            format!("{}{}", m.name, if m.experimental { "（实验）" } else { "" }),
                            alias.into(),
                            format!(
                                "{}×{} {} R{}",
                                m.screen[0],
                                m.screen[1],
                                match m.shape {
                                    ScreenShape::Pill => "胶囊",
                                    ScreenShape::RoundedRect => "圆角矩形",
                                    ScreenShape::Round => "圆形",
                                },
                                m.corner_radius,
                            ),
                            m.versions
                                .iter()
                                .map(|v| match m.quick_app_note {
                                    Some(QuickAppNote::NoService(ver)) if ver == v.version => {
                                        format!("{ver}（无快应用服务）")
                                    }
                                    Some(QuickAppNote::LaunchCrash(ver)) if ver == v.version => {
                                        format!("{ver}（快应用无法启动）")
                                    }
                                    _ => v.version.to_owned(),
                                })
                                .collect::<Vec<_>>()
                                .join(", "),
                        ]
                    })
                    .collect(),
            ),
            Self::List => crate::table(
                &["名称", "预设", "设备", "固件", "状态"],
                local_host()?
                    .devices()?
                    .into_iter()
                    .map(|row| {
                        let d = match row {
                            Ok(d) => d,
                            Err(issue) => {
                                return vec![
                                    issue.instance,
                                    "—".into(),
                                    "—".into(),
                                    "—".into(),
                                    format!("无法读取  {}", issue.message),
                                ];
                            }
                        };
                        vec![
                            d.instance,
                            d.board,
                            d.model.into(),
                            d.version,
                            if d.pid.is_some() {
                                "运行中"
                            } else {
                                "已停止"
                            }
                            .into(),
                        ]
                    })
                    .collect(),
            ),
            Self::Create {
                preset,
                name,
                ota,
                tools,
            } => {
                let (board, version) = parse_preset(&preset)?;
                let host = local_host()?;
                let settings = tools.map(emulator::guest::GuestSettings::development);
                let cfg = host
                    .create(board, version, &name, ota.as_deref(), settings)
                    .await?;
                println!("已创建 {name}  {board}  固件 {}", cfg.version);
            }
            Self::Delete { name } => {
                local_host()?.device(&name)?.delete()?;
                println!("已删除 {name}");
            }
        }
        Ok(())
    }
}
