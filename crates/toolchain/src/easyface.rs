//! Local EasyFace distributions are selected by the Windows file version of Compiler.exe.
use crate::{Source, ToolchainStatus, paths, status, windows};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};
use walkdir::WalkDir;

const COMPILER: &str = "Compiler.exe";
const STAMP: &str = ".velalab-easyface";

fn home() -> Result<PathBuf> {
    Ok(velalab_paths::toolchains()?.join("easyface"))
}

/// Only directories published by the importer can be selected or removed.
pub fn versions() -> Result<Vec<String>> {
    let base = home()?;
    if !base.try_exists()? {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for entry in fs::read_dir(base)? {
        let entry = entry?;
        let Some(id) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !entry.file_type()?.is_dir() || id.starts_with('.') {
            continue;
        }
        let stamp = entry.path().join(STAMP);
        if stamp.try_exists()? && fs::read_to_string(stamp)?.trim() == id {
            let parts = id
                .split('.')
                .map(str::parse::<u16>)
                .collect::<Result<Vec<_>, _>>()?;
            found.push((parts, id));
        }
    }
    found.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    Ok(found.into_iter().map(|(_, id)| id).collect())
}

fn inspect(source: Source, path: &Path, version: Option<&str>) -> Result<ToolchainStatus> {
    let mut missing = Vec::new();
    if !cfg!(windows) {
        missing.push("EasyFace Compiler.exe 只支持 Windows 原生运行".into());
    }
    if !path.is_file()
        || !path
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case(COMPILER))
    {
        missing.push(format!("找不到 Compiler.exe 文件 {}", path.display()));
        return Ok(status(source, None, None, missing));
    }
    let actual = paths::absolute(path)?;
    #[cfg(windows)]
    if !windows::is_executable(&actual) {
        missing.push(format!(
            "不是有效的 Windows 可执行文件 {}",
            actual.display()
        ));
    }
    let installed = windows::file_version(&actual);
    if let Some(want) = version
        && installed.as_deref() != Some(want)
    {
        missing.push(format!(
            "需要 EasyFace {want}，所选 Compiler.exe 的版本为 {}",
            installed.as_deref().unwrap_or("未知")
        ));
    }
    Ok(status(source, Some(actual), installed, missing))
}

pub fn check(version: Option<&str>, path: Option<&Path>) -> Result<ToolchainStatus> {
    let mut result = if let Some(path) = path {
        inspect(Source::External, path, version)?
    } else {
        let Some(id) = versions()?
            .into_iter()
            .find(|id| version.is_none_or(|v| id == v))
        else {
            let spec = version.map(|v| format!("@{v}")).unwrap_or_default();
            return Ok(status(
                Source::Managed,
                None,
                None,
                vec![format!("未安装受管 EasyFace{spec}")],
            ));
        };
        inspect(
            Source::Managed,
            &home()?.join(&id).join(COMPILER),
            Some(&id),
        )?
    };
    if let Some(path) = &result.path
        && let Err(e) = guard(path)
    {
        result.missing.push(format!("{e:#}"));
        result.ready = false;
    }
    Ok(result)
}

pub async fn install(version: Option<&str>, source: &Path) -> Result<ToolchainStatus> {
    let version = version.map(str::to_owned);
    let source = source.to_owned();
    tokio::task::spawn_blocking(move || import(version.as_deref(), &source)).await?
}

fn import(version: Option<&str>, source: &Path) -> Result<ToolchainStatus> {
    let source = paths::absolute(source)?;
    ensure!(
        source.is_dir(),
        "EasyFace 导入源应为包含 Compiler.exe 的目录"
    );
    let compiler = inspect(Source::External, &source.join(COMPILER), version)?;
    ensure!(compiler.ready, "{}", compiler.missing.join("；"));
    let id = compiler
        .version
        .context("无法读取 Compiler.exe 的文件版本，不能按版本导入")?;
    let base = home()?;
    fs::create_dir_all(&base)?;
    let base = paths::absolute(&base)?;
    ensure!(
        !base.starts_with(&source),
        "EasyFace 源目录不能包含受管工具目录"
    );
    let _lock = paths::writer(&base)?;
    let dest = base.join(&id);
    ensure!(
        !dest.try_exists()?,
        "目录 {} 已存在，未覆盖。若要重新导入，请先移除该版本",
        dest.display()
    );
    let stage = tempfile::tempdir_in(&base)?;
    for entry in WalkDir::new(&source).min_depth(1) {
        let entry = entry?;
        // Preserve the distribution's relative paths without enabling automatic device uploads.
        if entry.file_name().eq_ignore_ascii_case("adb.exe") {
            continue;
        }
        let to = stage.path().join(entry.path().strip_prefix(&source)?);
        if entry.file_type().is_dir() {
            fs::create_dir(&to)?;
        } else {
            ensure!(
                entry.file_type().is_file(),
                "无法导入链接或特殊文件 {}",
                entry.path().display()
            );
            fs::copy(entry.path(), &to)
                .with_context(|| format!("复制 {}", entry.path().display()))?;
        }
    }
    fs::write(stage.path().join(STAMP), &id)?;
    fs::rename(stage.path(), &dest)
        .with_context(|| format!("保存 EasyFace 到 {}", dest.display()))?;
    let _ = stage.keep();
    Ok(status(
        Source::Managed,
        Some(dest.join(COMPILER)),
        Some(id),
        vec![],
    ))
}

pub fn remove(version: &str) -> Result<()> {
    let base = home()?;
    let _lock = paths::writer(&paths::absolute(&base)?)?;
    ensure!(
        versions()?.iter().any(|v| v == version),
        "未安装受管 EasyFace {version}"
    );
    let dir = base.join(version);
    fs::remove_dir_all(&dir).with_context(|| format!("移除 {}", dir.display()))
}

/// The compiler can upload automatically when adb.exe is beside it. Do not
/// rename or remove a user's tools. Repeat this check immediately before launch.
pub fn guard(path: &Path) -> Result<()> {
    let dir = path.parent().context("编译器路径无效")?;
    for entry in std::fs::read_dir(dir)? {
        ensure!(
            !entry?.file_name().eq_ignore_ascii_case("adb.exe"),
            "{} 中存在 adb.exe，Compiler.exe 可能自动上传表盘。请导入受管副本或使用不含 adb.exe 的编译器目录",
            dir.display()
        );
    }
    Ok(())
}
