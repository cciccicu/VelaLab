//! Opt-in regression on a brand-new local device. Never opens the user's instances.
use super::{Commit, Key, Setting};
use crate::settings::ScreenTimeout;
use crate::{
    BluetoothState, Button, ConfigUpdate, DebugService, DevelopmentSetup, Device, Host,
    RawHardware, Session, SetupChange, StartOptions,
};
use anyhow::{Context, Result, ensure};
use std::{env, path::PathBuf, time::Duration};
use tokio::time::{sleep, timeout};

async fn clock(session: &Session) -> Result<u64> {
    let RawHardware::Bes {
        readings: Some(readings),
        ..
    } = session.raw_hardware().await?
    else {
        anyhow::bail!("missing BES virtual clock");
    };
    Ok(readings.virtual_ms)
}

async fn wait_panel(session: &Session, visible: bool) -> Result<u64> {
    timeout(Duration::from_secs(100), async {
        loop {
            let state = session.status().await?;
            ensure!(state.boot_generation == Some(0), "unexpected reset");
            let probe = state.probe.context("panel unavailable")?;
            if probe.panel_visible == visible {
                return clock(session).await;
            }
            sleep(Duration::from_millis(75)).await;
        }
    })
    .await
    .context("panel transition timed out")?
}

async fn start(device: &Device, debug: bool) -> Result<Session> {
    let run = device
        .start(StartOptions {
            wait: true,
            wait_timeout: None,
            debug,
        })
        .await?;
    ensure!(
        matches!(run.status.bluetooth, Some(BluetoothState::Connected)),
        "companion offline"
    );
    device.session()
}

async fn verify(device: &Device, factory_timeout: u32) -> Result<()> {
    // Never press a button or inspect the UI during setup or the write.
    let first = start(device, true).await?;
    let settings = first.settings();
    let original = settings.read(Key::ScreenTimeout).await?;
    ensure!(
        original.live == Ok(Some(Setting::decode(Key::ScreenTimeout, factory_timeout))),
        "factory policy {original:?}"
    );
    // Q63 can already have a dormant 10 s duration while automatic is active.
    let target = 10_000;
    let wanted = Setting::ScreenTimeout(ScreenTimeout::Milliseconds(target));
    let now = settings.write(wanted).await?;
    println!("Initial {original:?}, immediate {now:?}");
    let published = settings
        .wait_published(&now, Duration::from_secs(35))
        .await?;
    println!("Published {published:?}");
    ensure!(published.matches(wanted));
    ensure!(settings.commit().await? == Commit::Confirmed);
    device.stop(false).await?;

    // A cold boot distinguishes the live cache and the published property
    // from a durable change. One subsequent Home press starts the stopwatch.
    let second = start(device, true).await?;
    ensure!(first.id() != second.id());
    let stored = second.settings().read(Key::ScreenTimeout).await?;
    println!("Cold boot {stored:?}");
    ensure!(stored.matches(wanted));
    wait_panel(&second, false).await?;
    let pressed = clock(&second).await?;
    second.button(Button::Home, 380).await?;
    let lit = wait_panel(&second, true).await?;
    let off = wait_panel(&second, false).await?;
    let delay = off.checked_sub(pressed).context("clock moved backwards")?;
    println!("Home at {pressed}, lit at {lit}, off at {off}, elapsed {delay} ms");
    ensure!(
        delay.abs_diff(u64::from(target)) <= 1500,
        "unexpected off time {delay} ms"
    );
    Ok(())
}

async fn exercise(board: &str, version: &str, ota_var: &str, factory_timeout: u32) -> Result<()> {
    let root = PathBuf::from(env::var_os("VELALAB_TEST_ROOT").context("set VELALAB_TEST_ROOT")?);
    let ota = PathBuf::from(env::var_os(ota_var).with_context(|| format!("set {ota_var}"))?);
    let binaries = Host::at_root(&root)?;
    let temp = tempfile::tempdir()?;
    let host = Host::new(binaries.executable, binaries.qemu, temp.path());
    let config = ConfigUpdate {
        debug_service: Some(DebugService::Enabled),
        development_setup: SetupChange::Set(DevelopmentSetup {
            language: "zh_CN".into(),
        }),
        ..Default::default()
    };
    host.create(board, Some(version), "dimmer", Some(&ota), config)
        .await?;
    let device = host.device("dimmer")?;
    let check = verify(&device, factory_timeout).await;
    if device.status().await?.device.pid.is_some() {
        device.stop(false).await?;
    }
    check
}

#[tokio::test]
#[ignore = "needs the stock p65 OTA, built worker, guest and patched QEMU"]
async fn dimmer_survives_cold_boot() -> Result<()> {
    exercise("p65", "3.100.043", "VELALAB_TEST_OTA", 4800).await
}

#[tokio::test]
#[ignore = "needs the stock q63 OTA, built worker, guest and patched QEMU"]
async fn adaptive_to_fixed_survives_cold_boot() -> Result<()> {
    exercise("q63", "4.101.020", "VELALAB_TEST_Q63_OTA", 0).await
}
