//! Run from the built workspace, with an already paired and idle instance.
//! This does not change its boot options, screen or installed applications.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{env, fs, time::Duration};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tokio::time::{Instant, sleep};
use velalab_emulator::{Device, Host};

fn usage(sys: &mut System, pid: Pid) -> Result<(u64, u64)> {
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_cpu().with_memory(),
    );
    let proc = sys.process(pid).context("QEMU 已退出")?;
    Ok((proc.accumulated_cpu_time(), proc.memory()))
}

async fn status_ms(d: &Device, pid: Pid) -> Result<f64> {
    let start = Instant::now();
    let status = d.status().await?;
    ensure!(
        status.device.pid == Some(pid.as_u32()) && status.probe.is_some(),
        "测量期间实例停止、变化或失去响应"
    );
    Ok(start.elapsed().as_secs_f64() * 1000.)
}

async fn transfer(d: &velalab_emulator::Session, pid: Pid, sys: &mut System) -> Result<Value> {
    let mut data = vec![0; 2 * 1024 * 1024 + 17];
    getrandom::fill(&mut data)?;
    let root = tempfile::tempdir()?;
    let (input, output) = (root.path().join("input"), root.path().join("output"));
    fs::write(&input, &data)?;
    let path = format!("/data/vl-bench-{:08x}", getrandom::u32()?);
    let start = d.guest_info(1).await?;
    let cpu = usage(sys, pid)?.0;
    let t = Instant::now();
    let io = async {
        d.files().put(&input, &path, false).await?;
        let write = t.elapsed();
        d.files().get(&path, &output).await?;
        Ok::<_, anyhow::Error>((write, t.elapsed() - write))
    };
    tokio::pin!(io);
    let mut status = vec![];
    let (put, get) = loop {
        tokio::select! {
            done = &mut io => break done?,
            sample = async {
                sleep(Duration::from_millis(100)).await;
                status_ms(d.device(),pid).await
            } => status.push(sample?),
        }
    };
    let (after, rss) = usage(sys, pid)?;
    let end = d.guest_info(2).await?;
    ensure!(
        end.requests > start.requests && end.uptime_ms > start.uptime_ms,
        "传输期间设备重启"
    );
    ensure!(fs::read(&output)? == data, "回读不一致，保留 {path}");
    d.files().remove(&path).await?;
    Ok(
        json!({"bytes_each_way":data.len(),"put_ms":put.as_millis(),"get_ms":get.as_millis(),
        "cpu_ms":after-cpu, "rss_bytes":rss, "virtual_ms":end.virtual_ms.wrapping_sub(start.virtual_ms),
        "uptime_ms":end.uptime_ms-start.uptime_ms,"concurrent_status_ms":status}),
    )
}

#[tokio::main]
async fn main() -> Result<()> {
    let instance = env::args()
        .nth(1)
        .context("用法 guest_bench 运行中的实例名")?;
    let d = Host::at_root(&env::current_dir()?)?.device(&instance)?;
    let enabled = d.config()?.debug_service == velalab_emulator::DebugService::Enabled;
    let before = d.status().await?;
    let pid = Pid::from_u32(before.device.pid.context("实例未运行")?);
    let mut sys = System::new()?;
    let (cpu, rss) = usage(&mut sys, pid)?;
    let start = Instant::now();
    sleep(Duration::from_secs(10)).await;
    let wall = start.elapsed();
    let (cpu1, rss1) = usage(&mut sys, pid)?;
    let after = d.status().await?;
    ensure!(
        after.session == before.session && after.boot_generation == before.boot_generation,
        "空闲期间设备重启"
    );
    let mut status = vec![];
    for _ in 0..10 {
        status.push(status_ms(&d, pid).await?);
    }
    let mut row = json!({"target":format!("{}@{}",d.identity().board,d.identity().version),
        "session":before.session,"pid":pid.as_u32(),"enabled":enabled,
        "panel":[before.probe.context("未取得屏幕状态")?.panel_visible,after.probe.context("未取得屏幕状态")?.panel_visible],
        "idle":{"wall_ms":wall.as_millis(),"qemu_cpu_ms":cpu1-cpu,"rss_bytes":[rss,rss1],"status_ms":status}});
    let d = d.session()?;
    if enabled {
        let mut echo = vec![];
        for _ in 0..11 {
            let token = getrandom::u32()?;
            let t = Instant::now();
            ensure!(d.guest_info(token).await?.echo == token);
            echo.push(t.elapsed().as_secs_f64() * 1000.);
        }
        row["echo_ms"] = json!(echo);
        row["initial"] = json!(d.diagnostics().await?);
        row["transfer"] = transfer(&d, pid, &mut sys).await?;
        row["after"] = json!(d.diagnostics().await?);
        row["task"] = json!(
            d.tasks()
                .await?
                .entries
                .into_iter()
                .find(|p| p.name == "velalab")
                .context("未找到服务任务")?
        );
    } else {
        let error = d.guest_info(0).await.unwrap_err();
        ensure!(
            velalab_emulator::OperationError::classify(&error).code
                == velalab_emulator::ErrorCode::GuestDisabled,
            "{error:#}"
        );
    }
    println!("{row}");
    Ok(())
}
