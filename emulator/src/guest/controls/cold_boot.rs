//! Opt-in regression on a brand-new local device. Never opens the user's instances.
use super::{Commit, Key, Setting};
use crate::settings::ScreenTimeout;
use crate::{
    BluetoothState, Button, ConfigUpdate, DebugService, DevelopmentSetup, Device, Host,
    RawHardware, ScreenState, Session, SetupChange, StartOptions,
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

async fn exercise(
    board: &str,
    version: &str,
    ota_var: &str,
    verify: impl AsyncFnOnce(&Device) -> Result<()>,
) -> Result<()> {
    let root = PathBuf::from(env::var_os("VELALAB_TEST_ROOT").context("set VELALAB_TEST_ROOT")?);
    let ota = PathBuf::from(env::var_os(ota_var).with_context(|| format!("set {ota_var}"))?);
    let binaries = Host::at_root(&root)?;
    let mut temp = tempfile::tempdir()?;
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
    // From this point a failed launch may leave a live worker behind.
    // Keep the image and host-side logs until shutdown is confirmed.
    temp.disable_cleanup(true);
    eprintln!("test instance: {}", temp.path().display());
    let check = verify(&device).await;
    if check.is_err() {
        eprintln!("status: {:?}", device.status().await);
        eprintln!("faults: {:?}", device.faults().await);
    }
    if let Some(run) = device.active_run()? {
        device.stop(false).await?;
        // QMP quit confirms the QEMU exit. The supervisor can still be
        // publishing this session's final record in the temporary folder.
        let exit = device.logs_dir(&run.session).join("exit.json");
        timeout(Duration::from_secs(4), async {
            while !exit.try_exists()? {
                sleep(Duration::from_millis(25)).await;
            }
            std::io::Result::Ok(())
        })
        .await
        .context("等待测试实例退出记录超时")??;
    }
    check?;
    temp.close()?;
    Ok(())
}

#[tokio::test]
#[ignore = "needs the stock p65 OTA, built worker, guest and patched QEMU"]
async fn dimmer_survives_cold_boot() -> Result<()> {
    exercise("p65", "3.100.043", "VELALAB_TEST_OTA", async |d| {
        verify(d, 4800).await
    })
    .await
}

#[tokio::test]
#[ignore = "needs the stock q63 OTA, built worker, guest and patched QEMU"]
async fn adaptive_to_fixed_survives_cold_boot() -> Result<()> {
    exercise("q63", "4.101.020", "VELALAB_TEST_Q63_OTA", async |d| {
        verify(d, 0).await
    })
    .await
}

async fn observe_mode(session: &Session, wanted: ScreenState) -> Result<()> {
    timeout(Duration::from_secs(100), async {
        loop {
            let status = session.status().await?;
            ensure!(status.boot_generation == Some(0), "unexpected reset");
            let probe = status.probe.context("missing hardware observation")?;
            if probe.screen_state() == wanted {
                println!("{wanted:?} at {:?}", probe.last_frame);
                return Ok(());
            }
            sleep(Duration::from_millis(200)).await;
        }
    })
    .await
    .with_context(|| format!("no transition to {wanted:?}"))?
}

async fn verify_aod(device: &Device) -> Result<()> {
    let s = start(device, true).await?;
    let settings = s.settings();
    let change = async |mode| -> Result<()> {
        let wanted = Setting::AlwaysOn(mode);
        let result = settings.write(wanted).await?;
        let observed = settings
            .wait_published(&result, Duration::from_secs(35))
            .await?;
        ensure!(observed.matches(wanted), "not published: {observed:?}");
        Ok(())
    };
    change(2).await?;
    s.wake().await?;
    observe_mode(&s, ScreenState::Awake).await?;
    observe_mode(&s, ScreenState::AlwaysOn).await?;
    let first = s.frame().await?;
    ensure!(first.rgb.iter().any(|&x| x > 0), "black always-on face");
    let error = s
        .inspect()
        .await
        .err()
        .context("unexpected interactive tree")?;
    ensure!(format!("{error:#}").contains("息屏表盘"), "{error:#}");
    // Keep sampling for longer than a full minute. Neither a screenshot
    // nor a status or tree query may promote the face to an active page.
    let start = tokio::time::Instant::now();
    while start.elapsed() < Duration::from_secs(65) {
        let probe = s.status().await?.probe.context("missing display")?;
        ensure!(probe.screen_state() == ScreenState::AlwaysOn, "lost AOD");
        sleep(Duration::from_secs(2)).await;
    }
    let next = s.frame().await?;
    ensure!(
        next.rgb.iter().any(|&x| x > 0) && first.rgb != next.rgb,
        "no minute refresh"
    );
    s.wake().await?;
    observe_mode(&s, ScreenState::Awake).await?;
    change(0).await?;
    observe_mode(&s, ScreenState::Off).await?;
    ensure!(s.frame().await?.rgb.iter().all(|&x| x == 0), "stale panel");
    s.wake().await?;
    observe_mode(&s, ScreenState::Awake).await
}

#[tokio::test]
#[ignore = "full OTA, matched host/guest, and a stock dial with automatic AOD"]
async fn stock_aod_minute_and_black_panel() -> Result<()> {
    let target = env::var("VELALAB_TEST_AOD_TARGET")?;
    let (board, version) = target.split_once('@').context("expected board@version")?;
    exercise(board, version, "VELALAB_TEST_OTA", verify_aod).await
}

mod notifications;
