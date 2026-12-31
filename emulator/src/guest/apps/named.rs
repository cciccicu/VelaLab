//! The UI owns page identifiers. The host can supply only a package, and
//! confirms the resulting task transition independently through procfs.
use super::{Client, ErrorCode, Instant, Op, Session, StopOutcome, pid_for};
use anyhow::{Result, ensure};
use std::time::Duration;
use tokio::time::sleep;

fn page_reply(value: u32, data: &[u8]) -> Result<bool> {
    ensure!(
        value <= 1 && data.is_empty(),
        super::super::protocol("原厂应用服务响应无效")
    );
    Ok(value == 1)
}

async fn page(client: &mut Client, op: Op, package: &str) -> Result<bool> {
    let response = client.exchange(op, 0, package.as_bytes()).await?;
    page_reply(response.arg, &response.data)
}

pub(super) async fn stop(
    session: &Session,
    mut client: Client,
    package: &str,
    pid: u32,
) -> Result<StopOutcome> {
    // A newly created task may not yet be attached to the page stack.
    // Observe until it is addressable. Never repeat a submitted exit.
    let deadline = Instant::now() + Duration::from_secs(15);
    let boot = client.boot.clone();
    let mut sent = false;
    loop {
        if pid_for(&client.task_names(&[pid]).await?, package)?.is_none() {
            ensure!(
                client.app_pid(package).await?.is_none(),
                "快应用任务已更换，退出操作中止"
            );
            return Ok(StopOutcome::Stopped);
        }
        if !sent && page(&mut client, Op::AppPage, package).await? {
            // Check that the exact same task is still the only candidate.
            let Some(current) = client.app_pid(package).await? else {
                return Ok(StopOutcome::Stopped);
            };
            ensure!(current == pid, "快应用任务已更换，退出操作中止");
            let found = page(&mut client, Op::AppExit, package).await?;
            if !found {
                ensure!(
                    client.app_pid(package).await?.is_none(),
                    "原厂应用服务已找不到 {package} 的页面，未发送退出请求"
                );
                return Ok(StopOutcome::Stopped);
            }
            sent = true;
        }
        drop(client);
        ensure!(
            Instant::now() < deadline,
            ErrorCode::Timeout.with_message(if sent {
                format!("已请求原厂应用服务正常退出，{package} 的任务 {pid} 仍在运行")
            } else {
                format!("任务 {pid} 存在但尚未找到 {package} 的页面，未请求退出")
            })
        );
        sleep(Duration::from_millis(100)).await;
        client = session.guest_until(deadline).await?;
        ensure!(client.boot == boot, crate::OperationError::changed());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_accept_malformed_exit_evidence() -> Result<()> {
        assert!(!page_reply(0, &[])?);
        assert!(page_reply(1, &[])?);
        assert!(page_reply(1, &[0]).is_err());
        assert!(page_reply(u32::MAX, &[]).is_err());
        Ok(())
    }
}

#[cfg(test)]
mod stock {
    use super::*;
    use crate::{
        Host,
        settings::{ScreenTimeout, Setting},
    };
    use anyhow::Context;
    use tokio::time::timeout;

    const APP: &str = "org.velalab.backguard";

    async fn wait(s: &Session, text: &str) -> Result<crate::WidgetTree> {
        timeout(
            Duration::from_secs(20),
            s.wait_for_widgets(Some(text), None),
        )
        .await
        .with_context(|| format!("测试页面没有显示 {text}"))?
    }

    /// Use a disposable paired debug instance with the fixture installed.
    /// The test changes its screen timeout and leaves the fixture stopped.
    #[tokio::test]
    #[ignore = "requires a running VELALAB_TEST_DEVICE with the BackGuard fixture"]
    async fn stock_named_exit_with_intercepted_back() -> Result<()> {
        let host = Host::new("", "", velalab_paths::instances()?);
        let device = host.device(&std::env::var("VELALAB_TEST_DEVICE")?)?;
        ensure!(!matches!(
            device.guest_profile()?.app_exit,
            super::super::AppExit::Foreground
        ));
        let session = device.session()?;
        let settings = session.settings();
        let timeout_setting = Setting::ScreenTimeout(ScreenTimeout::Milliseconds(30_000));
        let write = settings.write(timeout_setting).await?;
        let observed = settings
            .wait_published(&write, Duration::from_secs(35))
            .await?;
        ensure!(observed.matches(timeout_setting));
        let pid = session.restart_app(APP, None).await?;
        let first = wait(&session, "BackGuard").await?;
        let label = first
            .nodes
            .iter()
            .find(|n| n.text.as_deref() == Some("Stats"))
            .context("测试首页缺少 Stats")?;
        let [x, y, r, b] = label.bounds;
        session
            .tap([x.midpoint(r).try_into()?, y.midpoint(b).try_into()?], 90)
            .await?;
        wait(&session, "Keys entered").await?;
        let [w, h] = first.screen;
        session
            .swipe([w / 32, h / 2], [w - w / 32 - 1, h / 2], 330)
            .await?;
        wait(&session, "Blocked").await?;

        let mut client = session.guest().await?;
        assert_eq!(client.app_pid(APP).await?, Some(pid));
        assert!(page(&mut client, Op::AppPage, APP).await?);
        // A miss must not be interpreted as "close whatever is in front".
        assert!(!page(&mut client, Op::AppExit, "org.velalab.nonexistent").await?);
        drop(client);
        wait(&session, "Blocked").await?;
        let new = session.restart_app(APP, None).await?;
        assert_ne!(pid, new);
        wait(&session, "BackGuard").await?;
        assert_eq!(session.stop_app(APP).await?, StopOutcome::Stopped);
        assert_eq!(session.stop_app(APP).await?, StopOutcome::AlreadyStopped);
        assert_eq!(session.guest().await?.app_pid(APP).await?, None);
        eprintln!("Blocked, {pid} -> {new} -> stopped");
        Ok(())
    }

    /// Reset a disposable debug instance from QMP between the two halves
    /// of a restart. The running QEMU session deliberately stays the same.
    #[tokio::test]
    #[ignore = "resets the selected paired VELALAB_TEST_DEVICE with BackGuard installed"]
    async fn restart_rejects_previous_firmware_boot() -> Result<()> {
        use crate::{ErrorCode, OperationError, protocol, qmp};
        use serde_json::json;

        fn rejected<T>(result: Result<T>) -> Result<()> {
            let error = result.err().context("过期请求意外成功")?;
            ensure!(
                OperationError::classify(&error).code == ErrorCode::SessionChanged,
                "{error:#}"
            );
            Ok(())
        }

        let host = Host::new("", "", velalab_paths::instances()?);
        let device = host.device(&std::env::var("VELALAB_TEST_DEVICE")?)?;
        let session = device.session()?;
        let old = session.clone().bind_sequence().await?;
        let original = old.sequence_generation.unwrap();
        let first = session.restart_app(APP, None).await?;
        wait(&session, "BackGuard").await?;
        ensure!(old.stop_app(APP).await? == StopOutcome::Stopped);

        let run = session.active()?;
        timeout(Duration::from_secs(5), async {
            let mut monitor = qmp::Socket::open(run.endpoints.control).await?;
            monitor.execute("system_reset", json!({})).await
        })
        .await??;
        let generation = timeout(Duration::from_secs(15), async {
            loop {
                let current = protocol::boot_generation(&run).await?;
                if current != original {
                    return anyhow::Ok(current);
                }
                sleep(Duration::from_millis(50)).await;
            }
        })
        .await??;
        ensure!(generation == original + 1);
        // Reject before waiting for this new boot to become ready.
        rejected(timeout(Duration::from_secs(5), old.launch_in(APP, None)).await?)?;
        timeout(device.boot_wait_limit(true), protocol::wait_boot(&run)).await??;
        ensure!(device.session()?.id() == old.id());
        rejected(old.wake().await)?;
        rejected(old.launch_in(APP, None).await)?;
        let error = old.restart_app(APP, None).await.unwrap_err();
        ensure!(error.completed.is_empty() && error.cause.code == ErrorCode::SessionChanged);
        ensure!(session.guest().await?.app_pid(APP).await?.is_none());

        let next = session.restart_app(APP, None).await?;
        wait(&session, "BackGuard").await?;
        ensure!(session.stop_app(APP).await? == StopOutcome::Stopped);
        eprintln!("boot={original} pid={first} -> boot={generation} pid={next}");
        Ok(())
    }
}
