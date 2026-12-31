use super::{Install, Target, yes_no};
use anyhow::Result;
use clap::Subcommand;
use emulator::install::ResourceKind;

#[derive(Subcommand)]
pub enum Command {
    /// 安装表盘并显示设备报告的选择状态。固件已自动选中时无需再切换
    Install(Install),
    /// 查看表盘和当前选择
    List,
    /// 手动切换到已安装的表盘，使用完整编号，保留前导零
    Set { id: String },
    /// 卸载表盘
    Remove { id: String },
}

impl Command {
    pub(super) async fn run(self, target: Target<'_>, json: bool) -> Result<()> {
        match self {
            Self::Install(args) => {
                target
                    .install(
                        ResourceKind::Watchface,
                        args.file,
                        args.if_changed,
                        args.details,
                        json,
                    )
                    .await?
            }
            Self::List => {
                let faces = target.session()?.watchfaces().await?;
                if json {
                    return crate::json(&faces);
                }
                crate::table(
                    &["ID", "名称", "版本", "当前"],
                    faces
                        .into_iter()
                        .map(|f| {
                            vec![
                                f.id,
                                f.title.unwrap_or_default(),
                                f.version_code.map_or_else(|| "-".into(), |v| v.to_string()),
                                yes_no(f.current),
                            ]
                        })
                        .collect(),
                )?;
            }
            Self::Set { id } => {
                target.session()?.set_watchface(&id).await?;
                if json {
                    return crate::json(&serde_json::json!({"current":id}));
                }
                println!("已切换到 {id}");
            }
            Self::Remove { id } => {
                target.session()?.uninstall_watchface(&id).await?;
                if json {
                    return crate::json(&serde_json::json!({"removed":id}));
                }
                println!("已卸载 {id}");
            }
        }
        Ok(())
    }
}
