//! Cache the original OTA under the release filename. Each preset pins its own URL.
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::NamedTempFile;

pub(crate) fn fetch(cache: &Path, url: &str) -> Result<PathBuf> {
    let name = url
        .rsplit_once('/')
        .map(|(_, name)| name)
        .filter(|name| !name.is_empty())
        .context("固件地址缺少文件名")?;
    let path = cache.join(name);
    if path.try_exists()? {
        ensure!(path.is_file(), "固件缓存不是文件 {}", path.display());
        return Ok(path);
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
    ensure!(tmp.as_file().metadata()?.len() > 0, "固件 {name} 为空");
    tmp.persist(&path)
        .with_context(|| format!("保存固件 {}", path.display()))?;
    Ok(path)
}
