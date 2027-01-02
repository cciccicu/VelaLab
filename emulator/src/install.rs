//! Install existing artifacts on one or more devices. Building and launching are separate.
mod canopus;
mod device;
pub use canopus::{CanopusEnvironment, CanopusStatus};
pub(crate) const WATCHFACE_MARKET: &str = "/data/app/watchface/market";
use crate::{App, Deployment, Host, Session, Watchface, guest::Program};
use anyhow::{Context, Result, ensure};
use artifacts::{Contents, Inspection, RpkInfo, inspect_bytes};
pub use companion::{ModuleAck, ModuleError, ModuleFailure, ReadbackFailure};
use serde::Serialize;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceKind {
    QuickApp,
    Watchface,
    Canopus,
}

impl ResourceKind {
    fn of(contents: &Contents) -> Self {
        match contents {
            Contents::QuickApp(_) => Self::QuickApp,
            Contents::Watchface(_) => Self::Watchface,
            Contents::Canopus(_) => Self::Canopus,
        }
    }
}

/// Skipped has no acknowledgement. Accepted alone does not confirm the installed version.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum InstallStatus {
    Skipped,
    Accepted,
    Confirmed,
}

impl InstallStatus {
    pub fn from_ack(confirmed: bool) -> Self {
        if confirmed {
            Self::Confirmed
        } else {
            Self::Accepted
        }
    }
}

#[derive(Debug, Serialize)]
pub enum InstallDetails {
    /// Package and version come from the RPK. Only observed comes from the device.
    QuickApp {
        package: String,
        version: i64,
        observed: Option<App>,
    },
    Watchface(Watchface),
    Canopus(Deployment),
}

impl InstallDetails {
    fn app(info: &RpkInfo, observed: Option<App>) -> Self {
        Self::QuickApp {
            package: info.package.clone(),
            version: info.version_code,
            observed,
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
    pub cause: crate::OperationError,
    pub receipt: Option<FailureReceipt>,
}

impl FailureReceipt {
    fn from_error(error: anyhow::Error) -> Option<Self> {
        match error.downcast::<ReadbackFailure>() {
            Ok(ack) => Some(FailureReceipt::Readback(ack)),
            Err(error) => error
                .downcast::<ModuleFailure>()
                .ok()
                .map(FailureReceipt::Rejected),
        }
    }
}

impl From<anyhow::Error> for Failure {
    fn from(error: anyhow::Error) -> Self {
        Self {
            cause: crate::OperationError::classify(&error),
            receipt: FailureReceipt::from_error(error),
        }
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.cause.fmt(f)
    }
}

impl std::error::Error for Failure {}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct VerifiedFiles {
    pub files: usize,
    pub bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct Installation {
    pub status: InstallStatus,
    pub details: InstallDetails,
    pub verification: Option<VerifiedFiles>,
}

impl Installation {
    fn acknowledged(details: InstallDetails, confirmed: bool) -> Self {
        Self {
            status: InstallStatus::from_ack(confirmed),
            details,
            verification: None,
        }
    }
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

fn matches_face(expected: &artifacts::Face, face: &Watchface) -> bool {
    face.id == expected.id
        && face
            .version_code
            .is_none_or(|v| v == u64::from(expected.version_code))
}

fn app_receipt(info: &RpkInfo, installed: Option<App>) -> Installation {
    let confirmed = installed
        .as_ref()
        .is_some_and(|app| app.package == info.package && app.version == info.version_code);
    Installation::acknowledged(InstallDetails::app(info, installed), confirmed)
}

fn face_receipt(face: Watchface) -> Installation {
    // The worker rejects mismatches. An ID alone cannot distinguish versions.
    let confirmed = face.version_code.is_some();
    Installation::acknowledged(InstallDetails::Watchface(face), confirmed)
}

// A new build may replace the original path while the first device is online.
// Every worker in a batch receives exactly the bytes inspected at its start.
struct Prepared {
    artifact: Inspection,
    file: PathBuf,
    _storage: tempfile::TempDir,
    program: Option<Program>,
    longest_entry: Option<String>,
}

fn snapshot(kind: ResourceKind, path: &Path, if_changed: bool) -> Result<Prepared> {
    let path =
        dunce::canonicalize(path).with_context(|| format!("找不到部署产物 {}", path.display()))?;
    let data = artifacts::read_file(&path)?;
    let artifact = inspect_bytes(path, &data, None)?;
    let actual = ResourceKind::of(&artifact.contents);
    ensure!(
        actual == kind,
        crate::ErrorCode::InvalidArgument
            .with_message(format!("产物类型不匹配，要求 {kind:?}，实际 {actual:?}"))
    );
    // The market installer consumes the selected binary, not the distribution ZIP.
    let data = match &artifact.contents {
        Contents::Watchface(face) if face.mwz => artifacts::unpack_watchface(&data)?.0,
        _ => data,
    };
    let longest_entry = if matches!(artifact.contents, Contents::QuickApp(_)) {
        zip::ZipArchive::new(std::io::Cursor::new(&data))?
            .file_names()
            .map(|n| n.trim_end_matches('/'))
            .max_by_key(|n| n.len())
            .map(String::from)
    } else {
        None
    };
    let storage = tempfile::tempdir().context("无法创建部署暂存目录")?;
    let file = std::path::absolute(storage.path())?
        .join(artifact.path.file_name().context("产物缺少文件名")?);
    let program = if_changed
        .then(|| Program::read(&artifact.contents, &data))
        .transpose()?;
    fs::write(&file, data).context("无法暂存待部署的产物")?;
    Ok(Prepared {
        artifact,
        file,
        _storage: storage,
        longest_entry,
        program,
    })
}

async fn prepare(kind: ResourceKind, path: &Path, if_changed: bool) -> Result<Prepared> {
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || snapshot(kind, &path, if_changed)).await?
}

impl Session {
    /// Reports acknowledged transfer percentages; only the final receipt confirms installation.
    pub async fn install_resource_with_progress(
        &self,
        kind: ResourceKind,
        path: &Path,
        if_changed: bool,
        report: impl Fn(u8) + Send + Sync + 'static,
    ) -> Result<Installation, Failure> {
        companion::TRANSFER
            .scope(
                std::sync::Arc::new(report),
                self.install_resource(kind, path, if_changed),
            )
            .await
    }

    /// Install only in the session captured before preparing the package.
    pub async fn install_resource(
        &self,
        kind: ResourceKind,
        path: &Path,
        if_changed: bool,
    ) -> Result<Installation, Failure> {
        prepare(kind, path, if_changed)
            .await?
            .install(self)
            .await
            .map_err(Failure::from)
    }
}

impl Prepared {
    async fn install(&self, session: &Session) -> Result<Installation> {
        let contents = &self.artifact.contents;
        let _guard = match contents {
            Contents::QuickApp(info) => Some(session.lock_app(&info.package).await?),
            _ => None,
        };
        if let (Contents::QuickApp(info), Some(name)) = (contents, &self.longest_entry) {
            session.check_install_path(&info.package, name).await?;
        }
        let Some(program) = &self.program else {
            return deploy_one(session, contents, &self.file).await;
        };
        let existing = match contents {
            Contents::QuickApp(info) => session
                .registered_apps()
                .await?
                .into_iter()
                .find(|a| a.package == info.package && a.version == info.version_code)
                .map(|a| InstallDetails::app(info, Some(a))),
            Contents::Watchface(info) => session
                .watchfaces()
                .await?
                .into_iter()
                .find(|face| matches_face(info, face))
                .map(InstallDetails::Watchface),
            Contents::Canopus(_) => unreachable!("rejected during preparation"),
        };
        let verification = Some(VerifiedFiles {
            files: program.count(),
            bytes: program.bytes,
        });
        if let Some(details) = existing {
            if program.difference(session).await?.is_none() {
                session.active()?;
                return Ok(Installation {
                    status: InstallStatus::Skipped,
                    details,
                    verification,
                });
            }
        } else {
            // A first installation must also have a working file verification channel.
            session.guest_info(getrandom::u32()?).await?;
        }
        let mut receipt = deploy_one(session, contents, &self.file).await?;
        let check = async {
            if let Some(different) = program.difference(session).await? {
                anyhow::bail!("设备程序文件不一致 {different}");
            }
            session.active()?;
            Ok(())
        };
        check.await.map_err(|e: anyhow::Error| ReadbackFailure {
            id: program.id.clone(),
            reboot_required: None,
            reason: format!("{e:#}"),
        })?;
        receipt.verification = verification;
        Ok(receipt)
    }
}

async fn deploy_one(session: &Session, contents: &Contents, path: &Path) -> Result<Installation> {
    match contents {
        Contents::QuickApp(info) => {
            let installed = session
                .install_app_and_read_back(path, &info.package, info.version_code)
                .await?;
            Ok(app_receipt(info, installed))
        }
        Contents::Watchface(expected) => {
            let face = session.install_watchface(path, &expected.id).await?;
            ensure!(
                matches_face(expected, &face),
                "读回表盘的 ID 或版本与部署产物不一致"
            );
            Ok(face_receipt(face))
        }
        Contents::Canopus(expected) => {
            let result = session.install_module(path, &expected.module_id).await?;
            result.validate_package(expected)?;
            let confirmed = result.confirmed;
            Ok(Installation::acknowledged(
                InstallDetails::Canopus(result),
                confirmed,
            ))
        }
    }
}

/// One outcome per distinct instance, in caller order. A failed or unpaired
/// device does not prevent an independent device from receiving the package.
pub async fn deploy_resource(
    host: &Host,
    kind: ResourceKind,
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
            ensure!(ids.insert(d.config.instance_id), "重复的部署目标 {name}");
        }
        targets.push((name, device.and_then(|d| d.session())));
    }
    let prepared = prepare(kind, path, if_changed).await?;
    let mut devices = Vec::with_capacity(targets.len());
    for (name, session) in targets {
        let outcome = match session {
            Ok(session) => prepared.install(&session).await,
            Err(error) => Err(error),
        }
        .map_err(Failure::from);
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
            let receipt = app_receipt(&info, row);
            assert_eq!(receipt.status, InstallStatus::Accepted);
            assert!(
                matches!(receipt.details, InstallDetails::QuickApp {package, version: 7, ..} if package == "dev.sample")
            );
        }
        assert_eq!(
            app_receipt(&info, app("dev.sample", 7)).status,
            InstallStatus::Confirmed
        );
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
        let response = face_receipt(face.clone());
        assert_eq!(response.status, InstallStatus::Accepted);
        assert!(matches!(response.details, InstallDetails::Watchface(f)
            if f.current.is_none() && f.id == "0007" && f.version_code.is_none()));
        let response = face_receipt(crate::Watchface {
            version_code: Some(10),
            ..face
        });
        assert_eq!(response.status, InstallStatus::Confirmed);
        assert!(
            matches!(response.details, InstallDetails::Watchface(f) if f.version_code == Some(10))
        );
    }

    #[test]
    fn negative_module_reply_stays_distinct_from_lost_contact() {
        let error = anyhow::Error::new(ModuleFailure {
            id: "demo".into(),
            result: ModuleError::Failed,
            supervisor: None,
            observed: None,
        })
        .context("device");
        let result = Failure::from(error);
        assert_eq!(result.cause.code, crate::ErrorCode::ModuleFailed);
        assert!(matches!(result.receipt, Some(FailureReceipt::Rejected(f))
            if f.result == ModuleError::Failed && f.supervisor.is_none()));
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
        assert!(snapshot(ResourceKind::Watchface, &original, false).is_err());
        let prepared = snapshot(ResourceKind::QuickApp, &original, true).unwrap();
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
        assert!(
            deploy_resource(&host, ResourceKind::QuickApp, &file, &[], false)
                .await
                .is_err()
        );
        assert!(
            deploy_resource(
                &host,
                ResourceKind::QuickApp,
                &file,
                &["x".into(), "x".into()],
                false
            )
            .await
            .is_err()
        );
        let batch = deploy_resource(
            &host,
            ResourceKind::QuickApp,
            &file,
            &["z".into(), "a".into()],
            false,
        )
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
                    if f.cause.code == crate::ErrorCode::InstanceNotFound && !f.cause.message.is_empty() && f.receipt.is_none()))
        );
        assert_eq!(serde_json::to_value(batch).unwrap()["failed"], 2);
    }
}
