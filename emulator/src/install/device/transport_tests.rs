//! A test-only worker on loopback exercises Session::radio framing, not firmware,
//! pairing, HCI or a claim that a real guest accepted any command.
use super::*;
use crate::{Host, MODELS, lifecycle::process_time, protocol, write_json};
use companion::{CanopusInfo, Deployment, Module, ReadbackFailure};
use serde_json::json;
use std::{fs, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    net::TcpListener,
};

fn face() -> Watchface {
    Watchface {
        id: "00123".into(),
        title: Some("示例".into()),
        current: None,
        version_code: None,
    }
}

fn receipt(confirmed: bool, reboot_required: Option<bool>) -> Outcome {
    Outcome::ModuleDeployment {
        deployment: Deployment {
            id: "sample".into(),
            confirmed,
            reboot_required,
            result: match reboot_required {
                Some(true) => companion::ModuleAck::RebootRequired,
                Some(false) => companion::ModuleAck::Completed,
                None => companion::ModuleAck::Queued,
            },
            observed: confirmed.then(|| {
                let enabling = reboot_required == Some(true);
                Module {
                    id: "sample".into(),
                    version: 7,
                    state: if enabling { 5 } else { 9 },
                    state_name: if enabling { "enabled" } else { "active" }.into(),
                    enabled: Some(true),
                    slot: 0,
                    lifecycle_class: 0,
                    activation_error: 0,
                    flags: 0,
                    update_pending: false,
                    has_alternate: false,
                }
            }),
            requested_version: None,
            target_id: None,
        },
    }
}

#[tokio::test]
async fn requests_use_current_session_and_preserve_acknowledgement() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("transport");
    fs::create_dir(&path)?;
    let model = &MODELS[0];
    let instance_id = uuid::Uuid::new_v4();
    write_json(
        &path.join("device.json"),
        &json!({
            "instance_id":instance_id, "board":model.board, "product":model.product, "version":model.versions[0].version,
            "mac":"", "firmware":""
        }),
    )?;
    let device = Host::new("unused", "unused", dir.path()).device("transport")?;
    assert!(device.session().is_err());
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let pid = std::process::id();
    write_json(
        &path.join("current.json"),
        &json!({
            "instance_id":instance_id, "pid":pid, "session":"123-4", "created":process_time(pid)?.unwrap(),
            "endpoints":{"control":0, "service":listener.local_addr()?.port(), "vnc":0}
        }),
    )?;
    let device = device.session()?;
    let resource = path.join("file with space");
    fs::write(&resource, b"worker framing test")?;
    let expected = resource.clone();
    let worker = tokio::spawn(async move {
        for index in 0..17 {
            let mut channel = BufReader::new(listener.accept().await?.0);
            let mut line = String::new();
            channel.read_line(&mut line).await?;
            let (session, req): (String, protocol::Request) = serde_json::from_str(&line)?;
            assert_eq!(session, "123-4");
            let protocol::Request::Radio(op, None) = req else {
                panic!("expected unbound Radio")
            };
            let reply = match (index, op) {
                (0, Operation::Watchfaces) => Ok(Outcome::Watchfaces {
                    watchfaces: vec![face()],
                }),
                (1, Operation::InstallWatchface { path }) if path == expected => {
                    Ok(Outcome::WatchfaceInstalled {
                        installed_watchface: face(),
                    })
                }
                (2, Operation::SetWatchface { id }) if id == "00123" => {
                    Ok(Outcome::WatchfaceSelected {
                        selected_watchface: id,
                    })
                }
                (3, Operation::UninstallWatchface { id }) if id == "00123" => {
                    Ok(Outcome::WatchfaceRemoved {
                        removed_watchface: id,
                    })
                }
                (4, Operation::CanopusInfo) => Ok(Outcome::CanopusInfo {
                    canopus_info: CanopusInfo {
                        target_id: None,
                        framework_revision: 8,
                        safe_mode: true,
                        safe_mode_reason: 3,
                        error_code: -10,
                        module_count: 1,
                        flags: 0,
                        locale_or_scan_summary: 0,
                        request_slots: Some(4),
                        host_window: Some(4),
                        max_l2_payload: None,
                    },
                }),
                (5, Operation::CanopusModules) => Ok(Outcome::CanopusModules {
                    modules: vec![Module {
                        id: "sample".into(),
                        version: 7,
                        state: 14,
                        enabled: None,
                        state_name: "disabled_next_boot".into(),
                        slot: 0,
                        lifecycle_class: 0,
                        activation_error: -20,
                        flags: 2,
                        update_pending: true,
                        has_alternate: false,
                    }],
                }),
                (6, Operation::InstallModule { package }) if package == expected => {
                    let mut response = receipt(false, Some(true));
                    if let Outcome::ModuleDeployment { deployment } = &mut response {
                        deployment.requested_version = Some(7);
                        deployment.target_id = Some("board-1.2.3".into());
                    }
                    Ok(response)
                }
                (7, Operation::SetModuleEnabled { id, enabled: true }) if id == "sample" => {
                    Ok(receipt(true, Some(true)))
                }
                (8, Operation::SetModuleEnabled { id, enabled: false }) if id == "sample" => {
                    Ok(receipt(false, None))
                }
                (9, Operation::ActivateModule { id }) if id == "sample" => {
                    Ok(receipt(true, Some(false)))
                }
                (10, Operation::RemoveModule { id }) if id == "sample" => {
                    Ok(receipt(false, Some(true)))
                }
                (11, Operation::CanopusInfo) => Err(json!({
                    "code":"device_operation_failed","message":"test: CPC2 unsupported"
                })),
                (
                    12,
                    Operation::DeployApp {
                        rpk,
                        package,
                        version_code: 7,
                    },
                ) if rpk == expected && package == "demo.app" => Ok(Outcome::AppReadback {
                    installed_package: package.clone(),
                    observed_app: Some(crate::App {
                        package,
                        version: 6,
                        name: "old".into(),
                    }),
                }),
                (13, Operation::SetModuleEnabled { id, enabled: true }) if id == "sample" => {
                    Ok(Outcome::ReadbackFailed {
                        readback_failed: ReadbackFailure {
                            id,
                            reboot_required: Some(true),
                            reason: "test: query interrupted".into(),
                        },
                    })
                }
                (14, Operation::SetWatchface { id })
                | (16, Operation::UninstallWatchface { id })
                    if id == "00123" =>
                {
                    Ok(Outcome::ReadbackFailed {
                        readback_failed: ReadbackFailure {
                            id,
                            reboot_required: None,
                            reason: "test: current unknown".into(),
                        },
                    })
                }
                (15, Operation::DeployApp { .. }) => Ok(Outcome::AppReadback {
                    installed_package: "other.app".into(),
                    observed_app: None,
                }),
                unexpected => panic!("unexpected operation {unexpected:?}"),
            };
            protocol::send(&mut channel, reply).await?;
        }
        Ok::<_, anyhow::Error>(())
    });

    tokio::time::timeout(Duration::from_secs(10), async {
        assert_eq!(device.watchfaces().await?[0].current, None);
        assert_eq!(
            device.install_watchface(&resource, "00123").await?.id,
            "00123"
        );
        device.set_watchface("00123").await?;
        device.uninstall_watchface("00123").await?;
        let info = device.canopus_info().await?;
        assert!(info.target_id.is_none() && info.safe_mode);
        assert_eq!(info.error_code, -10);
        let modules = device.canopus_modules().await?;
        assert_eq!(modules[0].enabled, None);
        assert!(modules[0].update_pending && modules[0].activation_error == -20);
        let install = device.install_module(&resource, "sample").await?;
        assert!(!install.confirmed && install.reboot_required == Some(true));
        assert!(device.set_module_enabled("sample", true).await?.confirmed);
        assert!(
            device
                .set_module_enabled("sample", false)
                .await?
                .reboot_required
                .is_none()
        );
        assert!(device.activate_module("sample").await?.confirmed);
        assert!(!device.remove_module("sample").await?.confirmed);
        let err = device.canopus_info().await.unwrap_err();
        assert!(format!("{err:#}").contains("CPC2 unsupported"));
        assert!(err.downcast_ref::<ReadbackFailure>().is_none());
        let old = device
            .install_app_and_read_back(&resource, "demo.app", 7)
            .await?
            .unwrap();
        assert_eq!(old.version, 6);
        let err = device.set_module_enabled("sample", true).await.unwrap_err();
        let Some(crate::install::FailureReceipt::Readback(partial)) = &err.receipt else {
            panic!("missing readback receipt")
        };
        assert_eq!(partial.id, "sample");
        assert_eq!(partial.reboot_required, Some(true));
        assert!(format!("{err:#}").contains("test: query interrupted"));
        let err = device.set_watchface("00123").await.unwrap_err();
        let Some(crate::install::FailureReceipt::Readback(partial)) = &err.receipt else {
            panic!("missing readback receipt")
        };
        assert_eq!(partial.id, "00123");
        assert_eq!(partial.reboot_required, None);
        assert!(
            device
                .install_app_and_read_back(&resource, "demo.app", 7)
                .await
                .is_err()
        );
        let err = device.uninstall_watchface("00123").await.unwrap_err();
        let Some(crate::install::FailureReceipt::Readback(partial)) = &err.receipt else {
            panic!("missing readback receipt")
        };
        assert_eq!(partial.id, "00123");
        assert_eq!(err.cause.code, crate::ErrorCode::ReadbackFailed);
        worker.await??;
        Ok::<_, anyhow::Error>(())
    })
    .await??;
    Ok(())
}
