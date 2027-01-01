//! User data is independent of the installation directory and Cargo profile.
use anyhow::{Context, Result, ensure};
use std::{
    env,
    path::{Path, PathBuf},
};

/// The macOS app bundle sits beside bin/ and libexec/ in the installation.
pub fn installation_root(executable: &Path) -> Result<&Path> {
    let dir = executable.parent().context("无法确定程序目录")?;
    if cfg!(target_os = "macos") && dir.ends_with("Contents/MacOS") {
        dir.ancestors().nth(3)
    } else {
        dir.parent()
    }
    .context("无法确定 VelaLab 根目录")
}

pub fn home() -> Result<PathBuf> {
    if let Some(value) = env::var_os("VELALAB_HOME") {
        let path = PathBuf::from(value);
        ensure!(path.is_absolute(), "VELALAB_HOME 必须是绝对路径");
        return Ok(path);
    }
    #[cfg(windows)]
    let base = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        // Windows app containers virtualize LocalAppData per process. Keep
        // the same user data root as the installed host. OS permissions apply.
        .filter(|p| {
            !p.file_name()
                .is_some_and(|s| s.to_string_lossy().starts_with("#!sandbox."))
        })
        .or_else(|| env::home_dir().map(|path| path.join("AppData/Local")));
    #[cfg(target_os = "macos")]
    let base = env::home_dir().map(|path| path.join("Library/Application Support"));
    #[cfg(not(any(windows, target_os = "macos")))]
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
