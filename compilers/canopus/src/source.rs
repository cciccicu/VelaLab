//! Cargo can use the SDK as a directory source for locked upstream Git
//! dependencies. This preserves package IDs and Cargo.lock, and avoids a
//! second (often too deep on Windows) checkout of the entire upstream tree.
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{collections::BTreeMap, fs, path::Path};
use tokio::process::Command;
use walkdir::WalkDir;

pub(super) const SDK_CRATES: [&str; 5] = [
    "canopus-abi",
    "canopus-runtime",
    "canopus-ui-core",
    "canopus-target-generated",
    "canopus-target-private",
];

pub(super) fn official_repo(url: &str) -> bool {
    url.strip_suffix(".git")
        .unwrap_or(url)
        .eq_ignore_ascii_case("https://github.com/AstralSightStudios/Canopus")
}

pub(super) fn sdk_crate_version(sdk: &Path, manifest: &Path) -> Result<String> {
    let info: toml::Value = fs::read_to_string(manifest)?.parse()?;
    let value = info
        .get("package")
        .and_then(|p| p.get("version"))
        .context("SDK 依赖缺少 package.version")?;
    if let Some(version) = value.as_str() {
        return Ok(version.into());
    }
    ensure!(
        value.get("workspace").and_then(|v| v.as_bool()) == Some(true),
        "SDK 依赖的 version 无效 {}",
        manifest.display()
    );
    let root: toml::Value = fs::read_to_string(sdk.join("Cargo.toml"))?.parse()?;
    root.get("workspace")
        .and_then(|w| w.get("package"))
        .and_then(|p| p.get("version"))
        .and_then(|v| v.as_str())
        .map(str::to_owned)
        .context("缺少 SDK workspace.package.version")
}

const CHECKSUMS: &str = ".cargo-checksum.json";

// Called once on a freshly unpacked, SHA-256 verified SDK, before publication.
// These are Git packages, so Cargo requires file hashes but no package hash.
pub(crate) fn index(sdk: &Path) -> Result<()> {
    for entry in fs::read_dir(sdk.join("sdk/rust"))? {
        let dir = entry?.path();
        if !dir.join("Cargo.toml").is_file() {
            continue;
        }
        let mut files = BTreeMap::new();
        for entry in WalkDir::new(&dir) {
            let entry = entry?;
            if entry.file_type().is_dir() {
                continue;
            }
            let path = entry.path();
            ensure!(
                entry.file_type().is_file(),
                "SDK 文件无效 {}",
                path.display()
            );
            let rel = path
                .strip_prefix(&dir)?
                .to_str()
                .context("SDK 文件名非 UTF-8")?;
            files.insert(
                rel.replace('\\', "/"),
                canopus_package::hex_sha256(&fs::read(path)?),
            );
        }
        let sums = fs::File::create_new(dir.join(CHECKSUMS))?;
        serde_json::to_writer(sums, &serde_json::json!({"files":files,"package":null}))?;
    }
    Ok(())
}

#[derive(Deserialize)]
struct Lock {
    package: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    source: Option<String>,
}

pub(super) fn indexed(sdk: &Path) -> bool {
    sdk.join("sdk/rust/canopus-abi").join(CHECKSUMS).is_file()
}

pub(super) fn configure(
    cmd: &mut Command,
    sdk: &Path,
    commit: &str,
    workspace: &Path,
) -> Result<()> {
    let dir = sdk.join("sdk/rust");
    let lock = workspace.with_file_name("Cargo.lock");
    if !lock.try_exists()? {
        return Ok(());
    }
    let data = fs::read_to_string(&lock).with_context(|| format!("读取 {}", lock.display()))?;
    let suffix = format!("?rev={commit}#{commit}");
    if !data.contains(&suffix) {
        return Ok(());
    }
    let locked: Lock = toml::from_str(&data).with_context(|| format!("解析 {}", lock.display()))?;
    let mut repo = None;
    for package in &locked.package {
        let Some(url) = package
            .source
            .as_deref()
            .and_then(|s| s.strip_prefix("git+")?.strip_suffix(&suffix))
            .filter(|url| official_repo(url))
        else {
            continue;
        };
        // Replacement affects the whole source. Projects also using e.g.
        // the upstream CLI from that commit need a full Git checkout.
        if !SDK_CRATES.contains(&package.name.as_str())
            || !dir.join(&package.name).join(CHECKSUMS).is_file()
        {
            return Ok(());
        }
        repo = Some(url);
    }
    if let Some(repo) = repo {
        for value in [
            format!(
                "source.velalab-canopus.git={}",
                serde_json::to_string(repo)?
            ),
            format!("source.velalab-canopus.rev=\"{commit}\""),
            "source.velalab-canopus.replace-with=\"velalab-sdk\"".into(),
            format!(
                "source.velalab-sdk.directory={}",
                serde_json::to_string(&dir)?
            ),
        ] {
            cmd.arg("--config").arg(value);
        }
    }
    Ok(())
}
