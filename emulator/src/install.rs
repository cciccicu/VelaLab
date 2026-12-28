//! Install existing artifacts on one or more devices. Building and launching are separate.
mod device;
use crate::{Device, Host};
use anyhow::{Context, Result, bail, ensure};
use artifacts::{Contents, Inspection, RpkInfo, inspect_bytes};
pub use companion::{ModuleFailure, ReadbackFailure};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Serialize)]
pub struct DeviceResult {
    pub instance: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Batch {
    pub artifact: Inspection,
    pub devices: Vec<DeviceResult>,
    pub failed: usize,
}

/// Preserve known facts on an unsuccessful post-ACK query. Do not infer an
/// acceptance or rejection from a timeout, or parse human-readable errors.
pub fn unconfirmed(error: &anyhow::Error) -> Option<Value> {
    if let Some(failure) = error.downcast_ref::<ModuleFailure>() {
        let mut value = json!(failure);
        value["accepted"] = json!(false);
        value["confirmed"] = json!(false);
        value["reboot_required"] = Value::Null;
        return Some(value);
    }
    let receipt = error.downcast_ref::<ReadbackFailure>()?;
    Some(json!({"id":receipt.id, "accepted":true, "confirmed":false,
        "reboot_required":receipt.reboot_required}))
}

pub fn module_receipt(deployment: crate::Deployment) -> Value {
    let mut value = json!(deployment);
    value["accepted"] = json!(true);
    value
}

pub fn watchface_receipt(face: crate::Watchface) -> Value {
    // The worker rejects mismatches. ID-only readback is useful but cannot
    // distinguish an old install of the same face from the new version.
    json!({"accepted":true, "confirmed":face.version_code.is_some(), "watchface":face})
}

fn app_receipt(info: &RpkInfo, installed: Option<crate::App>) -> Value {
    let confirmed = installed
        .as_ref()
        .is_some_and(|app| app.package == info.package && app.version == info.version_code);
    json!({"accepted":true, "confirmed":confirmed, "app":installed})
}

// A new build may replace the original path while the first device is online.
// Every worker in a batch receives exactly the bytes inspected at its start.
fn snapshot(path: &Path) -> Result<(Inspection, tempfile::TempDir, PathBuf)> {
    let path =
        dunce::canonicalize(path).with_context(|| format!("找不到部署产物 {}", path.display()))?;
    let data = artifacts::read_file(&path)?;
    let artifact = inspect_bytes(path, &data, None)?;
    let storage = tempfile::tempdir().context("无法创建部署暂存目录")?;
    let file = storage
        .path()
        .join(artifact.path.file_name().context("产物缺少文件名")?);
    fs::write(&file, data).context("无法暂存待部署的产物")?;
    Ok((artifact, storage, file))
}

async fn deploy_one(device: Device, contents: &Contents, path: &Path) -> Result<Value> {
    match contents {
        Contents::QuickApp(info) => {
            let installed = device
                .install_app_and_read_back(path, &info.package, info.version_code)
                .await?;
            Ok(app_receipt(info, installed))
        }
        Contents::Watchface(expected) => {
            let face = device.install_watchface(path).await?;
            ensure!(
                face.id == expected.id
                    && face
                        .version_code
                        .is_none_or(|v| Some(v) == expected.version_code.map(u64::from)),
                "读回表盘的 ID 或版本与部署产物不一致"
            );
            Ok(watchface_receipt(face))
        }
        Contents::Canopus(expected) => {
            let result = device.install_module(path).await?;
            result.validate_package(expected)?;
            Ok(module_receipt(result))
        }
    }
}

/// One outcome per distinct instance, in caller order. A failed or unpaired
/// device does not prevent an independent device from receiving the package.
pub async fn deploy(host: &Host, path: &Path, instances: &[String]) -> Result<Batch> {
    let mut seen = HashSet::new();
    ensure!(!instances.is_empty(), "必须指定至少一台设备");
    for name in instances {
        if !seen.insert(name) {
            bail!("重复的部署目标 {name}");
        }
    }
    let path = path.to_owned();
    let (artifact, _storage, file) = tokio::task::spawn_blocking(move || snapshot(&path)).await??;
    let mut devices = Vec::new();
    let mut failed = 0;
    for name in instances {
        let outcome =
            async { deploy_one(host.device(name)?, &artifact.contents, &file).await }.await;
        let (result, error, message) = match outcome {
            Ok(result) => (Some(result), None, None),
            Err(e) => {
                failed += 1;
                let (code, message) = crate::operation_error(&e, "install_failed");
                (unconfirmed(&e), Some(code), Some(message))
            }
        };
        devices.push(DeviceResult {
            instance: name.clone(),
            result,
            error,
            message,
        });
    }
    Ok(Batch {
        artifact,
        devices,
        failed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use artifacts::rpk;
    use std::io::{Cursor, Write};
    use zip::{ZipWriter, write::FileOptions};

    fn zip(files: &[(&str, &str)]) -> Vec<u8> {
        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in files {
            archive.start_file(*name, FileOptions::default()).unwrap();
            archive.write_all(data.as_bytes()).unwrap();
        }
        archive.finish().unwrap().into_inner()
    }

    const MANIFEST: (&str, &str) = (
        "manifest.json",
        r#"{"package":"dev.sample","versionCode":7}"#,
    );
    const ENTRY: (&str, &str) = ("app.js", "void 0");

    #[test]
    fn only_matching_package_and_version_confirm_an_app() {
        let info = rpk(&zip(&[MANIFEST, ENTRY])).unwrap();
        let app = |package: &str, version| {
            Some(crate::App {
                package: package.to_owned(),
                version,
                name: "demo".into(),
            })
        };
        for row in [None, app("dev.other", 7), app("dev.sample", 6)] {
            let result = app_receipt(&info, row);
            assert_eq!(result["accepted"], true);
            assert_eq!(result["confirmed"], false);
        }
        assert_eq!(app_receipt(&info, app("dev.sample", 7))["confirmed"], true);
        for value in [-1_i64, 4_294_967_296] {
            let manifest = json!({"package":"demo","versionCode":value}).to_string();
            assert!(rpk(&zip(&[("manifest.json", &manifest), ENTRY])).is_err());
        }
    }

    #[test]
    fn an_id_without_a_reported_version_does_not_confirm_an_update() {
        let face = crate::Watchface {
            id: "0007".into(),
            title: None,
            current: None,
            version_code: None,
        };
        let response = watchface_receipt(face.clone());
        assert_eq!(response["accepted"], true);
        assert_eq!(response["confirmed"], false);
        assert!(response["watchface"]["current"].is_null());
        assert_eq!(response["watchface"]["id"], "0007");
        assert!(response["watchface"]["version_code"].is_null());
        let response = watchface_receipt(crate::Watchface {
            version_code: Some(10),
            ..face
        });
        assert_eq!(response["confirmed"], true);
        assert_eq!(response["watchface"]["version_code"], 10);
    }

    #[test]
    fn negative_module_reply_stays_distinct_from_lost_contact() {
        let error = anyhow::Error::new(ModuleFailure {
            id: "demo".into(),
            result: companion::ModuleError::Failed,
            supervisor: None,
            observed: None,
        })
        .context("device");
        let result = unconfirmed(&error).unwrap();
        assert_eq!(result["result"], "failed");
        assert_eq!(result["accepted"], false);
        assert_eq!(result["confirmed"], false);
        assert!(result["reboot_required"].is_null());
        assert!(result["supervisor"].is_null());
    }

    #[test]
    fn unknown_canopus_container_is_not_reported_as_a_broken_watchface() {
        for target in [Some("board"), None] {
            let err = inspect_bytes("demo.CANOPUS".into(), b"invalid package", target).unwrap_err();
            assert!(format!("{err:#}").contains("Canopus TAR"));
            assert!(!format!("{err:#}").contains("表盘"));
        }
    }

    #[test]
    fn check_rpk_contents_even_when_extension_looks_right() {
        assert!(rpk(&zip(&[MANIFEST])).is_err());
        assert!(rpk(&zip(&[MANIFEST, ENTRY, MANIFEST])).is_err());
        assert!(rpk(&zip(&[MANIFEST, ENTRY, ("../extra", "1")])).is_err());
        assert!(rpk(&zip(&[MANIFEST, ("app.jsc", "")])).is_err());
        let meta = rpk(&zip(&[MANIFEST, ENTRY])).unwrap();
        assert_eq!(meta.version_code, 7);
        assert!(!meta.bytecode && !meta.certificate_present);
    }

    #[test]
    fn another_build_cannot_change_the_payload_mid_batch() {
        let temp = tempfile::tempdir().unwrap();
        let original = temp.path().join("artifact.bin");
        let data = zip(&[MANIFEST, ENTRY]);
        fs::write(&original, &data).unwrap();
        let (info, storage, file) = snapshot(&original).unwrap();
        assert!(matches!(info.contents, Contents::QuickApp(_)));
        assert_eq!(info.path, dunce::canonicalize(&original).unwrap());
        fs::write(original, b"another build").unwrap();
        assert_eq!(fs::read(&file).unwrap(), data);
        drop(storage);
        assert!(!file.exists());
    }

    #[tokio::test]
    async fn batch_reports_each_failure_in_request_order() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("file.rpk");
        fs::write(&file, zip(&[MANIFEST, ENTRY])).unwrap();
        let host = Host::new("unused", "unused", temp.path());
        assert!(deploy(&host, &file, &[]).await.is_err());
        assert!(
            deploy(&host, &file, &["x".into(), "x".into()])
                .await
                .is_err()
        );
        let batch = deploy(&host, &file, &["z".into(), "a".into()])
            .await
            .unwrap();
        assert_eq!(batch.failed, 2);
        assert_eq!(batch.devices[0].instance, "z");
        assert_eq!(batch.devices[1].instance, "a");
        assert!(
            batch
                .devices
                .iter()
                .all(|d| d.error == Some("instance_not_found")
                    && d.message.is_some()
                    && d.result.is_none())
        );
        assert_eq!(serde_json::to_value(batch).unwrap()["failed"], 2);
    }
}
