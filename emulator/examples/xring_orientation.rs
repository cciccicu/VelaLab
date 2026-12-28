// SPDX-License-Identifier: AGPL-3.0-only
//! Open the stock compass first. Feed a virtual wrist motion and four
//! quarter turns to the sensors. No screen event or heading is supplied.
use anyhow::{Context, Result, ensure};
use serde_json::json;
use std::{
    env,
    f64::consts::{FRAC_PI_2, PI, TAU},
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::time::{sleep, timeout};
use velalab_emulator::SensorInput;
use velalab_emulator::{Device, Host, XringDiagnostics};

type Vector = [f64; 3];

fn ease(x: f64) -> f64 {
    (1.0 - (PI * x.clamp(0.0, 1.0)).cos()) * 0.5
}

// Roll, pitch and yaw in radians. Fade back to level before each series
// of 90 degree turns. Keep yaw continuous at the end of calibration.
fn pose(t: f64) -> Vector {
    if t < 8.0 {
        let w = TAU * t / 3.4;
        let k = ease((8.0 - t) / 1.3);
        [
            2.0 * w.sin() * k,
            1.55 * (0.64 * w).cos() * k,
            (0.67 * w - 2.0 * TAU) * k,
        ]
    } else {
        let n = (t - 8.0) / 3.0;
        let quarter = n.floor() + ease((n.fract() - 0.61) / 0.35);
        [0.0, 0.0, FRAC_PI_2 * quarter.min(4.0)]
    }
}

// World to wrist, R_x(-roll) R_y(-pitch) R_z(-yaw).
fn project([x, y, z]: Vector, [a, b, c]: Vector) -> Vector {
    let (sa, ca) = a.sin_cos();
    let (sb, cb) = b.sin_cos();
    let (sc, cc) = c.sin_cos();
    let (x, y) = (x * cc + y * sc, -x * sc + y * cc);
    let (x, z) = (x * cb - z * sb, x * sb + z * cb);
    [x, y * ca + z * sa, -y * sa + z * ca]
}

// Body rates are not the Euler angle derivatives.
fn rate(t: f64) -> Vector {
    let [a, b, _] = pose(t);
    let (sa, ca) = a.sin_cos();
    let (sb, cb) = b.sin_cos();
    let (p, q) = (pose(t - 0.001), pose(t + 0.001));
    let [da, db, dc] = std::array::from_fn(|i| (q[i] - p[i]) / 0.002);
    [
        da - dc * sb,
        db * ca + dc * cb * sa,
        -db * sa + dc * cb * ca,
    ]
}

fn inputs(t: f64, s4: bool) -> ([i16; 3], [i32; 3], [i32; 3]) {
    let angles = pose(t);
    // Candidate chip orientations for the two tested boards. These
    // belong to the experimental rig, not to the silicon models.
    let imu = |[x, y, z]: Vector| {
        if s4 { [-y, -x, -z] } else { [-y, x, z] }
    };
    let [x, y, z] = project([0.0, 30000.0, -36000.0], angles);
    let mag = if s4 { [-x, -y, z] } else { [y, -x, z] };
    (
        imu(project([0.0, 0.0, 1000.0], angles)).map(|v| v.round() as i16),
        imu(rate(t)).map(|v| (v.to_degrees() * 1000.0).round() as i32),
        mag.map(|v| v.round() as i32),
    )
}

async fn read(device: &Device, session: &str) -> Result<XringDiagnostics> {
    let state = device.status().await?;
    ensure!(state.session.as_deref() == Some(session), "实例会话已改变");
    let probe = state.probe.context("QEMU 未运行")?;
    ensure!(
        probe.qmp == "running" && probe.panel_visible,
        "设备暂停或息屏"
    );
    probe.xring.context("缺少 XRING 诊断")
}

async fn run(device: &Device, session: &str, out: &Path, changed: &mut bool) -> Result<()> {
    let board = device.model().board;
    let check = read(device, session).await?;
    sleep(Duration::from_millis(650)).await;
    let start = read(device, session).await?;
    ensure!(
        start.mag_consumed > check.mag_consumed && start.gyro_samples > check.gyro_samples,
        "请先在原厂界面打开指南针，等待磁力计和陀螺仪开始采样"
    );
    fs::create_dir(out).with_context(|| format!("需要新的输出目录 {}", out.display()))?;
    let mut captures = [0, 2, 4, 6, 9, 12, 15, 18, 21].into_iter().peekable();
    let mut events = Vec::new();
    let mut next = 0;
    while captures.peek().is_some() {
        let now = read(device, session).await?;
        let ms = now
            .virtual_ms
            .checked_sub(start.virtual_ms)
            .context("来宾时钟复位")?;
        if ms < next {
            sleep(Duration::from_millis(6)).await;
            continue;
        }
        let (mg, mdps, nt) = inputs(ms as f64 / 1000.0, board == "o62m");
        *changed = true;
        device
            .set_sensor(SensorInput::Motion { mg, mdps, nt })
            .await?;
        let photo = captures.next_if(|n| ms >= *n * 1000_u64);
        if let Some(n) = photo {
            let file = out.join(format!("t{n:02}.png"));
            fs::write(&file, device.frame().await?.png()?)
                .with_context(|| format!("写入 {}", file.display()))?;
        }
        events.push(json!({
            "ms":ms, "accel_mg":mg, "gyro_mdps":mdps, "field_nt":nt, "image_s":photo,
            "frames":now.frames, "imu_samples":now.imu_samples,
            "gyro_samples":now.gyro_samples,"gyro_data_reads":now.gyro_data_reads,
            "mag_consumed":now.mag_consumed,"imu_fifo_bytes":now.imu_fifo_bytes
        }));
        next = ms + 30;
    }
    let end = read(device, session).await?;
    let summary = json!({
        "board":board,"session":session,"start_ms":start.virtual_ms,"end_ms":end.virtual_ms,
        "updates":events.len(), "frames":end.frames-start.frames,
        "gyro_samples":end.gyro_samples-start.gyro_samples,
        "mag_consumed":end.mag_consumed-start.mag_consumed
    });
    fs::write(
        out.join("motion.json"),
        serde_json::to_vec(&json!({"summary":summary,"events":events}))?,
    )?;
    ensure!(
        end.mag_consumed > start.mag_consumed && end.gyro_samples > start.gyro_samples,
        "采样未继续，请检查 motion.json 和原始画面"
    );
    println!("{summary}");
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let [name, path]: [String; 2] = env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| anyhow::anyhow!("用法 xring_orientation <实例> <新输出目录>"))?;
    let root = env::var_os("VELALAB_INSTANCES")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("instances"));
    let host = Host::new(env::current_exe()?, "qemu-system-arm", root);
    let device = host.device(&name)?;
    let session = device.status().await?.session.context("请先启动实例")?;
    let original = read(&device, &session).await?;
    let mut changed = false;
    let result = timeout(
        Duration::from_secs(100),
        run(&device, &session, Path::new(&path), &mut changed),
    )
    .await;
    if changed && device.status().await?.session.as_deref() == Some(&session) {
        device
            .set_sensor(SensorInput::Motion {
                mg: original.acceleration_mg,
                mdps: original.angular_rate_mdps,
                nt: original.magnetic_nt,
            })
            .await?;
    }
    result.context("等待运动实验结束超时")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_rates_match_rotation_of_both_reference_vectors() {
        // u is stationary in world coordinates. Its time derivative in
        // wrist coordinates is u cross omega, including during tilt.
        for world in [[0.0, 0.0, 1.0], [0.0, 0.64, -0.77]] {
            for step in 0..2100 {
                let t = step as f64 * 0.01;
                let [x, y, z] = project(world, pose(t));
                let [a, b, c] = rate(t);
                let expected = [y * c - z * b, z * a - x * c, x * b - y * a];
                let p = project(world, pose(t - 0.001));
                let q = project(world, pose(t + 0.001));
                for i in 0..3 {
                    assert!(((q[i] - p[i]) / 0.002 - expected[i]).abs() < 0.001);
                }
            }
        }
    }

    #[test]
    fn four_turns_close_and_each_plateau_is_stationary() {
        for s4 in [false, true] {
            let mut last: Option<[i32; 3]> = None;
            for t in [9.0, 12.0, 15.0, 18.0, 21.0] {
                let (g, w, field) = inputs(t, s4);
                assert_eq!(g[2].unsigned_abs(), 1000);
                assert_eq!(w, [0; 3]);
                if let Some([x, y, _]) = last {
                    assert_eq!([field[0], field[1]], [y, -x]);
                }
                last = Some(field);
            }
            assert_eq!(inputs(9.0, s4), inputs(21.0, s4));
        }
    }
}
