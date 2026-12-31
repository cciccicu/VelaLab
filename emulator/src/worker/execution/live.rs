//! Only the explicitly selected test creates and powers off a temporary VM.
use super::{Receipt, Target};
use crate::{DebugService, Device, ErrorCode, Host, OperationError, Session, StartOptions};
use anyhow::{Context, Result, ensure};
use std::{fs, path::Path, time::Duration};

async fn generation(session: &Session, expected: &str) -> Result<u64> {
    let status = session.status().await?;
    let probe = status.probe.context("缺少 QMP 状态")?;
    ensure!(probe.qmp == expected, "观测到 {}", probe.qmp);
    status.boot_generation.context("缺少复位代次")
}

async fn change(
    session: &Session,
    generation: u64,
    target: Target,
    expected: Receipt,
) -> Result<()> {
    let receipt = session.set_execution(generation, target).await?;
    eprintln!("{} boot={generation} {target:?}: {receipt:?}", session.id());
    ensure!(receipt == expected, "预期 {expected:?}");
    Ok(())
}

fn expect_error(reply: Result<Receipt>, code: ErrorCode) -> Result<()> {
    let err = reply.err().context("本应拒绝执行状态切换")?;
    ensure!(OperationError::classify(&err).code == code, "{err:#}");
    Ok(())
}

async fn inspect_pause(device: &Device) -> Result<Session> {
    device
        .start(StartOptions {
            wait: true,
            wait_timeout: None,
            debug: false,
        })
        .await?;
    let s = device.session()?;
    let boot = generation(&s, "running").await?;
    let before = fs::read(device.path.join("current.json"))?;
    let run = s.active()?;
    ensure!(run.endpoints.debug.is_none() && run.endpoints.guest.is_none());

    let stale = s.set_execution(boot + 1, Target::Paused).await;
    expect_error(stale, ErrorCode::SessionChanged)?;
    let touch = s.touch_down(s.model().screen.map(|n| n / 2)).await?;
    let held = s.set_execution(boot, Target::Paused).await;
    touch.up().await?;
    expect_error(held, ErrorCode::Busy)?;
    ensure!(generation(&s, "running").await? == boot);

    change(&s, boot, Target::Paused, Receipt::Confirmed).await?;
    change(&s, boot, Target::Paused, Receipt::Unchanged).await?;
    let first = device
        .faults()
        .await?
        .live
        .context("未取得暂停时的 CPU 现场")?;
    ensure!(first.qmp == "paused");
    let frame = s.frame().await?;
    ensure!(device.logs(10)?.running && s.host_resources()?.pid == run.pid);
    tokio::time::sleep(Duration::from_millis(250)).await;
    let second = device
        .faults()
        .await?
        .live
        .context("未取得第二次 CPU 现场")?;
    ensure!(second.qmp == "paused");
    ensure!(serde_json::to_value(&first.registers)? == serde_json::to_value(&second.registers)?);
    eprintln!(
        "pid={} paused pc={:#x}, RGB bytes={}",
        run.pid,
        first.registers.pc,
        frame.rgb.len()
    );
    ensure!(generation(&s, "paused").await? == boot);

    change(&s, boot, Target::Running, Receipt::Confirmed).await?;
    change(&s, boot, Target::Running, Receipt::Unchanged).await?;
    ensure!(generation(&s, "running").await? == boot);
    ensure!(s.active()?.pid == run.pid && fs::read(device.path.join("current.json"))? == before);
    change(&s, boot, Target::Paused, Receipt::Confirmed).await?;
    Ok(s)
}

async fn another_session(device: &Device, previous: &Session) -> Result<()> {
    device
        .start(StartOptions {
            wait: false,
            wait_timeout: None,
            debug: false,
        })
        .await?;
    let s = device.session()?;
    ensure!(s.id() != previous.id());
    let boot = generation(&s, "running").await?;
    let stale = previous.set_execution(boot, Target::Paused).await;
    expect_error(stale, ErrorCode::SessionChanged)?;
    ensure!(generation(&s, "running").await? == boot);
    change(&s, boot, Target::Paused, Receipt::Confirmed).await?;
    ensure!(generation(&s, "paused").await? == boot);
    Ok(())
}

async fn finish_run<T>(device: &Device, result: Result<T>, force: bool) -> Result<T> {
    if device.running()?.is_some() {
        let stopped = device.stop(force).await?;
        let expected = if force { "forced" } else { "quit" };
        ensure!(stopped.stopped && stopped.reason == expected);
        eprintln!("stopped pid={} by {}", stopped.pid, stopped.reason);
    } else {
        ensure!(result.is_err(), "实例在停机前已退出");
    }
    result
}

#[tokio::test]
#[ignore = "build the worker and QEMU first; creates a disposable q66 and tests quit and force stop"]
async fn host_diagnostics_and_both_stop_paths_while_paused() -> Result<()> {
    let home = velalab_paths::home()?;
    fs::create_dir_all(&home)?;
    let mut root = tempfile::Builder::new()
        .prefix(".execution-test-")
        .tempdir_in(&home)?;
    // Keep diagnostics and storage on failure. Never remove a running device.
    root.disable_cleanup(true);
    eprintln!("execution test: {}", root.path().display());
    let mut host = Host::at_root(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())?;
    host.instances = root.path().join("instances");
    host.create("q66", Some("4.100.179"), "sample", None, Default::default())
        .await?;
    let device = host.device("sample")?;
    let config = device.config()?;
    ensure!(config.debug_service == DebugService::Removed);

    let first = inspect_pause(&device).await;
    let previous = finish_run(&device, first, false).await?;
    let second = another_session(&device, &previous).await;
    finish_run(&device, second, true).await?;
    ensure!(device.config()? == config && device.running()?.is_none());
    device.delete()?;
    root.close()?;
    Ok(())
}
