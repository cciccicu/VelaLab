//! Run from the workspace root after starting a device:
//! cargo run -p velalab-emulator --example tap_text -- myband "设置"
use anyhow::{Context, Result, ensure};
use std::env;
use velalab_emulator::{Host, WidgetTree};

fn center(tree: &WidgetTree, text: &str) -> Result<[u16; 2]> {
    let mut matches = tree.nodes.iter().filter(|n| {
        n.text.as_deref() == Some(text)
            && n.visible != Some(false)
            && (0..2).all(|i| n.bounds[i] < i32::from(tree.screen[i]) && n.bounds[i + 2] >= 0)
    });
    let node = matches.next().context("屏幕范围内没有匹配文字")?;
    ensure!(matches.next().is_none(), "有多个同名控件，未发送输入");
    let mut point = [0; 2];
    for (i, p) in point.iter_mut().enumerate() {
        let low = node.bounds[i].max(0);
        let high = node.bounds[i + 2].min(i32::from(tree.screen[i]) - 1);
        ensure!(low <= high, "控件边界为空");
        *p = ((low + high) / 2) as u16;
    }
    Ok(point)
}

#[tokio::main]
async fn main() -> Result<()> {
    let [name, text]: [String; 2] = env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| anyhow::anyhow!("用法：tap_text <实例> <控件文字>"))?;
    let host = Host::at_root(&env::current_dir()?)?;
    let device = host.device(&name)?;
    let tree = device.inspect().await?;
    let point = center(&tree, &text)?;
    ensure!(
        device.status().await?.session.as_deref() == Some(&tree.session),
        "实例已重启"
    );
    let result = device.tap(point, 100).await?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
