//! Host environment checks and process controls shared by build providers.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub mod aiot;
pub mod cargo;
pub mod paths;
pub mod process;
mod windows;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolchainStatus {
    pub ready: bool,
    pub version: Option<String>,
    pub path: Option<PathBuf>,
    pub missing: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canopus: Option<CanopusDetails>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanopusTool {
    pub path: PathBuf,
    pub version: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CanopusDetails {
    pub sdk_commit: Option<String>,
    #[serde(default)]
    pub sdk_versions: Vec<String>,
    /// Available before choosing a template. A module's actual build plan
    /// may be smaller, particularly for portable modules.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sdk_target_ids: Vec<String>,
    pub canopus_abi: String,
    pub tools: BTreeMap<String, CanopusTool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rust_target: Option<String>,
}

impl CanopusDetails {
    pub fn tool(&self, key: &str) -> Result<&Path> {
        self.tools
            .get(key)
            .map(|tool| tool.path.as_path())
            .with_context(|| format!("缺少已确认的 Canopus 工具 {key}"))
    }
}

pub fn status(
    path: Option<PathBuf>,
    version: Option<String>,
    missing: Vec<String>,
) -> ToolchainStatus {
    ToolchainStatus {
        ready: missing.is_empty(),
        path,
        version,
        missing,
        canopus: None,
    }
}

pub fn easyface(version: Option<&str>, path: Option<&Path>) -> Result<ToolchainStatus> {
    let mut missing = Vec::new();
    if !cfg!(windows) {
        missing.push("EasyFace Compiler.exe 只支持 Windows 原生运行".into());
    }
    let Some(path) = path else {
        missing.push("请显式提供合法取得的 Compiler.exe 路径".into());
        return Ok(status(None, None, missing));
    };
    if !path.is_file()
        || !path
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("Compiler.exe"))
    {
        missing.push(format!("找不到 Compiler.exe 文件 {}", path.display()));
        return Ok(status(None, None, missing));
    }
    let actual = paths::absolute(path)?;
    #[cfg(windows)]
    if !windows::is_executable(&actual) {
        missing.push(format!(
            "不是有效的 Windows 可执行文件 {}",
            actual.display()
        ));
    }
    if let Err(e) = guard_easyface(&actual) {
        missing.push(format!("{e:#}"));
    }
    let installed = windows::file_version(&actual);
    if let Some(want) = version
        && installed.as_deref() != Some(want)
    {
        missing.push(format!(
            "无法确认所需 Compiler.exe 版本 {want}，请检查文件版本"
        ));
    }
    Ok(status(Some(actual), installed, missing))
}

/// The compiler can upload automatically when adb.exe is beside it. Do not
/// rename or remove a user's tools. Repeat this check immediately before launch.
pub fn guard_easyface(path: &Path) -> Result<()> {
    let dir = path.parent().context("编译器路径无效")?;
    for entry in std::fs::read_dir(dir)? {
        ensure!(
            !entry?.file_name().eq_ignore_ascii_case("adb.exe"),
            "Compiler.exe 同目录存在 adb.exe，可能自动上传；请提供不含 adb.exe 的独立编译器目录"
        );
    }
    Ok(())
}
