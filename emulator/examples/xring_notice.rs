// SPDX-License-Identifier: AGPL-3.0-only
//! A local notification from a virtual companion. Test data only.
//! Record transport and actual firmware presentation separately.
mod xring_client;
use anyhow::{Context, Result, ensure};
use corelib::device::notification::{self, NotificationContent};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::time::{sleep, timeout};
use xring_client::Client;

#[derive(Clone, Copy, PartialEq)]
enum View {
    Banner,
    WakeAfter,
    Center,
}

const BODY: &str = "XRING local notification";
const SOURCE: &str = "org.velalab.xring.demo";

async fn observe(client: &Client, path: &Path, stage: &str, marker: &str) -> Result<Value> {
    let device = &client.device;
    let s = device.status().await?;
    ensure!(
        s.session.as_ref() == Some(&client.session),
        "开发实例会话已改变"
    );
    let state = s.probe.context("设备不在运行")?;
    let d = state.xring.context("无法读 XRING 计数")?;
    let mut row = json!({"stage":stage,"virtual_ms":d.virtual_ms,"frames":d.frames,"awake":state.panel_visible,
        "power":d.panel_power,"reset_n":d.panel_reset_n,"valid_frame":d.panel_valid_frame,
        "acl_tx":d.acl_tx,"acl_rx":d.acl_rx,"haptic_effects":d.haptic_effects});
    if state.panel_visible {
        fs::write(
            path.join(format!("{stage}.png")),
            device.frame().await?.png()?,
        )?;
        match device.inspect().await {
            Ok(tree) => {
                let labels: Vec<_> = tree
                    .nodes
                    .iter()
                    .filter_map(|n| n.text.as_deref())
                    .filter(|v| v.contains(marker))
                    .collect();
                row["matched"] = json!(labels);
                row["nodes"] = json!(tree.nodes.len());
                row["empty_center"] = json!(
                    tree.nodes
                        .iter()
                        .any(|n| matches!(n.text.as_deref(), Some("暂无消息" | "暂无消息通知")))
                );
                row["body_observed"] = json!(
                    tree.nodes
                        .iter()
                        .any(|n| n.text.as_deref().is_some_and(|v| v.contains(BODY)))
                );
            }
            Err(e) => row["inspection_error"] = json!(format!("{e:#}")),
        }
    }
    fs::write(
        path.join(format!("{stage}.json")),
        serde_json::to_vec_pretty(&row)?,
    )?;
    Ok(row)
}

async fn trial(client: &Client, path: &Path, view: View) -> Result<Value> {
    let wake_after = view != View::Banner;
    let addr = &client.device.config().mac;
    let id = getrandom::u32()?;
    let marker = format!("{id:08X}");
    let title = format!("Test {marker}");
    if !wake_after {
        client.device.wake().await?;
        sleep(Duration::from_millis(400)).await;
    }
    let before = observe(client, path, "before", &marker).await?;
    ensure!(
        before["awake"] == !wake_after,
        "面板状态与实验不符，请先检查当前画面"
    );
    let entry = NotificationContent {
        id,
        app_name: "VelaLab".into(),
        title: title.clone(),
        sub_title: String::new(),
        text: BODY.into(),
        timestamp_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)?
            .as_millis()
            .try_into()?,
        live_activity: None,
    };
    timeout(
        Duration::from_secs(5),
        notification::send(addr.clone(), SOURCE.into(), entry),
    )
    .await
    .context("通知入队超时")??;
    let samples = async {
        let mut log = Vec::new();
        if wake_after {
            sleep(Duration::from_millis(1200)).await;
            log.push(observe(client, path, "before-wake", &marker).await?);
            if view == View::Center {
                // Allow the transient reminder to expire with the screen
                // off. A swipe from the dial opens the notification list.
                let start = before["virtual_ms"].as_u64().unwrap_or_default();
                timeout(Duration::from_secs(30), async {
                    loop {
                        let s = client.device.status().await?;
                        ensure!(s.session.as_ref() == Some(&client.session), "实例会话改变");
                        let p = s.probe.and_then(|p| p.xring).context("读取虚拟时间")?;
                        if p.virtual_ms.saturating_sub(start) >= 12000 {
                            return Ok::<_, anyhow::Error>(());
                        }
                        sleep(Duration::from_millis(250)).await;
                    }
                })
                .await
                .context("等待通知横幅结束超时")??;
            }
            client.device.wake().await?;
            if view == View::Center {
                sleep(Duration::from_millis(650)).await;
                log.push(observe(client, path, "dial", &marker).await?);
                let [w, h] = client.device.model().screen;
                client
                    .device
                    .swipe([w / 2, h / 12], [w / 2, h * 7 / 8], 425)
                    .await?;
            }
        }
        for i in 1..=6 {
            sleep(Duration::from_millis(520)).await;
            let row = observe(client, path, &format!("visible-{i}"), &marker).await?;
            let shown = row["body_observed"] == true
                && row["matched"].as_array().is_some_and(|a| !a.is_empty());
            log.push(row);
            if shown && i >= 3 {
                break;
            }
        }
        Ok::<_, anyhow::Error>(log)
    }
    .await;
    timeout(
        Duration::from_secs(5),
        notification::remove(addr.clone(), SOURCE.into(), id),
    )
    .await
    .context("撤回入队超时")??;
    let mut after = Vec::new();
    for i in 1..=3 {
        sleep(Duration::from_millis(720)).await;
        after.push(observe(client, path, &format!("after-{i}"), &marker).await?);
    }
    // On S4 a reminder can outlast its notification center entry. Check
    // the screen after a real sleep/wake transition as a separate stage.
    let mut woke = false;
    if !client
        .device
        .status()
        .await?
        .probe
        .context("设备不在运行")?
        .panel_visible
    {
        client.device.wake().await?;
        sleep(Duration::from_millis(700)).await;
        woke = true;
        after.push(observe(client, path, "after-wake", &marker).await?);
    }
    let samples = samples?;
    let shown = samples
        .iter()
        .any(|s| s["matched"].as_array().is_some_and(|v| !v.is_empty()));
    let detail = samples.iter().any(|s| {
        s["body_observed"] == true && s["matched"].as_array().is_some_and(|v| !v.is_empty())
    });
    // An unreadable tree or sleeping panel does not establish removal.
    let empty = after.iter().any(|row| row["empty_center"] == true);
    let cleared = shown
        && after
            .iter()
            .rev()
            .find(|s| s["matched"].is_array())
            .is_some_and(|s| s["matched"] == json!([]) && s["body_observed"] == false);
    Ok(json!({
        "session":client.session,"title":title,"body":BODY,
        "enqueued":true,"marker_observed":shown,"detail_observed":detail,
        "wake_after":wake_after,"woke_after_removal":woke,
        "center":view == View::Center,"observed_empty_center":empty,
        "removal_enqueued":true,"marker_no_longer_visible":cleared,
        "before":before,"samples":samples,"after":after
    }))
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let (name, folder, view) = match args.as_slice() {
        [n, p] => (n, p, View::Banner),
        [n, p, mode] if mode == "--wake-after" => (n, p, View::WakeAfter),
        [n, p, mode] if mode == "--center" => (n, p, View::Center),
        _ => anyhow::bail!("用法 xring_notice <开发实例> <新输出目录> [--wake-after | --center]"),
    };
    let client = Client::open(name).await?;
    let path = Path::new(folder);
    fs::create_dir(path).with_context(|| format!("需要新目录 {}", path.display()))?;
    client.connect().await?;
    let result = trial(&client, path, view).await;
    let end = client.disconnect().await;
    let result = result?;
    end?;
    println!("{result}");
    ensure!(
        result["marker_observed"] == true,
        "通知已入队，前台控件树未确认标识，请查阅屏幕记录"
    );
    ensure!(
        result["detail_observed"] == true,
        "已显示通知标题，未在同一棵树中观察到完整正文"
    );
    ensure!(
        result["marker_no_longer_visible"] == true,
        "撤回已入队，未观察到标识从当前页面消失"
    );
    ensure!(
        view != View::Center || result["observed_empty_center"] == true,
        "未确认通知中心为空，示例不会删除其他通知"
    );
    Ok(())
}
