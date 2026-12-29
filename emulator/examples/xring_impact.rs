// SPDX-License-Identifier: AGPL-3.0-only
//! Exercise a stock REDMI accelerometer subscriber with a physical stimulus.
//! Launch com.application.watch.fistPower separately and check its menu first.
//! This example never installs an app, edits guest data, or supplies a score.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{env, path::PathBuf, time::Duration};
use tokio::time::{sleep, timeout};
use velalab_emulator::{HardwareInput, Host, Session, WidgetTree, XringDiagnostics};

const REST: [i16; 3] = [0, 0, 1000];

fn text(tree: &WidgetTree, label: &str) -> Result<[i32; 4]> {
    let mut hits = tree
        .nodes
        .iter()
        .filter(|n| n.visible != Some(false) && n.text.as_deref() == Some(label));
    let node = hits.next().with_context(|| format!("缺少控件 {label}"))?;
    ensure!(hits.next().is_none(), "存在多个 {label}");
    Ok(node.bounds)
}

async fn sample(session: &Session) -> Result<XringDiagnostics> {
    let state = session.status().await?;
    let p = state.probe.context("QEMU 未运行")?;
    ensure!(p.qmp == "running" && p.panel_visible, "设备暂停或已息屏");
    p.xring.context("缺少 XRING 诊断")
}

async fn play(session: &Session, peak: i16) -> Result<Value> {
    let start = sample(session).await?;
    let mut events = Vec::new();
    // Use guest time, which can run slower than wall time under TCG.
    for (i, at) in (2650..8830).step_by(180).enumerate() {
        let stamp = loop {
            let hw = sample(session).await?;
            let elapsed = hw
                .virtual_ms
                .checked_sub(start.virtual_ms)
                .context("虚拟时钟重置")?;
            if elapsed >= at {
                break hw;
            }
            sleep(Duration::from_millis((at - elapsed).min(65))).await;
        };
        // A 5 s display timeout otherwise unsubscribes the app before
        // results arrive. Touch an empty margin only on the expected page.
        if matches!(at, 3910 | 6970) {
            let tree = session.inspect().await?;
            ensure!(tree.screen == [432, 514], "设备发生变化");
            if text(&tree, "请正确佩戴手环或加大挥拳力度").is_ok() {
                text(&tree, "再来一次")?;
            } else {
                text(&tree, "最大力度(G)")?;
                text(&tree, "最大速度(毫秒)")?;
            }
            session.tap([40, 272], 110).await?;
        }
        let axes = if i % 2 == 0 {
            [peak, peak / 2, 1000]
        } else {
            REST
        };
        session
            .set_hardware(HardwareInput::Acceleration(axes))
            .await?;
        events.push(json!({
            "scheduled_ms": at, "observed_ms": stamp.virtual_ms - start.virtual_ms,
            "imu_samples": stamp.imu_samples, "acceleration_mg": axes
        }));
    }
    let end = sample(session).await?;
    ensure!(end.imu_samples > start.imu_samples, "虚拟加速度计未采样");
    Ok(
        json!({"session":session.id(),"start_ms": start.virtual_ms, "events": events,
        "end_ms":end.virtual_ms, "frames":end.frames, "imu_samples":end.imu_samples}),
    )
}

#[tokio::main]
async fn main() -> Result<()> {
    let [name, peak]: [String; 2] = env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| anyhow::anyhow!("用法 xring_impact <实例> <峰值 mg>"))?;
    let peak: i16 = peak.parse().context("峰值 mg")?;
    ensure!((0..=8000).contains(&peak), "实验范围为 0 到 8000 mg");
    let root = env::var_os("VELALAB_INSTANCES")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("instances"));
    let host = Host::new(env::current_exe()?, "qemu-system-arm", root);
    let device = host.device(&name)?;
    ensure!(device.model().board == "o65m", "请使用 REDMI Watch 5 eSIM");
    let session = device.session()?;
    let menu = session.inspect().await?;
    text(&menu, "游戏记录")?;
    let [l, t, r, b] = text(&menu, "开始游戏")?;
    let original = sample(&session).await?.acceleration_mg;
    let result = timeout(Duration::from_secs(45), async {
        session
            .set_hardware(HardwareInput::Acceleration(REST))
            .await?;
        session
            .tap([((l + r) / 2).try_into()?, ((t + b) / 2).try_into()?], 180)
            .await?;
        play(&session, peak).await
    })
    .await;
    if device.status().await?.session.as_deref() == Some(session.id()) {
        session
            .set_hardware(HardwareInput::Acceleration(original))
            .await
            .context("恢复原加速度输入")?;
    }
    println!("{}", result.context("等待来宾采样超时")??);
    Ok(())
}
