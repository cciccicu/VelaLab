use anyhow::Result;
use clap::Args;
use emulator::Session;
use std::collections::HashMap;

#[derive(Args)]
pub struct Options {
    /// 输出 JSON，--watch 每次变化输出一行
    #[arg(long)]
    json: bool,
    /// 显示 LVGL 显示层、交互标志和裁剪前坐标
    #[arg(long)]
    details: bool,
    /// 仅显示裁剪后矩形包含该页面逻辑坐标的控件，不发送触摸
    #[arg(long, num_args = 2, value_names = ["X", "Y"])]
    at: Vec<u16>,
    /// 持续采样，页面内容变化时输出，Ctrl+C 结束
    #[arg(long)]
    watch: bool,
}

impl Options {
    pub async fn run(self, session: &Session) -> Result<()> {
        let Self {
            details,
            watch,
            at,
            json,
        } = self;
        let mut after = None;
        loop {
            let mut tree = if watch {
                session.wait_for_widgets(None, after.as_deref()).await?
            } else {
                session.inspect().await?
            };
            if let [x, y] = at.as_slice() {
                tree.retain_at([*x, *y])?;
            }
            if json {
                if details {
                    if !watch {
                        return crate::json(&tree);
                    }
                    crate::json_line(&tree)?;
                } else {
                    let nodes: Vec<_> = tree
                        .nodes
                        .iter()
                        .map(|n| {
                            serde_json::json!({
                                "id": n.id, "parent": n.parent, "kind": n.kind,
                                "text": n.text, "bounds": n.bounds, "visible": n.visible
                            })
                        })
                        .collect();
                    if !watch {
                        return crate::json(&serde_json::json!({"nodes":nodes}));
                    }
                    crate::json_line(&serde_json::json!({
                        "layer": tree.layer, "revision": tree.revision, "nodes": nodes
                    }))?;
                }
            } else {
                if details {
                    println!(
                        "{}  会话 {}  {}×{}",
                        tree.instance, tree.session, tree.screen[0], tree.screen[1]
                    );
                }
                if details || watch {
                    let layer = match tree.layer {
                        emulator::WidgetLayer::Active => "当前页面",
                        emulator::WidgetLayer::Top => "顶层",
                        emulator::WidgetLayer::System => "系统层",
                    };
                    println!("【{layer}  {}】", tree.revision);
                }
                let mut depths = HashMap::new();
                for n in tree.nodes {
                    let depth = n.parent.and_then(|p| depths.get(&p)).map_or(0, |d| d + 1);
                    depths.insert(n.id, depth);
                    let hidden = match n.visible {
                        Some(false) => "（隐藏）",
                        Some(true) => "",
                        None => "（可见性未知）",
                    };
                    print!(
                        "{}#{} {}{} {:?} {}",
                        "  ".repeat(depth),
                        n.id,
                        n.kind,
                        hidden,
                        n.bounds,
                        n.text.as_deref().unwrap_or("")
                    );
                    if depth == 0
                        && let Some(parent) = n.parent
                    {
                        print!("  父节点 #{parent}");
                    }
                    if details {
                        if let Some(bounds) = n.unclipped_bounds {
                            print!(" 原始 {bounds:?}");
                        }
                        if !n.properties.is_empty() {
                            print!(" {:?}", n.properties);
                        }
                    }
                    println!();
                }
            }
            if !watch {
                break;
            }
            after = Some(tree.revision);
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        }

        Ok(())
    }
}
