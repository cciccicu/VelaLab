// SPDX-License-Identifier: AGPL-3.0-only
//! A sequence of synthetic arm swings and a stationary control. No
//! pedometer or activity service is called. Read the guest's own dial.
use super::{Device, Observation, Path, Result, ensure, fs, json, observe};
use anyhow::Context;
use std::{f64::consts::PI, time::Duration};
use tokio::time::sleep;
use velalab_emulator::SensorInput;

pub(super) struct Walk {
    cycles: u32,
    cadence: u32,
}

impl Walk {
    pub fn new(cycles: u32, cadence: u32) -> Result<Self> {
        ensure!(
            (10..=45).contains(&cycles) && (80..=140).contains(&cadence),
            "请提供 10 到 45 个摆臂周期及 80 到 140 步每分钟的节奏"
        );
        Ok(Self { cycles, cadence })
    }

    fn duration(&self) -> u64 {
        (120_000 * u64::from(self.cycles)).div_ceil(self.cadence.into())
    }

    // Approximate a 51 cm pendulum driven at half the step rate. The
    // shoulder bobs twice per arm swing. Rotate the specific force into
    // the sensor frame. The forearm roll and transverse motion are inputs
    // of this test fixture, independent of the device's step estimates.
    fn axes(&self, ms: u64, s4: bool) -> [i16; 3] {
        if ms >= self.duration() {
            return [0, if s4 { 1000 } else { -1000 }, 0];
        }
        let w = self.cadence as f64 * PI / 60.0;
        let phase = w * ms as f64 / 1000.0;
        let angle = 0.48 * phase.sin();
        let speed = 0.48 * w * phase.cos();
        let angular_accel = -w * w * angle;
        let g = 9.80665;
        let vertical = 1.0 + 0.032 * 4.0 * w * w * (2.0 * phase + 0.35).cos() / g;
        let x = -0.51 * speed * speed / g - vertical * angle.cos();
        let tangent = 0.51 * angular_accel / g + vertical * angle.sin();
        let (sin, cos) = (0.45 + 0.27 * phase.cos()).sin_cos();
        let transverse = 0.075 * (phase + 0.8).sin();
        let y = tangent * cos - transverse * sin;
        let z = tangent * sin + transverse * cos;
        let chip = if s4 { [-y, -x, -z] } else { [-y, x, z] };
        chip.map(|v| (1000.0 * v).round() as i16)
    }

    pub async fn run(&self, device: &Device, session: &str, dir: &Path) -> Result<()> {
        let s4 = device.model().board == "o62m";
        let duration = self.duration();
        let resting = self.axes(duration, s4);
        let before = take_photo(device, session, dir, "before").await?;
        let mut phases = Vec::new();
        let mut samples = Vec::new();
        for (tag, active) in [("stationary", false), ("swing", true)] {
            device
                .set_sensor(SensorInput::Acceleration(resting))
                .await?;
            let start = observe(device, session).await?;
            let mut last = resting;
            let mut max_gap = 0;
            let mut previous = 0;
            let end = loop {
                let now = observe(device, session).await?;
                let t = now.ms.checked_sub(start.ms).context("虚拟时钟回退")?;
                ensure!(now.key_edges == start.key_edges, "采样期间收到按键");
                if active && t >= 2000 {
                    let ms = t - 2000;
                    let axes = self.axes(ms, s4);
                    if axes != last {
                        device.set_sensor(SensorInput::Acceleration(axes)).await?;
                        max_gap = max_gap.max(ms - previous);
                        samples.push((ms, axes));
                        last = axes;
                        previous = ms;
                    }
                }
                if t >= duration + 7000 {
                    break now;
                }
                sleep(Duration::from_millis(if active { 12 } else { 120 })).await;
            };
            ensure!(
                end.imu_samples > start.imu_samples && end.imu_fifo_bytes > start.imu_fifo_bytes,
                "计步实验期间未观测到 IMU 被读取"
            );
            ensure!(
                start.imu_fifo_dropped == end.imu_fifo_dropped,
                "计步期间发生 FIFO 溢出"
            );
            let picture = take_photo(device, session, dir, tag).await?;
            phases.push(
                json!({"phase":tag,"start":start,"end":end,"picture":picture,
                "longest_input_gap_ms":max_gap}),
            );
        }
        let summary = json!({"board":device.model().board,"session":session,"cadence":self.cadence,
            "cycles":self.cycles,"before":before,"stationary_mg":resting,"duration_ms":duration,"phases":phases});
        fs::write(dir.join("walk.json"), serde_json::to_vec_pretty(&summary)?)?;
        fs::write(dir.join("input.json"), serde_json::to_vec(&samples)?)?;
        println!("{summary}");
        Ok(())
    }
}

// A Home wake, when needed, happens outside the measured interval.
async fn take_photo(device: &Device, session: &str, dir: &Path, name: &str) -> Result<Observation> {
    let current = observe(device, session).await?;
    if !current.visible {
        ensure!(device.wake().await?.panel_visible, "读取表盘前未能唤醒");
    }
    sleep(Duration::from_millis(520)).await;
    let ready = observe(device, session).await?;
    ensure!(ready.visible && ready.power, "读表盘时面板已熄灭");
    fs::write(
        dir.join(format!("{name}.png")),
        device.frame().await?.png()?,
    )?;
    Ok(ready)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn period_range_and_sensor_axes() -> Result<()> {
        assert!(Walk::new(0, 110).is_err() && Walk::new(25, 141).is_err());
        let w = Walk::new(24, 120)?;
        assert_eq!(w.duration(), 24000);
        for ms in (0..1000).step_by(11) {
            let [x, y, z] = w.axes(ms, false);
            assert_eq!(w.axes(ms, true), [x, -y, -z]);
            assert_eq!(w.axes(ms + 1000, false), [x, y, z]);
        }
        assert_eq!(w.axes(w.duration(), false), [0, -1000, 0]);
        Ok(())
    }
}
