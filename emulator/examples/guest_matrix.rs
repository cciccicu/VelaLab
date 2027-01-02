//! From the built workspace root, run with n66@3.1.32 ... or --all.
//! A supplied --rpk additionally exercises the normal installer on each
//! fresh instance and checks the app with the development boot defaults.
//! Use --unpaired to exercise the service before onboarding, including
//! when a new image has no approved pairing controls yet. Check a second
//! non-debug boot and verify a file persisted across the two sessions.
//! With --interact and the tests/fixtures/quickapp/pulsepad RPK, set a 30-second
//! screen timeout on the disposable device, select and restore
//! a stock watchface, tap the keypad, and restart from the second page.
//! One fresh instance per target. JSON lines on stdout.
//! Keep screenshots locally and keep failed instances for diagnosis.
#[path = "guest_matrix/batch.rs"]
mod batch;
#[path = "guest_matrix/interaction.rs"]
mod interaction;

use anyhow::{Context, Result, ensure};
use clap::Parser;
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    time::Instant,
};
use velalab_emulator::{BluetoothState, Device, Host, LogSource, MODELS, Session, StartOptions};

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
// The caller wakes once, then observes the frame and tree concurrently.
// Its actual contents must still be checked against the expected app.
async fn capture(session: &Session, path: &Path) -> Result<bool> {
    let mut frames = session.subscribe_frames().await?;
    let frame = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        frames.wait_for(|result| match result {
            Ok(f) => f.rgb.iter().any(|&channel| channel != 0),
            Err(_) => true,
        }),
    )
    .await
    .context("十秒内未观察到非黑画面")??;
    fs::write(
        path,
        frame
            .as_ref()
            .map_err(|e| anyhow::anyhow!("{e:#}"))?
            .png()?,
    )?;
    Ok(true)
}

async fn page(
    session: &Session,
    path: &Path,
    row: &mut Value,
    key: &str,
) -> Result<velalab_emulator::WidgetTree> {
    let wake = session.wake().await;
    observe(row, "wake", wake);
    let stable = async {
        tokio::time::timeout(
            std::time::Duration::from_secs(10),
            session.wait_for_widgets(None, None),
        )
        .await
        .context("控件树未稳定")?
    };
    let (tree, frame) = tokio::join!(stable, capture(session, path));
    observe(row, key, frame);
    tree
}

// Registration and a live task come from independent sources. A failed
// scheduler observation must not be reported as an application exit.
fn check_task(apps: &velalab_emulator::QuickApps, package: &str, pid: u32) -> Result<()> {
    if let Some(issue) = ["guest", "tasks", package]
        .iter()
        .find_map(|&key| apps.issues.get(key))
    {
        return Err(issue.clone()).context("无法确认快应用任务状态");
    }
    let row = apps
        .apps
        .iter()
        .find(|app| app.package == package)
        .context("任务检查未返回目标快应用")?;
    ensure!(row.running.is_some(), "快应用任务状态未知");
    ensure!(row.running == Some(true), "快应用任务未持续运行");
    ensure!(
        row.pid == Some(pid),
        "快应用任务号已改变，预期 {pid}，读到 {:?}",
        row.pid
    );
    Ok(())
}

#[test]
fn missing_task_evidence_is_distinct_from_exit() {
    use velalab_emulator::{ErrorCode, QuickApp, QuickApps};
    let package = "org.velalab.example";
    let mut apps = QuickApps {
        apps: vec![QuickApp {
            package: package.into(),
            ..Default::default()
        }],
        issues: Default::default(),
    };
    let check = |apps: &QuickApps| check_task(apps, package, 7);
    assert_eq!(check(&apps).unwrap_err().to_string(), "快应用任务状态未知");
    for source in ["guest", "tasks", package] {
        apps.issues.insert(
            source.into(),
            ErrorCode::Timeout.with_message("sample expired"),
        );
        assert!(format!("{:#}", check(&apps).unwrap_err()).contains("sample expired"));
        apps.issues.clear();
    }
    apps.apps[0].running = Some(false);
    assert_eq!(
        check(&apps).unwrap_err().to_string(),
        "快应用任务未持续运行"
    );
    apps.apps[0].running = Some(true);
    apps.apps[0].pid = Some(8);
    assert!(check(&apps).is_err());
    apps.apps[0].pid = Some(7);
    apps.issues.insert(
        "logs".into(),
        ErrorCode::Timeout.with_message("logs expired"),
    );
    check(&apps).unwrap();
}

// An unsupported launch must not prevent checking the uninstall or the final guest nonce.
async fn application(
    session: &Session,
    rpk: &Path,
    out: &Path,
    row: &mut Value,
    interact: bool,
) -> Result<()> {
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
    // A PID does not say whether a page appeared, the task was listed,
    // or a second launch was ever attempted. Record the actual operation.
    let mut phase = "enable_events";
    let runtime = async {
        row["app_events_requested"] = json!(d.enable_app_events().await?);
        phase = "launch";
        let pid = d.restart_app(package, None).await?;
        row["pid"] = json!(pid);
        phase = "first_page";
        if interact {
            // A framework pairing prompt can stay on the system layer even
            // after the application reports foreground. Never tap through
            // it, take its screenshot for the application, or restart into
            // it just because the scheduled task has already started.
            let start = Instant::now();
            let first = interaction::first_page(session, package, &mut row["input"]).await?;
            row["sample_ms"] = json!(start.elapsed().as_millis());
            row["nodes"] = json!(first.nodes.len());
            row["layer"] = json!(first.layer);
            observe(row, "screen", capture(session, &out.join("app.png")).await);
            let result = interaction::pulsepad(session, &first, &mut row["input"]).await;
            observe(row, "pulsepad", result);
        } else {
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
            let tree = page(session, &out.join("app.png"), row, "screen").await;
            observe(row, "nodes", tree.map(|t| t.nodes.len()));
        }
        phase = "task";
        let apps = d.quickapps(Some(package)).await?;
        row["state"] = json!(apps);
        check_task(&apps, package, pid)?;
        phase = "restart";
        let next = d.restart_app(package, None).await?;
        ensure!(next != pid, "任务号未更换");
        row["restart"] = json!(next);
        phase = "stop";
        ensure!(
            d.stop_app(package).await? == velalab_emulator::StopOutcome::Stopped,
            "应用自行退出"
        );
        Ok(true)
    }
    .await;
    let failed = runtime.is_err();
    observe(row, phase, runtime);
    if failed {
        // A failed diagnostic must not mask the original error or prevent
        // the independent uninstall and final Guest Tools check.
        let saved = async {
            let log = d.read_log(LogSource::Quickapp, 256, false, None).await?;
            fs::write(out.join("app-log.json"), serde_json::to_vec(&log)?)?;
            Ok(true)
        }
        .await;
        observe(row, "failure_log", saved);
    }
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
    interact: bool,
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
    if interact {
        let timeout = interaction::screen_timeout(d, &mut row["timeout_change"]).await;
        observe(row, "screen_timeout", timeout);
    }
    match page(&session, &out.join("screen.png"), row, "screenshot").await {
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
        // Reuse the exact list we report as the baseline. A failed
        // observation does not authorize another query or a change.
        match d.watchfaces().await {
            Ok(faces) => {
                extra["faces"] = json!({
                    "count":faces.len(),
                    "current":faces.iter().find(|f| f.current==Some(true)),
                });
                if interact {
                    let change =
                        interaction::watchfaces(d, &faces, &mut extra["face_change"]).await;
                    observe(extra, "face_roundtrip", change);
                }
            }
            Err(error) => extra["errors"]["faces"] = json!(format!("{error:#}")),
        }
        observe(
            extra,
            "apps",
            d.registered_apps().await.map(|apps| apps.len()),
        );
        if let Some(rpk) = rpk {
            if extra["apps"].is_number() {
                let result = application(&session, rpk, out, &mut extra["app"], interact).await;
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
    /// 临时设备亮屏设为 30 秒，检查 PulsePad 输入、二级页面和原厂表盘切换
    #[arg(long, requires = "rpk")]
    interact: bool,
    /// 本地原厂全量 OTA，用于仅支持本地导入的机型
    #[arg(long, value_name = "文件")]
    ota: Option<PathBuf>,
    #[arg(required_unless_present = "all", value_name = "型号@版本")]
    targets: Vec<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let root = env::current_dir()?;
    let host = Host::at_root(&root)?;
    let mut options = Options::parse();
    if let Some(path) = &options.rpk {
        let app = artifacts::rpk(&artifacts::read_file(path)?)?;
        ensure!(
            !options.interact || app.package == interaction::PACKAGE,
            "交互检查仅适用于 PulsePad"
        );
    }
    if options.all {
        options.targets = MODELS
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
    for (i, target) in options.targets.iter().enumerate() {
        let out = results.join(format!("{i:02}-{target}"));
        let mut row = json!({"target":target, "errors":{}});
        if let Err(error) = batch::run(&host, target, &options, &out, &mut row).await {
            let phase = if row.get("instance").is_some() {
                "prepare"
            } else {
                "create"
            };
            row["errors"][phase] = json!(format!("{error:#}"));
        }
        if !batch::passed(&row, &options) {
            failed += 1;
        }
        println!("{row}");
    }
    ensure!(
        failed == 0,
        "{failed} 个组合有检查未通过，已创建的失败实例保留供诊断"
    );
    Ok(())
}
