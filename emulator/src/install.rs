//! Install existing artifacts on one or more devices. Building and launching are separate.
mod canopus;
mod device;
pub use canopus::CanopusEnvironment;
pub(crate) const WATCHFACE_MARKET: &str = "/data/app/watchface/market";
use crate::{App, Deployment, Device, Host, Watchface, guest::Program};
use anyhow::{Context, Result, ensure};
use artifacts::{Contents, Inspection, RpkInfo, inspect_bytes};
pub use companion::{ModuleFailure, ReadbackFailure};
use serde::Serialize;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

/// A positive acknowledgement is not necessarily a confirmed installation.
#[derive(Debug, Serialize)]
pub enum Receipt {
    QuickApp { app: Option<App>, confirmed: bool },
    Watchface(Watchface),
    Canopus(Deployment),
}

impl Receipt {
    pub fn confirmed(&self) -> bool {
        match self {
            Self::QuickApp { confirmed, .. } => *confirmed,
            // The worker rejects mismatches. An ID alone cannot distinguish versions.
            Self::Watchface(face) => face.version_code.is_some(),
            Self::Canopus(module) => module.confirmed,
        }
    }

    pub fn reboot_required(&self) -> Option<bool> {
        match self {
            Self::Canopus(module) => module.reboot_required,
            _ => None,
        }
    }
}

/// Only a received reply can establish acceptance or rejection.
#[derive(Debug, Serialize)]
pub enum FailureReceipt {
    Readback(ReadbackFailure),
    Rejected(ModuleFailure),
}

#[derive(Debug, Serialize)]
pub struct Failure {
    pub error: &'static str,
    pub message: String,
    pub receipt: Option<FailureReceipt>,
}

impl Failure {
    pub fn from_error(error: anyhow::Error, default_code: &'static str) -> Self {
        let (code, message) = crate::operation_error(&error, default_code);
        let receipt = match error.downcast::<ReadbackFailure>() {
            Ok(ack) => Some(FailureReceipt::Readback(ack)),
            Err(error) => error
                .downcast::<ModuleFailure>()
                .ok()
                .map(FailureReceipt::Rejected),
        };
        Self {
            error: code,
            message,
            receipt,
        }
    }
}

/// In comparison mode an unchanged package has an observation, but no
/// installation was requested and hence there is no new acknowledgement.
#[derive(Debug, Serialize)]
pub struct VerifiedFiles {
    pub files: usize,
    pub bytes: u64,
    pub skipped: bool,
}

#[derive(Debug, Serialize)]
pub struct Installation {
    pub observed: Receipt,
    pub verification: Option<VerifiedFiles>,
}

#[derive(Debug, Serialize)]
pub struct DeviceResult {
    pub instance: String,
    pub outcome: Result<Installation, Failure>,
}

#[derive(Debug, Serialize)]
pub struct Batch {
    pub artifact: Inspection,
    pub devices: Vec<DeviceResult>,
    pub failed: usize,
}

fn app_receipt(info: &RpkInfo, installed: Option<App>) -> Receipt {
    let confirmed = installed
        .as_ref()
        .is_some_and(|app| app.package == info.package && app.version == info.version_code);
    Receipt::QuickApp {
        app: installed,
        confirmed,
    }
}

// A new build may replace the original path while the first device is online.
// Every worker in a batch receives exactly the bytes inspected at its start.
struct Prepared {
    artifact: Inspection,
    file: PathBuf,
    _storage: tempfile::TempDir,
    program: Option<Program>,
}

fn snapshot(path: &Path, if_changed: bool) -> Result<Prepared> {
    let path =
        dunce::canonicalize(path).with_context(|| format!("找不到部署产物 {}", path.display()))?;
    let data = artifacts::read_file(&path)?;
    let artifact = inspect_bytes(path, &data, None)?;
    let storage = tempfile::tempdir().context("无法创建部署暂存目录")?;
    let file = storage
        .path()
        .join(artifact.path.file_name().context("产物缺少文件名")?);
    let program = if_changed
        .then(|| Program::read(&artifact.contents, &data))
        .transpose()?;
    fs::write(&file, data).context("无法暂存待部署的产物")?;
    Ok(Prepared {
        artifact,
        file,
        _storage: storage,
        program,
    })
}

async fn prepare(path: &Path, if_changed: bool) -> Result<Prepared> {
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || snapshot(&path, if_changed)).await?
}

impl Device {
    /// Install on the instance opened by this handle, even across asynchronous UI work.
    pub async fn install(&self, path: &Path, if_changed: bool) -> Result<Installation> {
        prepare(path, if_changed).await?.install(self).await
    }
}

impl Prepared {
    async fn install(&self, d: &Device) -> Result<Installation> {
        let contents = &self.artifact.contents;
        let Some(program) = &self.program else {
            return Ok(Installation {
                observed: deploy_one(d, contents, &self.file).await?,
                verification: None,
            });
        };
        // Validate the link before sending even a first install. Preserve the
        // normal phone-side identity and version checks on every deployment.
        let session = d.active()?.session;
        d.guest_info(getrandom::u32()?).await?;
        let existing = match contents {
            Contents::QuickApp(info) => d
                .apps()
                .await?
                .into_iter()
                .find(|a| a.package == info.package && a.version == info.version_code)
                .map(|a| app_receipt(info, Some(a))),
            Contents::Watchface(info) => d
                .watchfaces()
                .await?
                .into_iter()
                .find(|f| {
                    f.id == info.id
                        && f.version_code
                            .is_none_or(|v| Some(v) == info.version_code.map(u64::from))
                })
                .map(Receipt::Watchface),
            Contents::Canopus(_) => unreachable!("rejected during preparation"),
        };
        let verified = |observed, skipped| Installation {
            observed,
            verification: Some(VerifiedFiles {
                files: program.count(),
                bytes: program.bytes,
                skipped,
            }),
        };
        if let Some(row) = existing
            && program.difference(d).await?.is_none()
        {
            ensure!(
                session == d.active()?.session,
                crate::WorkerError::changed()
            );
            return Ok(verified(row, true));
        }
        ensure!(
            session == d.active()?.session,
            crate::WorkerError::changed()
        );
        let receipt = deploy_one(d, contents, &self.file).await?;
        let check = async {
            if let Some(different) = program.difference(d).await? {
                anyhow::bail!("设备程序文件不一致 {different}");
            }
            ensure!(
                session == d.active()?.session,
                crate::WorkerError::changed()
            );
            Ok(())
        };
        check.await.map_err(|e: anyhow::Error| ReadbackFailure {
            id: program.id.clone(),
            reboot_required: None,
            reason: format!("{e:#}"),
        })?;
        Ok(verified(receipt, false))
    }
}

async fn deploy_one(device: &Device, contents: &Contents, path: &Path) -> Result<Receipt> {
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
            Ok(Receipt::Watchface(face))
        }
        Contents::Canopus(expected) => {
            let result = device.install_module(path).await?;
            result.validate_package(expected)?;
            Ok(Receipt::Canopus(result))
        }
    }
}

/// One outcome per distinct instance, in caller order. A failed or unpaired
/// device does not prevent an independent device from receiving the package.
pub async fn deploy(
    host: &Host,
    path: &Path,
    instances: &[String],
    if_changed: bool,
) -> Result<Batch> {
    ensure!(!instances.is_empty(), "必须指定至少一台设备");
    // Bind every target before dispatch. A deleted and recreated name must
    // never redirect a later installation to a new device.
    let mut names = HashSet::new();
    let mut ids = HashSet::new();
    let mut targets = Vec::with_capacity(instances.len());
    for name in instances {
        ensure!(names.insert(name), "重复的部署目标 {name}");
        let device = host.device(name);
        if let Ok(d) = &device {
            ensure!(ids.insert(d.config().instance_id), "重复的部署目标 {name}");
        }
        targets.push((name, device));
    }
    let prepared = prepare(path, if_changed).await?;
    let mut devices = Vec::with_capacity(targets.len());
    for (name, device) in targets {
        let outcome = match device {
            Ok(device) => prepared.install(&device).await,
            Err(error) => Err(error),
        }
        .map_err(|e| Failure::from_error(e, "install_failed"));
        devices.push(DeviceResult {
            instance: name.clone(),
            outcome,
        });
    }
    let failed = devices.iter().filter(|d| d.outcome.is_err()).count();
    Ok(Batch {
        artifact: prepared.artifact,
        devices,
        failed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use artifacts::rpk;
    use serde_json::json;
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
            assert!(!app_receipt(&info, row).confirmed());
        }
        assert!(app_receipt(&info, app("dev.sample", 7)).confirmed());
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
        let response = Receipt::Watchface(face.clone());
        assert!(!response.confirmed());
        assert!(matches!(response, Receipt::Watchface(f)
            if f.current.is_none() && f.id == "0007" && f.version_code.is_none()));
        let response = Receipt::Watchface(crate::Watchface {
            version_code: Some(10),
            ..face
        });
        assert!(response.confirmed());
        assert!(matches!(response, Receipt::Watchface(f) if f.version_code == Some(10)));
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
        let result = Failure::from_error(error, "install_failed");
        assert_eq!(result.error, "module_failed");
        assert!(matches!(result.receipt, Some(FailureReceipt::Rejected(f))
            if f.result == companion::ModuleError::Failed && f.supervisor.is_none()));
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
    fn program_comparison_rejects_ambiguous_paths() {
        for name in ["pages/../misc", "pages//index", "pages\\index"] {
            let bytes = zip(&[MANIFEST, ENTRY, (name, "x")]);
            if let Ok(rpk) = rpk(&bytes) {
                assert!(
                    Program::read(&Contents::QuickApp(rpk), &bytes).is_err(),
                    "{name}"
                );
            }
        }
        let bytes = zip(&[MANIFEST, ENTRY]);
        let mut info = rpk(&bytes).unwrap();
        info.package = "../other".into();
        assert!(Program::read(&Contents::QuickApp(info), &bytes).is_err());
    }

    #[test]
    fn another_build_cannot_change_the_payload_mid_batch() {
        let temp = tempfile::tempdir().unwrap();
        let original = temp.path().join("artifact.bin");
        let data = zip(&[MANIFEST, ENTRY]);
        fs::write(&original, &data).unwrap();
        let prepared = snapshot(&original, true).unwrap();
        let file = prepared.file.clone();
        let info = &prepared.artifact;
        assert_eq!(prepared.program.as_ref().unwrap().count(), 2);
        assert!(matches!(info.contents, Contents::QuickApp(_)));
        assert_eq!(info.path, dunce::canonicalize(&original).unwrap());
        fs::write(original, b"another build").unwrap();
        assert_eq!(fs::read(&file).unwrap(), data);
        drop(prepared);
        assert!(!file.exists());
    }

    #[tokio::test]
    async fn batch_reports_each_failure_in_request_order() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("file.rpk");
        fs::write(&file, zip(&[MANIFEST, ENTRY])).unwrap();
        let host = Host::new("unused", "unused", temp.path());
        assert!(deploy(&host, &file, &[], false).await.is_err());
        assert!(
            deploy(&host, &file, &["x".into(), "x".into()], false)
                .await
                .is_err()
        );
        let batch = deploy(&host, &file, &["z".into(), "a".into()], false)
            .await
            .unwrap();
        assert_eq!(batch.failed, 2);
        assert_eq!(batch.devices[0].instance, "z");
        assert_eq!(batch.devices[1].instance, "a");
        assert!(
            batch
                .devices
                .iter()
                .all(|d| matches!(&d.outcome, Err(f)
                    if f.error == "instance_not_found" && !f.message.is_empty() && f.receipt.is_none()))
        );
        assert_eq!(serde_json::to_value(batch).unwrap()["failed"], 2);
    }
}
