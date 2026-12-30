//! From the built workspace root, run with n66@3.1.32 ... or --all.
//! A supplied --rpk additionally exercises the normal installer on each
//! fresh instance and checks the app with the development boot defaults.
//! Use --unpaired to exercise the service before onboarding, including
//! when a new image has no approved pairing controls yet. Check a second
//! non-debug boot and verify a file persisted across the two sessions.
//! One fresh instance per target. JSON lines on stdout.
//! Keep screenshots locally and keep failed instances for diagnosis.
use anyhow::{Context, Result, ensure};
use clap::Parser;
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    time::Instant,
};
use velalab_emulator::{
    BluetoothState, ConfigUpdate, DebugService, DevelopmentSetup, Device, Host, LogSource, MODELS,
    Session, SetupChange, StartOptions,
};

async fn transfer(d: &Session, out: &Path) -> Result<usize> {
    let mut payload = vec![0; 32785];
    getrandom::fill(&mut payload)?;
    let input = out.join("input");
    let output = out.join("output");
    fs::write(&input, &payload)?;
    let dir = "/data/vlcheck";
    let path = "/data/vlcheck/中文 1.bin";
    let dest = "/data/vlcheck/result";
    d.files().mkdir(dir).await?;
    d.files().put(&input, path, false).await?;
    ensure!(d.files().stat(path).await?.size == payload.len() as u64);
    ensure!(
        d.files()
            .list(dir)
            .await?
            .iter()
            .any(|e| e.name == "中文 1.bin")
    );
    d.files().rename(path, dest).await?;
    d.files().get(dest, &output).await?;
    ensure!(fs::read(output)? == payload, "文件读回不一致");
    d.files().remove(dest).await?;
    d.files().remove(dir).await?;
    Ok(payload.len())
}

// Exercise the ordinary boot independently of the first session. Do not
// restart a failed guest or lose the first run's fault evidence.
async fn reboot(d: &Device, out: &Path, previous: &str) -> Result<Value> {
    let input = out.join("input");
    let output = out.join("after-reboot");
    let file = "/data/vlcheck-reboot";
    d.session()?.files().put(&input, file, false).await?;
    let started = d
        .restart(
            false,
            StartOptions {
                wait: true,
                wait_timeout: None,
                debug: false,
            },
        )
        .await?;
    let status = started.status;
    let session = status.session.context("未找到第二次运行会话")?;
    ensure!(session != previous, "运行会话未更换");
    ensure!(
        status.debug.is_none() && status.time_sent.is_none(),
        "调试或校时意外开启"
    );
    let nonce = getrandom::u32()?;
    let d = d.session()?;
    let info = d.guest_info(nonce).await?;
    ensure!(info.echo == nonce, "重启后响应不匹配");
    d.files().get(file, &output).await?;
    ensure!(fs::read(output)? == fs::read(input)?, "重启后文件不一致");
    d.files().remove(file).await?;
    Ok(json!({"session": session, "info": info}))
}

// Report failures separately. An absent feature must not hide a live service.
fn observe<T: Serialize>(row: &mut Value, key: &str, result: Result<T>) {
    match result {
        Ok(v) => row[key] = json!(v),
        Err(e) => row["errors"][key] = json!(format!("{e:#}")),
    }
}

// A sleeping panel can have a complete widget tree and a black frame.
// Wake at most once and wait for a non-black frame on this subscription.
// Its actual contents must still be checked against the expected app.
async fn capture(session: &Session, path: &Path) -> Result<bool> {
    session.wake().await?;
    let mut frames = session.subscribe_frames().await?;
    let frame = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        frames.wait_for(|result| match result {
            Ok(f) => f.rgb.iter().any(|&channel| channel != 0),
            Err(_) => true,
        }),
    )
    .await
    .context("三秒内未观察到非黑画面")??;
    fs::write(
        path,
        frame
            .as_ref()
            .map_err(|e| anyhow::anyhow!("{e:#}"))?
            .png()?,
    )?;
    Ok(true)
}

// These checks deliberately use only public Rust APIs. An unsupported app
// launch must not prevent checking the uninstall or the final guest nonce.
async fn application(session: &Session, rpk: &Path, out: &Path, row: &mut Value) -> Result<()> {
    let d = session;
    let installed = d
        .install_resource(velalab_emulator::install::ResourceKind::QuickApp, rpk, true)
        .await?;
    use velalab_emulator::install::{InstallDetails, InstallStatus};
    ensure!(
        installed.status != InstallStatus::Accepted,
        "未确认安装版本"
    );
    let InstallDetails::QuickApp {
        observed: Some(app),
        ..
    } = installed.details
    else {
        anyhow::bail!("设备未确认安装的快应用");
    };
    let package = &app.package;
    row["package"] = json!(package);
    row["install"] = json!(installed.verification);
    let same = d
        .install_resource(velalab_emulator::install::ResourceKind::QuickApp, rpk, true)
        .await?;
    ensure!(
        same.status == InstallStatus::Skipped,
        "相同包发生了重复写入"
    );
    row["skipped"] = json!(same.verification);
    observe(row, "data", d.app_data(package).await);
    let runtime = async {
        row["app_events_requested"] = json!(d.enable_app_events().await?);
        let pid = d.restart_app(package, None).await?;
        row["pid"] = json!(pid);
        // A PID precedes presentation. Account for slow TCG targets in
        // guest time, with a separate wall-clock bound on the observation.
        let first = d.guest_info(pid).await?;
        let start = Instant::now();
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            let sample = d.guest_info(pid).await?;
            ensure!(
                sample.service_start_ms == first.service_start_ms,
                "观察页面时固件已复位"
            );
            if sample.uptime_ms >= first.uptime_ms + 1500 {
                break;
            }
            ensure!(
                start.elapsed().as_secs() < 20,
                "等待页面时固件时钟未充分推进"
            );
        }
        row["sample_ms"] = json!(start.elapsed().as_millis());
        observe(row, "screen", capture(session, &out.join("app.png")).await);
        observe(row, "nodes", session.inspect().await.map(|t| t.nodes.len()));
        let apps = d.quickapps(Some(package)).await?;
        row["state"] = json!(apps);
        ensure!(
            apps.apps
                .iter()
                .any(|a| a.package == *package && a.pid == Some(pid)),
            "快应用任务未持续运行"
        );
        let next = d.restart_app(package, None).await?;
        ensure!(next != pid, "任务号未更换");
        row["restart"] = json!(next);
        ensure!(
            d.stop_app(package).await? == velalab_emulator::StopOutcome::Stopped,
            "应用自行退出"
        );
        Ok(true)
    }
    .await;
    if runtime.is_err()
        && let Ok(log) = d.read_log(LogSource::Quickapp, 256, false, None).await
    {
        fs::write(out.join("app-log.json"), serde_json::to_vec(&log)?)?;
    }
    let phase = if row["pid"].is_null() {
        "launch"
    } else if row["restart"].is_null() {
        "restart"
    } else {
        "stop"
    };
    observe(row, phase, runtime);
    d.uninstall_app(package).await?;
    ensure!(
        !d.registered_apps()
            .await?
            .iter()
            .any(|app| app.package == *package),
        "卸载后应用仍在列表"
    );
    row["uninstalled"] = json!(true);
    ensure!(
        row["errors"].is_null(),
        "快应用运行检查失败，详见 app.errors"
    );
    Ok(())
}

async fn check(
    d: &Device,
    out: &Path,
    row: &mut Value,
    unpaired: bool,
    rpk: Option<&Path>,
) -> Result<()> {
    let t = Instant::now();
    let boot = d
        .start(StartOptions {
            wait: true,
            wait_timeout: None,
            debug: true,
        })
        .await;
    row["boot_ms"] = json!(t.elapsed().as_millis());
    if let Ok(started) = &boot {
        row["preferences"] = json!(started.guest_preferences);
        if let Some(sent) = &started.status.time_sent {
            let sent = chrono::DateTime::parse_from_rfc3339(sent)?;
            row["observed_after_ms"] =
                json!(chrono::Utc::now().timestamp_millis() - sent.timestamp_millis());
        }
    }
    if unpaired {
        observe(
            row,
            "unpaired",
            boot.and_then(|s| {
                ensure!(
                    s.status.time_sent.is_none() && s.guest_preferences.is_none(),
                    "意外完成开发初始化"
                );
                Ok(true)
            }),
        );
    } else {
        observe(
            row,
            "setup",
            boot.and_then(|s| s.status.time_sent.context("未完成校时")),
        );
    }
    let session = d.session()?;
    let d = &session;
    let nonce = getrandom::u32()?;
    let t = Instant::now();
    let info = d.guest_info(nonce).await?;
    ensure!(
        info.echo == nonce && info.target == row["target"],
        "响应不匹配"
    );
    row["roundtrip_ms"] = json!(t.elapsed().as_millis());
    row["info"] = json!(info);
    observe(row, "diag", d.diagnostics().await);
    observe(
        row,
        "task",
        d.tasks().await.and_then(|r| {
            r.entries
                .into_iter()
                .find(|p| p.name == "velalab")
                .context("未找到服务任务")
        }),
    );
    observe(row, "storage", d.storage("/data").await);
    observe(row, "bytes", transfer(d, out).await);
    let cmd = format!("echo {nonce}");
    observe(
        row,
        "nsh",
        d.shell(&cmd).await.and_then(|data| {
            ensure!(
                std::str::from_utf8(&data)?.trim() == nonce.to_string(),
                "NSH 回显不匹配"
            );
            Ok(nonce)
        }),
    );
    // Check the live local clock separately from the stored offset.
    observe(
        row,
        "clock",
        d.shell("timedatectl")
            .await
            .and_then(|b| String::from_utf8(b).context("时区读回编码无效")),
    );
    // 'date' also exists on editions that omit timedatectl. Keep the
    // latter's raw diagnostic instead of treating an NSH reply as success.
    observe(
        row,
        "local_date",
        d.shell("date")
            .await
            .and_then(|b| String::from_utf8(b).context("本地时间编码无效")),
    );
    observe(row, "settled", d.diagnostics().await.map(|s| json!({
        "host_ms":s.host_time_ms, "rtc_ms":s.info.realtime_ms, "virtual_ms":s.info.virtual_ms,
        "locale":s.preferences.locale, "tutorial":s.preferences.tutorial, "setup_errno":s.preferences.setup_errno,
        "time_zone":s.preferences.time_zone, "time_zone_offset":s.preferences.time_zone_offset,
    })));
    observe(
        row,
        "screenshot",
        capture(&session, &out.join("screen.png")).await,
    );
    match session.inspect().await {
        Ok(tree) => {
            row["layer"] = json!(tree.layer);
            row["nodes"] = json!(tree.nodes.len());
            row["clickable"] = json!(
                tree.nodes
                    .iter()
                    .filter(|n| n
                        .properties
                        .contains(&velalab_emulator::WidgetProperty::Clickable))
                    .count()
            );
        }
        Err(e) => row["errors"]["nodes"] = json!(format!("{e:#}")),
    }
    // Some firmware editions disable INFO logging or a paired service.
    // Record the capability separately from the native round trip.
    let extra = &mut row["optional"];
    observe(
        extra,
        "log",
        d.read_log(LogSource::System, 20, false, None)
            .await
            .map(|l| json!({"path":l.path, "lines": l.entries.len()})),
    );
    // The combined boot wait can fail after the companion connected.
    // Probe the current link without retrying setup or connecting it.
    let paired = if unpaired {
        extra["skipped"] = json!("未配对模式，跳过蓝牙查询");
        false
    } else {
        let link = d.status().await.map(|s| s.bluetooth);
        let connected = matches!(link, Ok(Some(BluetoothState::Connected)));
        observe(extra, "bluetooth", link);
        if !connected {
            extra["skipped"] = json!("未确认内置伴侣已连接，跳过蓝牙查询");
        }
        connected
    };
    if paired {
        observe(
            extra,
            "faces",
            d.watchfaces().await.map(|faces| {
                json!({
                    "count":faces.len(),
                    "current":faces.iter().find(|f| f.current==Some(true)),
                })
            }),
        );
        observe(
            extra,
            "apps",
            d.registered_apps().await.map(|apps| apps.len()),
        );
        if let Some(rpk) = rpk {
            if extra["apps"].is_number() {
                let result = application(&session, rpk, out, &mut extra["app"]).await;
                extra["application"] = json!(result.is_ok());
                if let Err(e) = result {
                    extra["errors"]["application"] = json!(format!("{e:#}"));
                }
            } else {
                extra["skipped"] = json!("应用清单查询失败，跳过快应用测试");
            }
        }
    }
    let last = d.guest_info(!nonce).await?;
    ensure!(
        last.echo == !nonce
            && last.requests > info.requests
            && last.uptime_ms > info.uptime_ms
            && last.service_start_ms == info.service_start_ms,
        "复核时固件任务已更换或时钟没有递增"
    );
    row["last"] = json!(last);
    Ok(())
}

#[derive(Parser)]
struct Options {
    #[arg(long, conflicts_with = "targets")]
    all: bool,
    /// 保留首次配对界面，验证服务、非调试重启和文件持久化
    #[arg(long, conflicts_with = "rpk")]
    unpaired: bool,
    /// 部署、重启并卸载这个测试用快应用
    #[arg(long)]
    rpk: Option<PathBuf>,
    #[arg(required_unless_present = "all", value_name = "型号@版本")]
    targets: Vec<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let root = env::current_dir()?;
    let host = Host::at_root(&root)?;
    let Options {
        all,
        mut targets,
        unpaired,
        rpk,
    } = Options::parse();
    if let Some(path) = &rpk {
        artifacts::rpk(&artifacts::read_file(path)?)?;
    }
    if all {
        targets = MODELS
            .iter()
            .flat_map(|m| {
                m.versions
                    .iter()
                    .map(|f| format!("{}@{}", m.board, f.version))
            })
            .collect();
    }
    let results = root
        .join(".local/guest-check")
        .join(uuid::Uuid::new_v4().to_string());
    eprintln!("本地截图目录 {}", results.display());
    let mut failed = 0;
    for (i, target) in targets.into_iter().enumerate() {
        let (board, version) = target.split_once('@').context("请指定机型和固件版本")?;
        let name = format!("check-{}", uuid::Uuid::new_v4());
        if let Err(e) = host
            .create(
                board,
                Some(version),
                &name,
                None,
                ConfigUpdate {
                    debug_service: Some(DebugService::Enabled),
                    development_setup: if unpaired {
                        SetupChange::Keep
                    } else {
                        SetupChange::Set(DevelopmentSetup {
                            language: "zh_CN".into(),
                        })
                    },
                    ..Default::default()
                },
            )
            .await
        {
            failed += 1;
            println!(
                "{}",
                json!({"target":target, "errors":{"create":format!("{e:#}")}})
            );
            continue;
        }
        let d = host.device(&name)?;
        let out = results.join(format!("{i:02}-{target}"));
        fs::create_dir_all(&out)?;
        eprintln!("验证 {target}  {name}");
        let mut row = json!({"target":target,"errors":{}});
        let result = check(&d, &out, &mut row, unpaired, rpk.as_deref()).await;
        observe(&mut row, "completed", result.map(|_| true));
        probe(&d, &mut row, "faults").await;
        if unpaired && row["errors"] == json!({}) {
            let previous = row["faults"]["session"].as_str().context("缺少运行会话")?;
            let after = reboot(&d, &out, previous).await;
            observe(&mut row, "reboot", after);
            probe(&d, &mut row, "after_faults").await;
        }
        observe(&mut row, "stopped", d.stop(false).await.map(|_| true));
        if unpaired && row["errors"] == json!({}) {
            observe(
                &mut row,
                "removed",
                d.update_config(ConfigUpdate {
                    debug_service: Some(DebugService::Removed),
                    ..Default::default()
                })
                .map(|_| true),
            );
        }
        let app_ok = rpk.is_none() || row["optional"]["application"] == true;
        if row["errors"] == json!({}) && app_ok {
            d.delete()?;
        } else {
            failed += 1;
            row["instance"] = json!(name);
        }
        println!("{row}");
    }
    ensure!(
        failed == 0,
        "{failed} 个组合有检查未通过，已创建的失败实例保留供诊断"
    );
    Ok(())
}

// Probe even on failed starts or a stalled guest, before shutdown.
async fn probe(d: &Device, row: &mut Value, key: &str) {
    let evidence = d.faults().await;
    if let Ok(report) = &evidence {
        if !report.uart.is_empty() {
            row["errors"]["uart"] = json!("串口存在异常记录");
        }
        if report.last_reset.is_some() {
            row["errors"]["reset"] = json!("运行中出现非预期复位");
        }
        if report.live.is_none() {
            row["errors"]["cpu"] = json!(
                report
                    .live_error
                    .as_ref()
                    .map_or("已停止", |error| error.message.as_str())
            );
        }
    }
    observe(row, key, evidence);
}
