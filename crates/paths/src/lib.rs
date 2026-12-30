//! User data is independent of the installation directory and Cargo profile.
use anyhow::{Context, Result, ensure};
use std::{env, path::PathBuf};

pub fn home() -> Result<PathBuf> {
    if let Some(value) = env::var_os("VELALAB_HOME") {
        let path = PathBuf::from(value);
        ensure!(path.is_absolute(), "VELALAB_HOME 必须是绝对路径");
        return Ok(path);
    }
    #[cfg(windows)]
    let base = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|path| path.join("AppData/Local")));
    #[cfg(not(windows))]
    let base = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::home_dir().map(|path| path.join(".local/share")));
    Ok(base
        .filter(|p| p.is_absolute())
        .context("无法确定用户数据目录")?
        .join("velalab"))
}

pub fn instances() -> Result<PathBuf> {
    Ok(home()?.join("instances"))
}

pub fn firmware_cache() -> Result<PathBuf> {
    Ok(home()?.join("cache/firmware"))
}

pub fn toolchains() -> Result<PathBuf> {
    Ok(home()?.join("toolchains"))
}
