//! Keep development modules on a Manager run that we can identify. A CQD1
//! target identifies firmware, not the distribution of the resident Manager.
use super::{developer, manager, target::Target};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use velalab_emulator::{Session, install::ResourceKind};

fn marker(instance: &str) -> Result<PathBuf> {
    Ok(velalab_paths::home()?
        .join("cache/canopus/runs")
        .join(format!("{instance}.json")))
}

fn evidence(session: &str, generation: u64, target: &Target, digest: &str) -> Value {
    json!({
        "session": session, "boot_generation": generation,
        "target": target.target_id, "manager_sha256": digest,
    })
}

/// Save only the origin of a witnessed launch. This never certifies that
/// the service is still responding or that any module is active.
pub(super) fn witnessed(
    session: &Session,
    generation: u64,
    target: &Target,
    digest: &str,
) -> Result<()> {
    let path = marker(session.device().instance())?;
    let parent = path.parent().context("没有 Manager 运行记录目录")?;
    fs::create_dir_all(parent)?;
    let mut tmp = NamedTempFile::new_in(parent)?;
    serde_json::to_writer(
        &mut tmp,
        &evidence(session.id(), generation, target, digest),
    )?;
    tmp.flush()?;
    tmp.persist(path)?;
    Ok(())
}

fn inspect(bytes: &[u8], target: &Target) -> Result<artifacts::NativeManifest> {
    let manifest = artifacts::native(bytes, Some(&target.target_id))?;
    ensure!(manifest.artifacts.iter().any(|a|
        a.target_id == target.target_id && a.firmware_sha256 == target.firmware_sha256),
        "模块包目标 {} 的固件哈希与实例不符", target.target_id);
    Ok(manifest)
}

pub(super) fn running(row: &velalab_emulator::Module, id: &str, version: u32) -> bool {
    row.id == id
        && row.version == version
        && row.enabled == Some(true)
        && row.state_name == "active"
        && row.activation_error == 0
        && !row.update_pending
}

pub(super) struct Verified {
    pub boot: u64,
    pub supervisor: velalab_emulator::CanopusInfo,
    pub current: Option<bool>,
    source_revision: Option<String>,
}

// A running Manager might have been started manually. Check the record
// before building and once more with live device checks before deployment.
pub(super) fn require_launch(
    session: &Session,
    boot: u64,
    target: &Target,
    digest: &str,
) -> Result<()> {
    let path = marker(session.device().instance())?;
    verify_record(&path, evidence(session.id(), boot, target, digest))
        .context("无法确认开发版来源，请检查启动记录，必要时冷启动后单独执行 resume developer")
}

fn verify_record(path: &Path, expected: Value) -> Result<()> {
    let bytes = fs::read(path).context("读取开发版 Manager 启动记录失败")?;
    let previous: Value =
        serde_json::from_slice(&bytes).context("解析开发版 Manager 启动记录失败")?;
    ensure!(
        previous == expected,
        "开发版 Manager 记录与当前会话、开机代次、目标或表盘不符"
    );
    Ok(())
}

pub(super) async fn verified(session: &Session, target: &Target) -> Result<Verified> {
    let face = developer::load(target)?;
    let boot = manager::boot_generation(session).await?;
    require_launch(session, boot, target, &face.sha256)?;
    let installed = manager::verified(session, developer::FACE_ID, &face.sha256).await?;
    let supervisor = session.canopus_info().await?;
    ensure!(
        supervisor.target_id.as_ref() == Some(&target.target_id),
        "Supervisor 与实例目标不符"
    );
    ensure!(!supervisor.safe_mode, "Supervisor 处于安全模式");
    manager::check_boot(session, boot).await?;
    Ok(Verified {
        boot,
        supervisor,
        current: installed.current,
        source_revision: face.source_revision,
    })
}

#[derive(Serialize)]
pub(super) struct Sent {
    session: String,
    boot_generation: u64,
    supervisor: velalab_emulator::CanopusInfo,
    module: String,
    version: Option<u32>,
    pub installation: velalab_emulator::install::Installation,
}

pub(super) struct FirstInstall<'a> {
    pub project: &'a velalab_project::toolchain::CanopusTarget,
    pub boot: u64,
}

pub(super) async fn deploy(
    session: &Session,
    target: &Target,
    path: &Path,
    fresh: Option<FirstInstall<'_>>,
) -> Result<Sent> {
    let bytes = artifacts::read_file(path)?;
    let info = inspect(&bytes, target)?;
    if let Some(first) = &fresh {
        let expected = first.project;
        ensure!(
            info.module_id == expected.module_id
                && info.version_code == Some(expected.module_version_code),
            "构建输出与所选工程不符，未传输模块"
        );
        ensure!(
            !session
                .canopus_modules()
                .await?
                .iter()
                .any(|row| row.id == info.module_id),
            "当前实例已包含同名模块，未覆盖"
        );
    }
    let Verified {
        boot,
        supervisor,
        source_revision,
        ..
    } = verified(session, target).await?;
    manager::require_boot(boot, fresh.map(|first| first.boot))?;
    developer::check_resources(target, source_revision.as_deref(), &info)?;
    let receipt =
        manager::install_bytes(session, ResourceKind::Canopus, &bytes, Some(boot)).await?;
    Ok(Sent {
        session: session.id().to_owned(),
        boot_generation: boot,
        supervisor,
        module: info.module_id,
        version: info.version_code,
        installation: receipt,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use velalab_emulator::Model;

    #[test]
    fn an_old_developer_launch_cannot_authorize_the_next_one() -> Result<()> {
        let a = Target::select(Model::find("q66")?, "4.100.179")?;
        let b = Target::select(Model::find("q66")?, "4.100.211")?;
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("launch.json");
        let check = |session, boot, target, digest| {
            verify_record(&path, evidence(session, boot, target, digest))
        };
        assert!(check("session-a", 1, &a, "first").is_err());
        fs::write(&path, b"invalid")?;
        assert!(check("session-a", 1, &a, "first").is_err());
        fs::write(
            &path,
            serde_json::to_vec(&evidence("session-a", 1, &a, "first"))?,
        )?;
        check("session-a", 1, &a, "first")?;
        assert!(check("session-b", 1, &a, "first").is_err());
        assert!(check("session-a", 2, &a, "first").is_err());
        assert!(check("session-a", 1, &a, "second").is_err());
        assert!(check("session-a", 1, &b, "first").is_err());
        Ok(())
    }
}
