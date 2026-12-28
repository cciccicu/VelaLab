// SPDX-License-Identifier: AGPL-3.0-only
//! Exercise the sleeping display of an already running XRING instance.
//! Configure the chosen mode on the watch first. No setting is changed here.
//! Usage: xring_display <instance> aod|double <new-output-directory>
use anyhow::{Context, Result, bail, ensure};
use serde_json::json;
use std::{env, fs, path::PathBuf, time::Duration};
use tokio::time::{sleep, timeout};
use velalab_emulator::{Button, Device, Host};

struct Run {
    device: Device,
    session: String,
    dir: PathBuf,
}

#[derive(serde::Serialize)]
struct Panel {
    ms: u64,
    frames: u64,
    key_edges: u64,
    visible: bool,
    power: bool,
    idle: bool,
    dsi_packets: u64,
}

impl Run {
    async fn panel(&self) -> Result<Panel> {
        let s = self.device.status().await?;
        ensure!(s.session.as_deref() == Some(&self.session), "实例已重启");
        let p = s.probe.context("无法读取设备状态")?;
        ensure!(p.qmp == "running", "QEMU 处于 {}", p.qmp);
        let d = p.xring.context("缺少 XRING 诊断")?;
        ensure!(d.frame_errors == 0, "显示传输失败");
        Ok(Panel {
            ms: d.virtual_ms,
            frames: d.frames,
            key_edges: d.key_edges,
            visible: p.panel_visible,
            power: d.panel_power,
            idle: d.panel_idle,
            dsi_packets: d.dsi_packets,
        })
    }

    async fn capture(&self, name: &str) -> Result<Vec<u8>> {
        let f = self.device.frame().await?;
        fs::write(self.dir.join(format!("{name}.png")), f.png()?)?;
        Ok(f.rgb.to_vec())
    }

    async fn after(&self, start: &Panel, delay_ms: u64) -> Result<Panel> {
        loop {
            let p = self.panel().await?;
            let elapsed = p.ms.checked_sub(start.ms).context("虚拟时钟回退")?;
            ensure!(
                p.key_edges == start.key_edges
                    && p.visible == start.visible
                    && p.idle == start.idle
                    && p.power == start.power,
                "观测期间设备改变了显示模式或收到了按键"
            );
            if elapsed >= delay_ms {
                return Ok(p);
            }
            sleep(Duration::from_millis((delay_ms - elapsed).min(450))).await;
        }
    }

    async fn aod(&self, start: &Panel) -> Result<Panel> {
        ensure!(
            start.power && start.visible && start.idle,
            "请先启用息屏显示并等待息屏表盘"
        );
        let before = self.capture("idle").await?;
        let p = self.after(start, 65_000).await?;
        ensure!(p.frames > start.frames, "跨分钟未观察到新帧");
        ensure!(before != self.capture("later").await?, "息屏画面没有变化");
        let wake = self.device.wake().await?;
        ensure!(
            matches!(wake.button, Some(Button::Home)) && wake.taps == 0,
            "未通过一次 Home 按键唤醒"
        );
        Ok(p)
    }

    async fn double(&self, start: &Panel) -> Result<Panel> {
        ensure!(
            !start.power && !start.visible && !start.idle,
            "请关闭息屏显示，启用双击亮屏并等待面板断电"
        );
        let center = self.device.model().screen.map(|v| v / 2);
        self.device.tap(center, 80).await?;
        let single = self.after(start, 1500).await?;
        ensure!(single.frames == start.frames, "单击后出现了新帧");
        self.device.tap(center, 80).await?;
        let late = self.after(&single, 1500).await?;
        ensure!(late.frames == single.frames, "间隔过长的点按触发了新帧");
        self.device.tap(center, 80).await?;
        sleep(Duration::from_millis(95)).await;
        self.device.tap(center, 80).await?;
        Ok(late)
    }

    async fn exercise(&self, mode: &str) -> Result<()> {
        let start = self.panel().await?;
        let (last, edges) = match mode {
            "aod" => (self.aod(&start).await?, 2),
            "double" => (self.double(&start).await?, 0),
            _ => bail!("未知模式 {mode}"),
        };
        let awake = timeout(Duration::from_secs(8), async {
            loop {
                let p = self.panel().await?;
                if p.visible && !p.idle && p.frames > last.frames {
                    return Ok::<_, anyhow::Error>(p);
                }
                sleep(Duration::from_millis(80)).await;
            }
        })
        .await
        .context("等待唤醒后的新帧超时")??;
        ensure!(
            awake.key_edges == start.key_edges + edges,
            "按键边沿数量不符"
        );
        self.capture("awake").await?;
        let tree = self.device.inspect().await?;
        ensure!(
            tree.session == self.session && !tree.nodes.is_empty(),
            "未读到当前页面"
        );
        let report = json!({
            "board":self.device.model().board, "session":self.session, "mode":mode,
            "start":start, "before_wake":last, "awake":awake, "nodes":tree.nodes.len()
        });
        fs::write(
            self.dir.join("result.json"),
            serde_json::to_vec_pretty(&report)?,
        )?;
        println!("{report}");
        Ok(())
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let [name, mode, out]: [String; 3] = env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| anyhow::anyhow!("用法 xring_display <实例> aod|double <新目录>"))?;
    let root = env::var_os("VELALAB_INSTANCES")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("instances"));
    let device = Host::new(env::current_exe()?, "qemu-system-arm", root).device(&name)?;
    let session = device.status().await?.session.context("实例未启动")?;
    ensure!(matches!(mode.as_str(), "aod" | "double"), "未知模式 {mode}");
    let dir = PathBuf::from(out);
    fs::create_dir(&dir).with_context(|| format!("创建新目录 {}", dir.display()))?;
    let run = Run {
        device,
        session,
        dir,
    };
    timeout(Duration::from_secs(240), run.exercise(&mode))
        .await
        .context("显示实验超时")?
}
