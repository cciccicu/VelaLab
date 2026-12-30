//! Cache the original OTA under the release filename. Each release pins its own URL.
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::NamedTempFile;

pub(crate) mod catalog;
pub(crate) mod layout;

#[derive(Debug, serde::Serialize)]
pub struct Firmware {
    pub version: &'static str,
    pub url: &'static str,
    pub quick_app_note: Option<QuickAppNote>,
    #[serde(skip)]
    pub(crate) layout: &'static layout::Layout,
}

/// Only a verified firmware revision can disable a quick-app operation.
#[derive(Debug, Clone, Copy, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickAppNote {
    NoService,
    LaunchCrash,
}

impl std::fmt::Display for QuickAppNote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoService => write!(
                f,
                "固件未提供可用的快应用服务，无法查询、安装、卸载或启动快应用"
            ),
            Self::LaunchCrash => write!(
                f,
                "固件初始化快应用界面时会崩溃重启，已禁用快应用启动命令。仍可查询、安装或卸载快应用"
            ),
        }
    }
}

// An existing cache entry is read in place. New downloads stay private
// until the OTA importer has successfully consumed them.
pub(super) fn fetch(cache: &Path, url: &str) -> Result<(PathBuf, Option<NamedTempFile>)> {
    let name = url
        .rsplit_once('/')
        .map(|(_, name)| name)
        .filter(|name| !name.is_empty())
        .context("固件地址缺少文件名")?;
    let path = cache.join(name);
    if path.try_exists()? {
        ensure!(path.is_file(), "固件缓存不是文件 {}", path.display());
        return Ok((path, None));
    }

    fs::create_dir_all(cache).with_context(|| format!("创建固件缓存 {}", cache.display()))?;
    let tmp = NamedTempFile::new_in(cache)?;
    let mut cmd = Command::new("curl");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    // Pass a file handle so curl never has to encode a Windows cache path.
    let output = cmd
        .args([
            "-q",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--connect-timeout",
            "30",
            "--max-time",
            "1800",
            url,
        ])
        .stdout(tmp.as_file().try_clone()?)
        .output()
        .context("下载固件需要 curl")?;
    ensure!(
        output.status.success(),
        "下载 {name} 失败（{}）{}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok((path, Some(tmp)))
}
