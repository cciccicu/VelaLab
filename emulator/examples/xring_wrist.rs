// SPDX-License-Identifier: AGPL-3.0-only
//! Move the accelerometer on an idle XRING watch. All tilt decisions,
//! display settings, power changes and frames belong to the firmware.
//! Usage: xring_wrist <instance> enabled|disabled <new-directory>
//!        xring_wrist <instance> walk <new-directory> <cycles> <steps/min>
#[path = "xring_wrist/gait.rs"]
mod gait;
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::json;
use std::{
    env,
    f64::consts::{FRAC_PI_2, PI},
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::time::{sleep, timeout};
use velalab_emulator::SensorInput;
use velalab_emulator::{Device, Host};

const PRE_MS: u64 = 2000;
const MOVE_MS: u64 = 650;
const HOLDS: [u64; 2] = [1300, 3600];

// Left wrist. Rotate a 25 cm arm about the elbow, roll the screen
// toward the eyes and reverse the same motion after a variable hold.
// Project gravity plus centripetal and tangential acceleration on the
// chip axes. Positive Y on the screen points towards twelve o'clock.
fn input(ms: u64, hold: u64, s4: bool) -> [i16; 3] {
    let t = ms.saturating_sub(PRE_MS);
    let back = (2 * MOVE_MS + hold).saturating_sub(t);
    let u = t.min(back).min(MOVE_MS) as f64 / MOVE_MS as f64;
    let rate = PI * 1000.0 / MOVE_MS as f64;
    let k = (1.0 - (PI * u).cos()) * 0.5;
    let theta = FRAC_PI_2 * (1.0 - k);
    let roll = 25_f64.to_radians() * k;
    let (omega, alpha) = if u > 0.0 && u < 1.0 {
        (
            -FRAC_PI_2 * 0.5 * rate * (PI * u).sin(),
            -FRAC_PI_2 * 0.5 * rate * rate * (PI * u).cos(),
        )
    } else {
        (0.0, 0.0)
    };
    let x = -theta.sin() - 0.25 * omega * omega / 9.80665;
    let normal = theta.cos() - 0.25 * alpha / 9.80665;
    let (y, z) = (normal * roll.sin(), normal * roll.cos());
    let chip = if s4 { [-y, -x, -z] } else { [-y, x, z] };
    chip.map(|a| (a * 1000.0).round() as i16)
}

#[derive(Serialize)]
struct Observation {
    ms: u64,
    power: bool,
    visible: bool,
    frames: u64,
    key_edges: u64,
    imu_samples: u64,
    imu_fifo_bytes: u64,
    imu_fifo_dropped: u64,
    imu_config_frames: u64,
    imu_range_reads: u64,
}

async fn observe(device: &Device, session: &str) -> Result<Observation> {
    let state = device.status().await?;
    ensure!(
        state.session.as_deref() == Some(session),
        "实验期间实例发生变化"
    );
    let p = state.probe.context("QEMU 未运行")?;
    let d = p.xring.context("需要 XRING 诊断")?;
    ensure!(
        p.qmp == "running" && !d.panel_idle && d.frame_errors == 0,
        "设备暂停、处于息屏表盘或显示传输异常"
    );
    Ok(Observation {
        ms: d.virtual_ms,
        power: d.panel_power,
        visible: p.panel_visible,
        frames: d.frames,
        key_edges: d.key_edges,
        imu_samples: d.imu_samples,
        imu_fifo_bytes: d.imu_fifo_bytes,
        imu_fifo_dropped: d.imu_fifo_dropped,
        imu_config_frames: d.imu_config_frames,
        imu_range_reads: d.imu_range_reads,
    })
}

async fn cycle(
    device: &Device,
    session: &str,
    dir: &Path,
    hold: u64,
    enabled: bool,
) -> Result<u64> {
    let before = observe(device, session).await?;
    ensure!(
        !before.power && !before.visible,
        "请关闭息屏显示，回到表盘并等待自然熄屏"
    );
    let mut previous = (false, false);
    let mut changes = Vec::new();
    let mut inputs = Vec::new();
    let mut last = None;
    let mut lit = None;
    let mut dark = None;
    let mut photo = false;
    let s4 = device.model().board == "o62m";
    let end = loop {
        let o = observe(device, session).await?;
        let t = o.ms.checked_sub(before.ms).context("虚拟时钟回退")?;
        ensure!(o.key_edges == before.key_edges, "实验期间收到按键");
        let value = input(t, hold, s4);
        if last != Some(value) {
            device.set_sensor(SensorInput::Acceleration(value)).await?;
            inputs.push((t, value));
            last = Some(value);
        }
        if previous != (o.power, o.visible) {
            previous = (o.power, o.visible);
            changes.push(json!({"at_ms":t,"state":o}));
            if o.visible {
                // A short blank between the first two frames is not
                // a wrist-down event. Keep every edge in the transcript.
                lit.get_or_insert(t);
                dark = None;
            } else if lit.is_some() {
                dark.get_or_insert(t);
            }
        }
        if !photo
            && o.visible
            && o.frames > before.frames
            && lit.is_some_and(|at| t >= at + 180)
            && t < PRE_MS + MOVE_MS + hold
        {
            let frame = device.frame().await?;
            fs::write(dir.join(format!("raised-{hold}.png")), frame.png()?)?;
            photo = true;
        }
        if t >= PRE_MS + 2 * MOVE_MS + hold + 2350 {
            break o;
        }
        sleep(Duration::from_millis(12)).await;
    };
    let duration = dark.zip(lit).map(|(b, a)| b.saturating_sub(a));
    let summary = json!({"board":device.model().board,"session":session,"mode_enabled":enabled,
        "hold_ms":hold,"before":before,"after":end,"changes":changes,"visible_ms":duration,
        "photo":photo,"acceleration_mg":inputs});
    fs::write(
        dir.join(format!("cycle-{hold}.json")),
        serde_json::to_vec_pretty(&summary)?,
    )?;
    ensure!(
        end.imu_samples > before.imu_samples && end.imu_fifo_bytes > before.imu_fifo_bytes,
        "传感器没有持续采样或读取 FIFO"
    );
    ensure!(
        end.imu_fifo_dropped == before.imu_fifo_dropped,
        "动作期间发生 FIFO 溢出"
    );
    if !enabled {
        ensure!(
            changes.is_empty() && end.frames == before.frames,
            "关闭对照期间发生了亮屏或刷新"
        );
        return Ok(0);
    }
    ensure!(
        lit.is_some_and(|at| at >= PRE_MS && at < PRE_MS + MOVE_MS + hold)
            && dark.is_some_and(|at| at >= PRE_MS + MOVE_MS + hold)
            && !end.power
            && photo,
        "未观察到完整抬腕和放下过程，请检查抬腕设置与传感器量程，见 cycle-{hold}.json"
    );
    duration.context("缺少放下后的熄屏事件")
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let usage = "用法 xring_wrist <实例> enabled|disabled <新目录> 或 xring_wrist <实例> walk <新目录> <周期数> <步/分钟>";
    let [name, mode, out, params @ ..] = args.as_slice() else {
        anyhow::bail!(usage)
    };
    let walk = match (mode.as_str(), params) {
        ("walk", [cycles, cadence]) => Some(gait::Walk::new(
            cycles.parse().context("周期数")?,
            cadence.parse().context("节奏")?,
        )?),
        ("enabled" | "disabled", []) => None,
        _ => anyhow::bail!(usage),
    };
    let enabled = mode == "enabled";
    let root = env::var_os("VELALAB_INSTANCES")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("instances"));
    let device = Host::new(env::current_exe()?, "qemu-system-arm", root).device(name)?;
    let status = device.status().await?;
    let session = status.session.context("实例未启动")?;
    let original = status
        .probe
        .and_then(|p| p.xring)
        .context("缺少 XRING 诊断")?
        .acceleration_mg;
    let dir = Path::new(out);
    fs::create_dir(dir).with_context(|| format!("创建新目录 {out}"))?;
    let limit = if walk.is_some() { 480 } else { 120 };
    let result = timeout(Duration::from_secs(limit), async {
        if let Some(walk) = walk {
            return walk.run(&device, &session, dir).await;
        }
        let mut durations = [0; 2];
        for (n, hold) in HOLDS.into_iter().enumerate() {
            durations[n] = cycle(&device, &session, dir, hold, enabled).await?;
        }
        ensure!(
            !enabled || durations[1] > durations[0] + 1000,
            "两次显示时间差不足 1 秒，无法区分手腕动作与超时"
        );
        println!(
            "{}",
            json!({"hold_ms":HOLDS,"visible_ms":durations,"mode":mode})
        );
        Ok(())
    })
    .await;
    if device.status().await?.session.as_deref() == Some(&session) {
        device
            .set_sensor(SensorInput::Acceleration(original))
            .await?;
    }
    result.context("手腕运动实验超时")?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stationary_and_return() {
        for hold in HOLDS {
            for s4 in [false, true] {
                let rest = input(0, hold, s4);
                assert_eq!(rest, if s4 { [0, 1000, 0] } else { [0, -1000, 0] });
                let plateau = input(PRE_MS + MOVE_MS, hold, s4);
                assert_eq!(plateau, if s4 { [-423, 0, -906] } else { [-423, 0, 906] });
                for ms in 0..=MOVE_MS {
                    let v = input(PRE_MS + ms, hold, s4);
                    assert_eq!(input(PRE_MS + MOVE_MS * 2 + hold - ms, hold, s4), v);
                    assert!(v.iter().all(|n| n.unsigned_abs() < 2000));
                }
            }
        }
    }
}
