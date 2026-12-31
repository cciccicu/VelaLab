//! Exercise the two stock notification switches on a fresh Watch S4.
//! Each write changes one bit. A shared or misidentified accessor must fail.
use super::{Key, Setting, exercise, start};
use crate::{
    BootState,
    settings::{Settings, TimeWindow},
};
use anyhow::{Result, ensure};
use std::time::Duration;

async fn set(settings: &Settings<'_>, wanted: Setting) -> Result<()> {
    let receipt = settings.write(wanted).await?;
    let published = settings
        .wait_published(&receipt, Duration::from_secs(35))
        .await?;
    println!("{published:?}");
    ensure!(published.matches(wanted), "服务当前值或已发布属性不一致");
    Ok(())
}

async fn switches(settings: &Settings<'_>) -> Result<()> {
    use Setting::{NotifyLockedPhone, NotifyScreen};
    let screen = settings.read(Key::NotifyScreen).await?;
    let lock = settings.read(Key::NotifyLockedPhone).await?;
    println!("before: {screen:?}, {lock:?}");
    ensure!(screen.live == Ok(Some(NotifyScreen(false))));
    ensure!(lock.live == Ok(Some(NotifyLockedPhone(false))));
    // Factory defaults may have no published property until first changed.
    for enabled in [true, false] {
        set(settings, NotifyScreen(enabled)).await?;
        let other = settings.read(Key::NotifyLockedPhone).await?;
        println!("phone lock: {other:?}");
        ensure!(
            other.live == Ok(Some(NotifyLockedPhone(false))),
            "手机锁屏条件异常"
        );
    }
    for enabled in [true, false] {
        set(settings, NotifyLockedPhone(enabled)).await?;
        let other = settings.read(Key::NotifyScreen).await?;
        println!("screen: {other:?}");
        ensure!(other.matches(NotifyScreen(false)), "通知亮屏开关异常");
    }
    Ok(())
}

async fn trial(board: &str, version: &str, ota: &str) -> Result<()> {
    exercise(board, version, ota, async |d| {
        let session = start(d, true).await?;
        ensure!(session.status().await?.boot == Some(BootState::Ready));
        let info = session.guest_info(71).await?;
        ensure!(info.echo == 71 && info.target == format!("{board}@{version}"));
        println!("Ready, connected: {}", info.target);
        let settings = session.settings();
        switches(&settings).await?;
        let hours = TimeWindow {
            start_minute: 22 * 60 + 15,
            end_minute: 7 * 60 + 30,
        };
        for (value, all_day) in [
            (Setting::QuietEnabled(true), true),
            (Setting::QuietHours(hours), false),
            (Setting::QuietEnabled(false), false),
        ] {
            set(&settings, value).await?;
            let mode = settings.read(Key::QuietAllDay).await?;
            println!("all day: {mode:?}");
            ensure!(mode.matches(Setting::QuietAllDay(all_day)), "勿扰模式异常");
        }
        ensure!(
            settings
                .read(Key::NotifyScreen)
                .await?
                .matches(Setting::NotifyScreen(false))
        );
        ensure!(
            settings
                .read(Key::NotifyLockedPhone)
                .await?
                .matches(Setting::NotifyLockedPhone(false))
        );
        Ok(())
    })
    .await
}

#[tokio::test]
#[ignore = "needs o62@3.101.47, built worker, guest and QEMU"]
async fn s4_o62() -> Result<()> {
    trial("o62", "3.101.47", "VELALAB_TEST_O62_OTA").await
}

#[tokio::test]
#[ignore = "needs o62lte@3.102.47, built worker, guest and QEMU"]
async fn s4_o62lte() -> Result<()> {
    trial("o62lte", "3.102.47", "VELALAB_TEST_O62LTE_OTA").await
}

#[tokio::test]
#[ignore = "needs o63@3.100.006, built worker, guest and QEMU"]
async fn s4_o63() -> Result<()> {
    trial("o63", "3.100.006", "VELALAB_TEST_O63_OTA").await
}

#[cfg(velalab_device_lab)]
#[tokio::test]
#[ignore = "needs o63w@3.2.76, built lab worker, guest and QEMU"]
async fn s4_o63w() -> Result<()> {
    trial("o63w", "3.2.76", "VELALAB_TEST_O63W_OTA").await
}
