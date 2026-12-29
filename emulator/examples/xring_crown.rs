// SPDX-License-Identifier: AGPL-3.0-only
//! Feed motion counts to the optical sensor of a running XRING board.
use anyhow::{Context, Result, bail, ensure};
use serde_json::json;
use std::{env, path::PathBuf, time::Duration};
use tokio::time::sleep;
use velalab_emulator::Host;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let (name, raw, repeat) = match args.as_slice() {
        [name, raw] => (name, raw, 1),
        [name, raw, n] => (name, raw, n.parse::<u32>().context("表冠次数")?),
        _ => bail!("用法 raw_xring_crown <实例> <有符号位移> [次数]"),
    };
    ensure!((1..=100).contains(&repeat), "表冠次数应为 1 到 100");
    let counts = raw.parse::<i16>().context("表冠位移")?;
    let root = env::var_os("VELALAB_INSTANCES")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("instances"));
    let host = Host::new(env::current_exe()?, "qemu-system-arm", root);
    let session = host.device(name)?.session()?;
    for i in 0..repeat {
        if i != 0 {
            sleep(Duration::from_millis(65)).await;
        }
        session
            .raw_xring_crown(counts)
            .await
            .with_context(|| format!("{name} 表冠位移第 {} 次，已发送 {i} 次", i + 1))?;
    }
    println!(
        "{}",
        json!({"instance": name, "counts": counts, "sent": repeat})
    );
    Ok(())
}
