//! Lifecycle and evidence retention for one disposable test device.
use super::{Options, check, observe, reboot};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::{fs, path::Path};
use velalab_emulator::{ConfigUpdate, DebugService, DevelopmentSetup, Device, Host, SetupChange};

pub(super) fn passed(row: &Value, options: &Options) -> bool {
    let extra = &row["optional"];
    row["errors"] == json!({})
        && row["completed"] == true
        && row["stopped"] == true
        && (options.rpk.is_none() || extra["application"] == true)
        && (!options.interact || (extra["face_roundtrip"] == true && extra["errors"].is_null()))
}

pub(super) async fn run(
    host: &Host,
    target: &str,
    options: &Options,
    out: &Path,
    row: &mut Value,
) -> Result<()> {
    let (board, version) = target.split_once('@').context("请指定机型和固件版本")?;
    let name = format!("check-{}", uuid::Uuid::new_v4());
    let setup = if options.unpaired {
        SetupChange::Keep
    } else {
        SetupChange::Set(DevelopmentSetup {
            language: "zh_CN".into(),
        })
    };
    host.create(
        board,
        Some(version),
        &name,
        options.ota.as_deref(),
        ConfigUpdate {
            debug_service: Some(DebugService::Enabled),
            development_setup: setup,
            ..Default::default()
        },
    )
    .await?;
    eprintln!("验证 {target}  {name}");
    row["instance"] = json!(name);
    let d = host.device(&name)?;
    row["ota_url"] = json!(d.firmware().url);
    fs::create_dir_all(out)?;

    // From the first start attempt onward always collect diagnostics and
    // stop this instance, even if the previous boot did not return a session.
    let result = check(
        &d,
        out,
        row,
        options.unpaired,
        options.rpk.as_deref(),
        options.interact,
    )
    .await;
    observe(row, "completed", result.map(|_| true));
    probe(&d, row, "faults").await;
    if options.unpaired && row["errors"] == json!({}) {
        let after = match row["faults"]["session"].as_str() {
            Some(previous) => reboot(&d, out, previous).await,
            None => Err(anyhow::anyhow!("缺少运行会话")),
        };
        observe(row, "reboot", after);
        probe(&d, row, "after_faults").await;
    }
    observe(row, "stopped", d.stop(false).await.map(|_| true));
    if options.unpaired && row["errors"] == json!({}) {
        observe(
            row,
            "removed",
            d.update_config(ConfigUpdate {
                debug_service: Some(DebugService::Removed),
                ..Default::default()
            })
            .map(|_| true),
        );
    }
    if passed(row, options) {
        match d.delete() {
            Ok(()) => {
                row.as_object_mut().unwrap().remove("instance");
            }
            Err(error) => row["errors"]["delete"] = json!(format!("{error:#}")),
        }
    }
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

#[test]
fn preserve_failed_interactive_devices_and_optional_diagnostics() {
    let mut options = Options {
        all: false,
        targets: vec![],
        unpaired: false,
        rpk: Some("sample.rpk".into()),
        interact: true,
        ota: None,
    };
    let mut row = json!({
        "errors":{}, "completed":true, "stopped":true,
        "optional":{"application":true, "face_roundtrip":true}
    });
    assert!(passed(&row, &options));
    row["optional"]["errors"]["log"] = json!("busy");
    assert!(!passed(&row, &options));
    options.interact = false;
    assert!(passed(&row, &options));
    row["errors"]["delete"] = json!("busy");
    assert!(!passed(&row, &options));
}
