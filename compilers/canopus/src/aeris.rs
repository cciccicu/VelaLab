//! Native equivalent of Aeris UI's examples/gallery/build.sh (c98ca1e).
//! Invoke the theme compiler from the project's dependency, not an unrelated
//! globally installed tool. Only the freshly generated assets enter our plan.
use super::{
    Plan, TRIPLE,
    compile::{cargo_command, cargo_json},
    manifest,
};
use crate::sdk::Details;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use velalab_toolchain::process;

pub(super) struct Theme {
    pub workspace: PathBuf,
    pub code: PathBuf,
    pub assets: Vec<PathBuf>,
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    manifest_path: PathBuf,
}

fn workspace(json: impl std::io::Read) -> Result<PathBuf> {
    let meta = serde_json::from_reader::<_, Metadata>(json).context("无法读取 Cargo 依赖信息")?;
    let mut packages = meta.packages.into_iter().filter(|p| p.name == "aeris-ui");
    let ui = packages.next().context("Cargo 未解析到 aeris-ui")?;
    ensure!(packages.next().is_none(), "依赖了多份 aeris-ui，请统一版本");
    let root = ui
        .manifest_path
        .ancestors()
        .nth(3)
        .context("无法定位 Aeris UI 工作区")?;
    ensure!(
        root.join("crates/aeris-theme-build/Cargo.toml").is_file()
            && root.join("Cargo.toml").is_file(),
        "当前 Aeris UI 缺少 aeris-theme-build，工作区 {}",
        root.display()
    );
    Ok(root.to_owned())
}

fn asset(stage: &Path, file: &str) -> Result<PathBuf> {
    let rel = Path::new(file);
    let name = rel.file_name().context("Aeris UI 位图缺少文件名")?;
    let path = stage.join("theme").join(name);
    ensure!(
        rel == Path::new("theme").join(name)
            && path.extension().is_some_and(|ext| ext == "bin")
            && path.symlink_metadata().is_ok_and(|m| m.is_file()),
        "Aeris UI 生成的位图路径无效 {file:?}"
    );
    Ok(path)
}

pub(super) async fn prepare(
    plan: &Plan,
    tools: &Details,
    target: &str,
    stage: &Path,
    cargo: &Path,
    patches: &[String],
) -> Result<Theme> {
    let root = &plan.project.root;
    let mut meta = cargo_command(plan, tools, root, cargo).await?;
    meta.args([
        "metadata",
        "--format-version",
        "1",
        "--filter-platform",
        TRIPLE,
        "--manifest-path",
    ])
    .arg(cargo);
    for patch in patches {
        meta.arg("--config").arg(patch);
    }
    let sdk = workspace(
        cargo_json(
            meta,
            &stage.join("metadata.json"),
            "查找 Aeris UI 依赖",
            600,
        )
        .await?,
    )?;
    let staged = stage.join("Canopus.toml");
    let output = stage.join("theme");
    let mut cmd = cargo_command(plan, tools, &sdk, &sdk.join("Cargo.toml")).await?;
    cmd.env_remove("CANOPUS_TARGET_ID")
        .env_remove("CARGO_BUILD_TARGET")
        .env("CARGO_PROFILE_DEV_DEBUG", "0")
        .args(["run", "--quiet", "--locked", "--manifest-path"])
        .arg(sdk.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(root.join(".velalab/canopus/theme"))
        .args(["-p", "aeris-theme-build", "--", "package", target])
        .arg(root.join("aeris.config.toml"))
        .arg(&plan.project.entry)
        .arg(&staged)
        .arg(&output);
    process::run(cmd, "编译 Aeris UI 主题", 1200).await?;

    // The theme tool adds relative paths to resources.files. Never use its
    // staged file as the module declaration or mutate the original manifest.
    let enhanced = manifest(&staged)?;
    let files = enhanced
        .resources
        .and_then(|r| r.files)
        .context("主题编译器没有生成资源清单")?;
    let old = plan
        .manifest
        .resources
        .as_ref()
        .and_then(|r| r.files.as_deref())
        .unwrap_or_default();
    let added = files
        .strip_prefix(old)
        .context("主题编译器改写了工程的已有资源列表")?;
    let assets = added
        .iter()
        .map(|name| asset(stage, name))
        .collect::<Result<_>>()?;
    let code = output.join("aeris_theme.rs");
    ensure!(code.is_file(), "缺少生成的 aeris_theme.rs");
    Ok(Theme {
        workspace: sdk,
        code,
        assets,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn consume_only_current_bitmap_outputs() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir(root.join("theme")).unwrap();
        std::fs::write(root.join("theme/p.bin"), b"bitmap").unwrap();
        assert_eq!(
            asset(root, "theme/p.bin").unwrap(),
            root.join("theme/p.bin")
        );
        for name in [
            "p.bin",
            "theme/missing.bin",
            "../theme/p.bin",
            "theme/p.rs",
            "other/p.bin",
        ] {
            assert!(asset(root, name).is_err());
        }
    }
}
