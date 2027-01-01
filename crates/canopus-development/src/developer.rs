//! Load the developer Manager bundled for the selected firmware.
use super::target::Target;
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use velalab_emulator::canopus_manager;

pub(super) use canopus_manager::FACE_ID;

// cc4eb43's resource receiver requires dir_remove. The generated .036
// profile has no CANOPUS_SUP_NUTTX_RMDIR. This is a property of that
// specific build, not a statement about the entire firmware family.
pub(super) fn resource_note(target: &Target) -> Option<&'static str> {
    (target.target_id == "xiaomi-band-10-pro-3.101.036")
        .then_some("预置开发版在 3.101.036 不支持外置资源传输。可使用不含外置资源的 target 模块，例如 examples/canopus/counter 或 examples/canopus/meter/Canopus.pro.toml")
}

pub(super) fn check_resources(target: &Target, package: &artifacts::NativeManifest) -> Result<()> {
    if let Some(note) = resource_note(target) {
        let resources = package
            .artifacts
            .iter()
            .find(|artifact| artifact.target_id == target.target_id)
            .and_then(|artifact| artifact.resources.as_ref())
            .context("未取到当前目标的资源清单")?;
        ensure!(
            resources.is_empty(),
            "模块 {} 在此目标包含 {} 个外置资源，未发送。{note}",
            package.module_id,
            resources.len()
        );
    }
    Ok(())
}

#[derive(Serialize)]
pub(super) struct Developer {
    pub face: artifacts::Face,
    path: PathBuf,
    pub sha256: String,
    source_revision: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pinned_resource_note: Option<&'static str>,
    #[serde(skip)]
    pub bytes: Vec<u8>,
}

pub(super) fn load(target: &Target) -> Result<Developer> {
    let path = target
        .manager_path
        .as_ref()
        .context(target.startup_note.unwrap_or("此目标未提供开发版 Manager"))?;
    let bytes = artifacts::read_file(path).with_context(|| {
        format!(
            "无法读取预置的 Canopus 开发版 Manager，请检查 VelaLab 安装文件 {}",
            path.display()
        )
    })?;
    let face = artifacts::watchface(&bytes)?;
    ensure!(face.id == FACE_ID, "预置的开发版 Manager 表盘 ID 不符");
    Ok(Developer {
        face,
        path: path.clone(),
        sha256: hex::encode(Sha256::digest(&bytes)),
        source_revision: canopus_manager::REVISION,
        pinned_resource_note: resource_note(target),
        bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use velalab_emulator::Model;
    use velalab_project::build::{BuildOptions, build};

    #[tokio::test]
    #[ignore = "requires the Canopus SDK and C toolchain"]
    async fn pro_resource_capability_depends_on_target_and_payload() -> Result<()> {
        let pro = Model::find("p67")?;
        let a = Target::select(pro, "3.101.036")?;
        let b = Target::select(pro, "3.101.043")?;
        assert!(resource_note(&a).is_some());
        assert!(resource_note(&b).is_none());
        let out = tempfile::tempdir()?;
        for (sample, manifest, has_files) in [
            ("hydration", "Canopus.toml", true),
            ("counter", "Canopus.toml", false),
            ("meter", "Canopus.pro.toml", false),
        ] {
            let source = crate::project::sample_copy(sample)?;
            let request = BuildOptions {
                target: Some(format!("{},{}", a.target_id, b.target_id)),
                output_dir: Some(out.path().join(sample)),
                ..Default::default()
            }
            .resolve(source.path().join(manifest))
            .await?;
            let files = build(&request).await?;
            let [file] = files.as_slice() else {
                anyhow::bail!("预期唯一的多目标包")
            };
            let data = artifacts::read_file(&file.path)?;
            let info = artifacts::native(&data, None)?;
            let [x, y] = info.artifacts.as_slice() else {
                anyhow::bail!("多目标包不完整")
            };
            assert_ne!(x.path, y.path);
            assert_ne!(x.sha256, y.sha256);
            assert_ne!(x.receipt_sha256, y.receipt_sha256);
            for artifact in [x, y] {
                let files = artifact.resources.as_ref().context("缺少资源清单")?;
                assert_eq!(!files.is_empty(), has_files);
            }
            for target in [&a, &b] {
                let selected = artifacts::native(&data, Some(&target.target_id))?;
                let allowed = target.target_id == b.target_id || !has_files;
                assert_eq!(check_resources(target, &selected).is_ok(), allowed);
            }
        }
        Ok(())
    }
}
