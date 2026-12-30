//! Each managed version owns its Toolkit and JSC. npm only runs here, never
//! in a user project or an explicitly selected external toolchain.
use super::{JSC, TOOL, jsc_binary, json, read_toolkit};
use anyhow::{Context, Result, ensure};
use node_semver::Version;
use std::{
    fs,
    path::{Path, PathBuf},
};
use velalab_toolchain::{paths, process};

const STAMP: &str = ".velalab-toolkit";
const DEFAULT_VERSION: &str = "2.0.5";
const JSC_VERSION: &str = "1.0.8";

fn home() -> Result<PathBuf> {
    Ok(velalab_paths::toolchains()?.join("quickapp"))
}

pub fn versions() -> Result<Vec<String>> {
    let dir = home()?;
    if !dir.try_exists()? {
        return Ok(Vec::new());
    }
    let mut versions = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(id) = name.to_str() else { continue };
        if !entry.file_type()?.is_dir() || id.starts_with('.') {
            continue;
        }
        let stamp = entry.path().join(STAMP);
        if stamp.try_exists()? && fs::read_to_string(stamp)?.trim() == id {
            let version = Version::parse(id)?;
            ensure!(
                version.to_string() == id,
                "共享 Toolkit 版本目录名无效 {id}"
            );
            versions.push(version);
        }
    }
    versions.sort_unstable_by(|a, b| b.cmp(a));
    Ok(versions.into_iter().map(|v| v.to_string()).collect())
}

fn exact(id: &str) -> Result<()> {
    ensure!(
        Version::parse(id).is_ok_and(|v| v.to_string() == id),
        "请指定完整的 Toolkit 版本，如 quickapp@2.0.5"
    );
    Ok(())
}

pub(super) fn resolve(version: Option<&str>) -> Result<Option<PathBuf>> {
    if let Some(id) = version {
        exact(id)?;
    }
    let base = home()?;
    Ok(versions()?
        .into_iter()
        .find(|id| version.is_none_or(|want| want == id))
        .map(|id| base.join(id).join("node_modules").join(TOOL)))
}

async fn install_packages(root: &Path, version: &str) -> Result<()> {
    let modules = root.join("node_modules");
    let jsc = modules.join(JSC);
    let manifest = jsc.join("package.json");
    let executable = process::executable(&jsc_binary(&jsc));
    let toolkit = modules.join(TOOL);
    let toolkit_ok = read_toolkit(&toolkit).is_ok_and(|(_, v)| v == version);
    let jsc_ok = executable && json(&manifest).is_ok_and(|m| m["version"] == JSC_VERSION);
    if toolkit_ok && jsc_ok {
        return Ok(());
    }
    let npm = process::find("npm").context("请先安装 Node.js 与 npm")?;
    // npm may treat a damaged package as current when its version still matches.
    for (dir, ok) in [(&toolkit, toolkit_ok), (&jsc, jsc_ok)] {
        if !ok && dir.is_dir() {
            fs::remove_dir_all(dir).with_context(|| format!("移除损坏的 {}", dir.display()))?;
        }
    }
    let mut cmd = process::command(&npm, root);
    cmd.args([
        "install",
        "--no-audit",
        "--no-fund",
        "--global=false",
        "--save-exact",
    ])
    .arg(format!("{TOOL}@{version}"))
    .arg(format!("{JSC}@{JSC_VERSION}"));
    process::run(cmd, "安装共享 AIoT Toolkit", 1200).await?;
    ensure!(
        process::executable(&jsc_binary(&jsc)),
        "安装的 {JSC} 缺少当前系统的编译程序"
    );
    let (_, actual) = read_toolkit(&modules.join(TOOL))?;
    ensure!(
        actual == version,
        "npm 返回的 {TOOL} {actual} 不符合 {version}"
    );
    Ok(())
}

pub async fn install(version: Option<&str>, update: bool) -> Result<()> {
    let base = home()?;
    fs::create_dir_all(&base)?;
    let _lock = paths::writer(&paths::absolute(&base)?)?;
    let installed = versions()?;
    ensure!(
        !update || !installed.is_empty(),
        "尚无受管 AIoT Toolkit，请先安装共享工具链"
    );
    let latest;
    let id = match version {
        Some(id) => id,
        None if update => {
            let npm = process::find("npm").context("请先安装 Node.js 与 npm")?;
            let mut cmd = process::command(&npm, &base);
            cmd.args(["view", TOOL, "version"]);
            latest = process::query(cmd, "查询 AIoT Toolkit 版本", 120).await?;
            latest.trim()
        }
        None => installed
            .first()
            .map(String::as_str)
            .unwrap_or(DEFAULT_VERSION),
    };
    exact(id)?;
    let dest = base.join(id);
    let version_lock = paths::version_lock(&dest)?;
    version_lock
        .try_lock()
        .with_context(|| format!("Toolkit {id} 正在构建中"))?;
    if installed.iter().any(|v| v == id) {
        return install_packages(&dest, id).await;
    }
    ensure!(
        !dest.try_exists()?,
        "目录 {} 已存在，未覆盖",
        dest.display()
    );
    let stage = tempfile::tempdir_in(&base)?;
    fs::write(stage.path().join("package.json"), r#"{"private":true}"#)?;
    install_packages(stage.path(), id).await?;
    fs::write(stage.path().join(STAMP), id)?;
    fs::rename(stage.path(), &dest).with_context(|| format!("保存 {}", dest.display()))?;
    let _ = stage.keep();
    Ok(())
}

pub fn remove(version: &str) -> Result<()> {
    let base = home()?;
    let _lock = paths::writer(&paths::absolute(&base)?)?;
    ensure!(
        versions()?.iter().any(|v| v == version),
        "未安装受管 AIoT Toolkit {version}"
    );
    let dir = base.join(version);
    let version_lock = paths::version_lock(&dir)?;
    version_lock
        .try_lock()
        .with_context(|| format!("Toolkit {version} 正在构建中"))?;
    fs::remove_dir_all(&dir).with_context(|| format!("移除 {}", dir.display()))
}
