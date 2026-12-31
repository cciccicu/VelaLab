//! Long regression for guest-initiated resets only observable after multiple
//! minutes in standby. Requires the same environment variables as xring_live.
//! Run explicitly with --test xring_standby -- --ignored --nocapture.
//! Uses normal startup pairing and clock synchronization, then leaves the guest idle.
use anyhow::{Context, Result, ensure};
use std::{
    env, thread,
    time::{Duration, Instant},
};

mod xring_support;
use xring_support::{Lab, Sample, nci_exchange};

const STANDBY_MS: u64 = 600_000;

fn record(phase: &str, s: &Sample) {
    let d = &s.xring;
    println!(
        "{}@{} {} {phase} 亮屏={} 供电={} 时间={}ms 按键边沿={} 帧={} 显示错误={} AP={} IMU={} FIFO={} NFC 边沿={} NFC 就绪={}",
        s.device.model,
        s.device.version,
        s.session,
        s.panel_visible,
        d.panel_power,
        d.virtual_ms,
        d.key_edges,
        d.frames,
        d.frame_errors,
        d.ap_ticks,
        d.imu_samples,
        d.imu_fifo_bytes,
        d.nfc_ready_edges,
        d.nfc_ready
    );
}

fn exercise(var: &str, board: &str, screen: [u32; 2]) -> Result<()> {
    let lab = Lab::new()?;
    let path = env::var(var).with_context(|| format!("请提供独立测试固件 {var}"))?;
    lab.invoke(&["emulator", "create", board, "xrtest", "--ota", &path])?;
    let run = (|| -> Result<()> {
        let boot = lab.start()?;
        ensure!(
            boot.device.model == board && boot.panel_visible,
            "{board} 未到达活动页"
        );
        record("start", &boot);
        lab.capture("before.png", screen)?;
        let status = || -> Result<Sample> {
            let s = lab.sample(&boot.session)?;
            ensure!(s.xring.frame_errors == 0, "{board} 有未支持的显示传输");
            Ok(s)
        };
        let until = Instant::now() + Duration::from_secs(120);
        let dark = loop {
            let s = status()?;
            if !s.panel_visible && !s.xring.panel_power {
                break s;
            }
            ensure!(Instant::now() < until, "{board} 没有自然息屏");
            thread::sleep(Duration::from_secs(1));
        };
        record("sleep", &dark);
        let start = dark.xring.virtual_ms;
        let until = Instant::now() + Duration::from_millis(STANDBY_MS * 3);
        let mut last = 0;
        let end = loop {
            thread::sleep(Duration::from_secs(4));
            let s = status()?;
            let elapsed = s
                .xring
                .virtual_ms
                .checked_sub(start)
                .context("来宾时钟回退")?;
            if elapsed >= STANDBY_MS {
                break s;
            }
            if elapsed >= last + 60_000 {
                record("idle", &s);
                last = elapsed;
            }
            ensure!(
                Instant::now() < until,
                "{board} 待机测试超时，来宾已运行 {elapsed} ms"
            );
        };
        record("before-wake", &end);
        ensure!(
            !end.panel_visible && nci_exchange(&end.xring, board),
            "{board} 待机结束时屏幕意外开启或 NCI 响应未被取走"
        );
        ensure!(
            end.xring.ap_ticks > dark.xring.ap_ticks
                && end.xring.imu_samples > dark.xring.imu_samples
                && end.xring.imu_fifo_bytes > dark.xring.imu_fifo_bytes,
            "{board} 待机期间 AP 或传感器计数未增加"
        );
        lab.command(&["wake"])?;
        let awake = status()?;
        record("wake", &awake);
        ensure!(
            awake.panel_visible
                && !awake.xring.panel_idle
                && awake.xring.panel_valid_frame
                && awake.xring.frames > end.xring.frames
                && awake.xring.key_edges == end.xring.key_edges,
            "{board} 固件亮屏失败或产生了额外按键事件"
        );
        lab.capture("after.png", screen)?;
        lab.command(&["widget-tree"])?;
        let tree = lab.rt.block_on(lab.device()?.session()?.inspect())?;
        ensure!(tree.nodes.len() > 1, "{board} 唤醒后没有控件树");
        Ok(())
    })();
    let stop = lab.command(&["stop"]);
    run?;
    stop.context("停止待机测试实例")?;
    Ok(())
}

#[test]
#[ignore = "full o65m OTA, CLI and QEMU, ten minutes of guest standby"]
fn redmi_standby() -> Result<()> {
    exercise("VELALAB_XRING_O65M", "o65m", [432, 514])
}

#[test]
#[ignore = "full o62m OTA, CLI and QEMU, ten minutes of guest standby"]
fn anniversary_standby() -> Result<()> {
    exercise("VELALAB_XRING_O62M", "o62m", [466, 466])
}
