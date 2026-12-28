//! One immutable npm installation per Toolkit version. Project dependencies,
//! lockfiles and scripts stay with their original workspace.
use super::{TOOL, check_version, dependency, locked, node_module, package, read_toolkit};
use crate::{paths, process};
use anyhow::{Context, Result, ensure};
use node_semver::{Range, Version};
use std::{
    fs,
    path::{Path, PathBuf},
};

const STAMP: &str = ".velalab-toolkit";

fn home() -> Result<PathBuf> {
    Ok(paths::app_data()?.join("toolchains/quickapp"))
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

fn requirement(project: Option<&Path>, version: Option<&str>) -> Result<Range> {
    let spec = match project {
        Some(root) => {
            let pkg = package(root)?;
            let declared = dependency(&pkg, TOOL);
            ensure!(
                !declared.is_some_and(|s| s.starts_with("file:") || s.starts_with("workspace:")),
                "该工程指定本地 {TOOL}，请在工程中安装相应依赖"
            );
            if let Some(want) = version {
                check_version(root, &pkg, TOOL, want)?;
                Some(want.to_owned())
            } else {
                locked(root, TOOL)?.or_else(|| declared.map(str::to_owned))
            }
        }
        None => version.map(str::to_owned),
    };
    Range::parse(spec.as_deref().unwrap_or("*")).context("AIoT Toolkit 版本约束无效")
}

pub(super) fn resolve(project: Option<&Path>, version: Option<&str>) -> Result<Option<PathBuf>> {
    let installed = versions()?;
    if installed.is_empty() {
        return Ok(None);
    }
    let range = requirement(project, version)?;
    for id in installed {
        if range.satisfies(&Version::parse(&id)?) {
            return Ok(Some(home()?.join(id).join("node_modules").join(TOOL)));
        }
    }
    Ok(None)
}

pub async fn install(project: Option<&Path>, version: Option<&str>, update: bool) -> Result<()> {
    if let Some(v) = version {
        Version::parse(v).context("请指定完整的 Toolkit 版本，如 quickapp@2.0.5")?;
    }
    if let Some(root) = project {
        // A project-local npm install may bring its own Toolkit. Do not
        // download a duplicate before the developer resolves those packages.
        let missing = super::check_deps(root, &package(root)?);
        ensure!(missing.is_empty(), "{}", missing.join("\n"));
        if node_module(root, TOOL).is_some() {
            ensure!(
                !update,
                "工程已指定本地工具。如需更新受管版本，请只选择 quickapp 类型并省略工程路径"
            );
            return Ok(());
        }
    }
    let base = home()?;
    if update {
        ensure!(
            !versions()?.is_empty(),
            "尚无受管 AIoT Toolkit，请先安装共享工具链"
        );
    }
    let wanted = requirement(project, version)?;
    fs::create_dir_all(&base)?;
    let _lock = paths::writer(&paths::absolute(&base)?)?;
    if (!update || version.is_some()) && resolve(project, version)?.is_some() {
        return Ok(());
    }
    let npm = process::find("npm").context("请先安装 Node.js 与 npm")?;
    let stage = tempfile::tempdir_in(&base)?;
    let pkg = serde_json::json!({"private":true,"dependencies":{(TOOL):wanted.to_string()}});
    fs::write(stage.path().join("package.json"), serde_json::to_vec(&pkg)?)?;
    let mut cmd = process::command(&npm, stage.path());
    cmd.args(["install", "--no-audit", "--no-fund", "--global=false"]);
    process::run(cmd, "安装共享 AIoT Toolkit", 1200).await?;
    let toolkit = read_toolkit(&stage.path().join("node_modules").join(TOOL))?;
    let id = Version::parse(&toolkit.version)?;
    ensure!(
        wanted.satisfies(&id),
        "npm 返回的 {TOOL} {id} 不符合 {wanted}"
    );
    let id = id.to_string();
    let dest = base.join(&id);
    if dest.try_exists()? {
        ensure!(
            versions()?.contains(&id),
            "目录 {} 已存在，未覆盖",
            dest.display()
        );
        return Ok(());
    }
    fs::write(stage.path().join(STAMP), &id)?;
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
    fs::remove_dir_all(&dir).with_context(|| format!("移除 {}", dir.display()))
}
