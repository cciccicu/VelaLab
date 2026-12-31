//! Prepare an opt-in developer watchface from the open-source Manager.
//! No release watchface is ever unpacked, changed or used as a fallback.
mod source;

use super::target::Target;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
use velalab_project::{
    build::{BuildOptions, build},
    toolchain::manage::Report,
};

const REVISION: &str = "cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2";
pub(super) const FACE_ID: &str = "000000000031";
const VERSION: u32 = 65537;

// cc4eb43's resource receiver requires dir_remove. The generated .036
// profile has no CANOPUS_SUP_NUTTX_RMDIR. This is a property of that
// specific build, not a statement about the entire firmware family.
pub(super) fn resource_note(target: &Target) -> Option<&'static str> {
    (target.target_id == "xiaomi-band-10-pro-3.101.036")
        .then_some("cc4eb43 开发版在 3.101.036 不支持外置资源传输。可使用不含外置资源的 target 模块，例如 examples/canopus/counter 或 examples/canopus/meter/Canopus.pro.toml")
}

pub(super) fn check_resources(
    target: &Target,
    source_revision: Option<&str>,
    package: &artifacts::NativeManifest,
) -> Result<()> {
    // A trusted, independently built directory has unknown capabilities.
    // Do not infer its revision from its watchface ID or a CPC2 response.
    if source_revision == Some(REVISION)
        && let Some(note) = resource_note(target)
    {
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

#[derive(Serialize, Deserialize)]
struct Origin {
    sha256: String,
    /// Only a build that checked and used the source archive can claim its revision.
    source_revision: Option<String>,
}

#[derive(Serialize)]
pub(super) struct Developer {
    pub face: artifacts::Face,
    pub path: PathBuf,
    pub sha256: String,
    pub source_revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinned_resource_note: Option<&'static str>,
    #[serde(skip)]
    pub bytes: Vec<u8>,
}

fn cache(target: &Target) -> Result<PathBuf> {
    Ok(velalab_paths::home()?
        .join("cache/canopus/developer")
        .join(REVISION)
        .join(format!("{}-{}", target.resource, target.target_id)))
}

pub(super) fn load(target: &Target) -> Result<Developer> {
    let root = cache(target)?;
    let origin: Origin = serde_json::from_slice(
        &fs::read(root.join("origin.json"))
            .with_context(|| format!("请为 {} 准备开发版 Manager", target.target_id))?,
    )?;
    ensure!(
        origin
            .source_revision
            .as_deref()
            .is_none_or(|rev| rev == REVISION),
        "开发版 Manager 缓存的上游修订不符"
    );
    read(&root.join("manager.face"), &origin, target)
}

fn read(path: &Path, origin: &Origin, target: &Target) -> Result<Developer> {
    ensure!(
        fs::symlink_metadata(path)?.is_file(),
        "开发版表盘不是普通文件"
    );
    let bytes = artifacts::read_file(path)?;
    let sha256 = hex::encode(Sha256::digest(&bytes));
    ensure!(sha256 == origin.sha256, "开发版 Manager 缓存校验失败");
    let face = artifacts::watchface(&bytes)?;
    ensure!(
        face.id == FACE_ID && face.version_code == VERSION && !face.mwz,
        "开发版 Manager 表盘标识不符"
    );
    let name = format!("canopus_supervisor-{}.bin", target.target_id);
    ensure!(
        memchr::memmem::find(&bytes, name.as_bytes()).is_some(),
        "开发版 Manager 缺少 {}",
        target.target_id
    );
    Ok(Developer {
        face,
        path: path.into(),
        sha256,
        source_revision: origin.source_revision.clone(),
        pinned_resource_note: resource_note(target),
        bytes,
    })
}

/// The default path invokes only the build script of the pinned distribution.
/// A caller can supply the flat output directory built on another host.
pub(super) async fn prepare(
    target: &Target,
    resources: Option<PathBuf>,
    tools: Option<Report>,
) -> Result<Developer> {
    let dest = cache(target)?;
    if dest.try_exists()? {
        ensure!(
            resources.is_none(),
            "此目标已有开发版缓存，未覆盖 {}",
            dest.display()
        );
        return load(target);
    }
    let parent = dest.parent().context("无开发版 Manager 缓存目录")?;
    fs::create_dir_all(parent)?;
    let work = tempfile::tempdir()?;
    let source_revision = resources.is_none().then(|| REVISION.to_owned());
    let folder = match resources {
        Some(path) => path,
        None => {
            let root = velalab_paths::home()?.join("cache/canopus");
            let dir = work.path().to_owned();
            let target = target.clone();
            tokio::task::spawn_blocking(move || source::build(&dir, &target, tools.as_ref(), &root))
                .await??
        }
    };
    let staged = tempfile::tempdir_in(parent)?;
    let origin = Origin {
        sha256: package(&folder, target, staged.path()).await?,
        source_revision,
    };
    let mut file = read(&staged.path().join("manager.face"), &origin, target)?;
    fs::write(
        staged.path().join("origin.json"),
        serde_json::to_vec(&origin)?,
    )?;
    fs::rename(staged.path(), &dest)?;
    file.path = dest.join("manager.face");
    Ok(file)
}

fn copy_resources(folder: &Path, project: &Path, target: &Target) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("无效的 Manager 文件名"))?;
        if name != "main.lua" && !name.ends_with(".bin") {
            continue;
        }
        artifacts::check_resource_name(&name)?;
        ensure!(entry.file_type()?.is_file(), "只接受普通资源文件 {name}");
        let bytes = fs::copy(&path, project.join(&name))?;
        ensure!(bytes > 0, "空的 Manager 文件 {name}");
        names.push(name);
    }
    names.sort();
    for name in [
        String::from("main.lua"),
        String::from("manager_icon.bin"),
        format!("canopus_supervisor-{}.bin", target.target_id),
    ] {
        ensure!(names.contains(&name), "开发版 Manager 缺少 {name}");
    }
    Ok(names)
}

async fn package(folder: &Path, target: &Target, out: &Path) -> Result<String> {
    let project = tempfile::tempdir()?;
    let names = copy_resources(folder, project.path(), target)?;
    let mut vwf = format!(r#"<watchface id="{FACE_ID}" name="Canopus Dev" version="{VERSION}">"#);
    for name in names.iter().filter(|name| name.ends_with(".bin")) {
        vwf.push_str(&format!(r#"<files src="{name}"/>"#));
    }
    vwf.push_str(
        r##"
  <screen preview="#cover">
    <bitmap id="cover" style="width:100%;height:100%">
      <rect style="width:100%;height:100%;background-color:#091828"/>
      <svg viewBox="0 0 100 100">
        <circle cx="50" cy="50" r="39" fill="#143756"/>
        <path fill="#77e0f3" d="M50 12 Q54 46 87 50 Q54 54 50 88 Q46 54 13 50 Q46 46 50 12"/>
      </svg>
    </bitmap>
    <lua src="main.lua"/>
  </screen>
</watchface>"##,
    );
    let entry = project.path().join("manager.vwf");
    fs::write(&entry, vwf)?;
    let request = BuildOptions {
        target: Some(target.resource.into()),
        output_dir: Some(out.into()),
        ..Default::default()
    }
    .resolve(entry)
    .await?;
    let files = build(&request).await?;
    let [artifact] = files.as_slice() else {
        anyhow::bail!("未生成唯一开发版 Manager 表盘")
    };
    let bytes = artifacts::read_file(&artifact.path)?;
    Ok(hex::encode(Sha256::digest(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use velalab_emulator::Model;

    #[tokio::test]
    #[ignore = "requires the Canopus SDK and C toolchain"]
    async fn pro_resource_capability_depends_on_selected_manager_and_payload() -> Result<()> {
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
                assert_eq!(
                    check_resources(target, Some(REVISION), &selected).is_ok(),
                    allowed
                );
                check_resources(target, None, &selected)?;
            }
        }
        Ok(())
    }

    #[tokio::test]
    #[ignore = "builds the pinned open-source Manager with the upstream SDK, Rust and LLVM"]
    async fn pinned_developer_manager_for_band_11() -> Result<()> {
        let root = tempfile::tempdir()?;
        let mut previous = None;
        for version in ["4.100.179", "4.100.211"] {
            let target = Target::select(Model::find("q66")?, version)?;
            let work = tempfile::tempdir()?;
            let out = tempfile::tempdir()?;
            let folder = source::build(work.path(), &target, None, root.path())?;
            let origin = Origin {
                sha256: package(&folder, &target, out.path()).await?,
                source_revision: Some(REVISION.into()),
            };
            let face = read(&out.path().join("manager.face"), &origin, &target)?;
            assert_eq!(face.face.version_code, VERSION);
            assert_eq!(face.source_revision.as_deref(), Some(REVISION));
            assert_ne!(previous.as_ref(), Some(&face.sha256));
            previous = Some(face.sha256);
        }
        Ok(())
    }

    #[tokio::test]
    async fn flat_developer_resources_require_exact_target_and_preserve_bytes() -> Result<()> {
        let source = tempfile::tempdir()?;
        let out = tempfile::tempdir()?;
        let target = Target::select(Model::find("q66")?, "4.100.179")?;
        fs::write(source.path().join("main.lua"), b"return true")?;
        fs::write(source.path().join("manager_icon.bin"), b"dummy icon")?;
        fs::create_dir(source.path().join("docs"))?;
        fs::write(source.path().join("docs/unused.bin"), b"do not package")?;
        assert!(package(source.path(), &target, out.path()).await.is_err());
        fs::write(
            source
                .path()
                .join(format!("canopus_supervisor-{}.bin", target.target_id)),
            b"dummy resource",
        )?;
        let hash = package(source.path(), &target, out.path()).await?;
        let path = out.path().join("manager.face");
        let mut origin = Origin {
            sha256: hash,
            source_revision: None,
        };
        let file = read(&path, &origin, &target)?;
        assert!(file.source_revision.is_none());
        assert_eq!(file.face.id, FACE_ID);
        assert!(memchr::memmem::find(&file.bytes, b"dummy resource").is_some());
        assert!(memchr::memmem::find(&file.bytes, b"do not package").is_none());
        let other = Target::select(Model::find("q66")?, "4.100.211")?;
        assert!(read(&path, &origin, &other).is_err());
        origin.sha256.clear();
        assert!(read(&path, &origin, &target).is_err());
        Ok(())
    }
}
