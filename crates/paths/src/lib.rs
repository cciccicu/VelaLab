//! User data is independent of the installation directory and Cargo profile.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    env, fs, io,
    path::{Component, Path, PathBuf},
};

/// Persistent cross-client configuration stored outside the user data directory.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_dir: Option<PathBuf>,
}

/// Resolved user data directory state for display in CLI and desktop settings.
#[derive(Debug, Clone, Serialize)]
pub struct HomeStatus {
    pub current: PathBuf,
    pub default: PathBuf,
    pub configured: Option<PathBuf>,
    pub env_override: Option<PathBuf>,
    pub config_file: PathBuf,
}

/// Result of moving or switching the configured user data directory.
#[derive(Debug, Clone, Serialize)]
pub struct MoveHomeReport {
    pub previous: PathBuf,
    pub current: PathBuf,
    pub migrated: bool,
    pub method: String,
    pub config_file: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cleanup_error: Option<String>,
}

/// The macOS app bundle may carry libexec/ inside Contents/Resources/ (so it keeps
/// working under Gatekeeper App Translocation or when dragged to /Applications) or
/// sit beside bin/ and libexec/ in a workspace build.
pub fn installation_root(executable: &Path) -> Result<PathBuf> {
    let dir = executable.parent().context("无法确定程序目录")?;
    if cfg!(target_os = "macos") && dir.ends_with("Contents/MacOS") {
        let bundled = dir
            .parent()
            .map(|contents| contents.join("Resources"))
            .filter(|resources| resources.join("libexec").is_dir());
        if let Some(root) = bundled {
            return Ok(root);
        }
        let sibling = dir
            .ancestors()
            .nth(3)
            .context("无法确定 VelaLab 根目录")?;
        if !sibling.join("libexec").is_dir()
            && executable
                .to_string_lossy()
                .contains("/AppTranslocation/")
        {
            bail!(
                "macOS Gatekeeper 已将应用隔离运行（App Translocation），无法访问同级 libexec 目录。\
                 请在终端执行 `xattr -dr com.apple.quarantine \"VelaLab Emulator UI.app\"` 后重新打开。"
            );
        }
        return Ok(sibling.to_path_buf());
    }
    dir.parent()
        .map(Path::to_path_buf)
        .context("无法确定 VelaLab 根目录")
}

/// Platform-standard configuration file path, kept outside `default_home()`.
pub fn config_file() -> Result<PathBuf> {
    #[cfg(windows)]
    let base = env::var_os("APPDATA")
        .map(PathBuf::from)
        .filter(|p| {
            !p.file_name()
                .is_some_and(|s| s.to_string_lossy().starts_with("#!sandbox."))
        })
        .or_else(|| env::home_dir().map(|path| path.join("AppData/Roaming")));
    #[cfg(target_os = "macos")]
    let base = env::home_dir().map(|path| path.join("Library/Preferences"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::home_dir().map(|path| path.join(".config")));
    Ok(base
        .filter(|p| p.is_absolute())
        .context("无法确定全局配置目录")?
        .join("velalab")
        .join("config.json"))
}

/// Platform default user data directory (ignoring `VELALAB_HOME` and `config.json`).
pub fn default_home() -> Result<PathBuf> {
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

pub fn read_config() -> Result<GlobalConfig> {
    read_config_from(&config_file()?)
}

pub fn write_config(config: &GlobalConfig) -> Result<()> {
    write_config_to(&config_file()?, config)
}

fn read_config_from(path: &Path) -> Result<GlobalConfig> {
    match fs::read_to_string(path) {
        Ok(text) => {
            let config: GlobalConfig = serde_json::from_str(&text)
                .with_context(|| format!("解析全局配置失败：{}", path.display()))?;
            if let Some(dir) = &config.data_dir {
                ensure!(
                    dir.is_absolute(),
                    "全局配置中的 data_dir 必须是绝对路径：{}",
                    dir.display()
                );
            }
            Ok(config)
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(GlobalConfig::default()),
        Err(err) => Err(err).with_context(|| format!("读取全局配置失败：{}", path.display())),
    }
}

fn write_config_to(path: &Path, config: &GlobalConfig) -> Result<()> {
    if let Some(dir) = &config.data_dir {
        ensure!(
            dir.is_absolute(),
            "data_dir 必须是绝对路径：{}",
            dir.display()
        );
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("创建配置目录失败：{}", parent.display()))?;
    }
    let body = serde_json::to_string_pretty(config)? + "\n";
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    fs::write(&tmp, body).with_context(|| format!("写入临时配置失败：{}", tmp.display()))?;
    if let Err(err) = fs::rename(&tmp, path) {
        // On Windows, fs::rename may fail if target exists across certain filesystems.
        if path.exists() {
            let _ = fs::remove_file(path);
            fs::rename(&tmp, path).with_context(|| {
                let _ = fs::remove_file(&tmp);
                format!("更新全局配置失败：{} ({err})", path.display())
            })?;
        } else {
            let _ = fs::remove_file(&tmp);
            return Err(err).with_context(|| format!("更新全局配置失败：{}", path.display()));
        }
    }
    Ok(())
}

pub fn home_status() -> Result<HomeStatus> {
    let config_path = config_file()?;
    let default = default_home()?;
    let configured = read_config_from(&config_path)?.data_dir;
    let env_override = match env::var_os("VELALAB_HOME") {
        Some(value) => {
            let path = PathBuf::from(value);
            ensure!(path.is_absolute(), "VELALAB_HOME 必须是绝对路径");
            Some(path)
        }
        None => None,
    };
    let current = env_override
        .clone()
        .or_else(|| configured.clone())
        .unwrap_or_else(|| default.clone());
    Ok(HomeStatus {
        current,
        default,
        configured,
        env_override,
        config_file: config_path,
    })
}

pub fn home() -> Result<PathBuf> {
    if let Some(value) = env::var_os("VELALAB_HOME") {
        let path = PathBuf::from(value);
        ensure!(path.is_absolute(), "VELALAB_HOME 必须是绝对路径");
        return Ok(path);
    }
    if let Some(configured) = read_config()?.data_dir {
        return Ok(configured);
    }
    default_home()
}

/// Move or switch the configured user data directory.
/// Callers must verify no simulator instances are running before calling with `migrate = true`.
pub fn move_home(destination: &Path, migrate: bool) -> Result<MoveHomeReport> {
    ensure!(
        env::var_os("VELALAB_HOME").is_none(),
        "当前会话设置了 VELALAB_HOME 环境变量，请先取消后再修改全局数据目录"
    );
    let config_path = config_file()?;
    let default = default_home()?;
    move_home_with(&config_path, &default, destination, migrate)
}

fn move_home_with(
    config_path: &Path,
    default: &Path,
    destination: &Path,
    migrate: bool,
) -> Result<MoveHomeReport> {
    ensure!(
        destination.is_absolute(),
        "目标数据目录必须是绝对路径：{}",
        destination.display()
    );
    let mut config = read_config_from(config_path)?;
    let source = config
        .data_dir
        .clone()
        .unwrap_or_else(|| default.to_path_buf());
    let norm_src = normalize_path(&source);
    let norm_dst = normalize_path(destination);
    let norm_default = normalize_path(default);

    if paths_equal(&norm_src, &norm_dst) {
        bail!("目标目录与当前数据目录相同：{}", norm_dst.display());
    }
    if is_descendant(&norm_dst, &norm_src) {
        bail!(
            "目标目录不能位于当前数据目录内部：{}",
            norm_dst.display()
        );
    }
    if is_descendant(&norm_src, &norm_dst) {
        bail!(
            "当前数据目录不能位于目标目录内部：{}",
            norm_dst.display()
        );
    }

    let next_configured = if paths_equal(&norm_dst, &norm_default) {
        None
    } else {
        Some(norm_dst.clone())
    };

    if !migrate || !source.exists() || dir_is_empty(&source)? {
        fs::create_dir_all(&norm_dst)
            .with_context(|| format!("创建目标数据目录失败：{}", norm_dst.display()))?;
        config.data_dir = next_configured;
        write_config_to(config_path, &config)?;
        return Ok(MoveHomeReport {
            previous: source,
            current: norm_dst,
            migrated: false,
            method: if migrate {
                "empty_source".into()
            } else {
                "switch_only".into()
            },
            config_file: config_path.to_path_buf(),
            cleanup_error: None,
        });
    }

    if norm_dst.exists() && !dir_is_empty(&norm_dst)? {
        bail!(
            "目标目录已存在且非空：{}。请选择空目录，或使用不迁移数据的仅切换模式",
            norm_dst.display()
        );
    }

    if let Some(parent) = norm_dst.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("创建上级目录失败：{}", parent.display()))?;
    }

    // Remove empty destination dir so atomic fs::rename can succeed on same volume.
    let removed_empty_dst = if norm_dst.exists() {
        fs::remove_dir(&norm_dst).is_ok()
    } else {
        false
    };

    if fs::rename(&source, &norm_dst).is_ok() {
        config.data_dir = next_configured;
        if let Err(err) = write_config_to(config_path, &config) {
            let _ = fs::rename(&norm_dst, &source);
            return Err(err);
        }
        return Ok(MoveHomeReport {
            previous: source,
            current: norm_dst,
            migrated: true,
            method: "rename".into(),
            config_file: config_path.to_path_buf(),
            cleanup_error: None,
        });
    }

    // Cross-volume fallback: recursive copy -> write config -> best-effort cleanup of old dir.
    if removed_empty_dst || !norm_dst.exists() {
        fs::create_dir_all(&norm_dst)
            .with_context(|| format!("创建目标数据目录失败：{}", norm_dst.display()))?;
    }
    if let Err(err) = copy_dir_recursive(&source, &norm_dst) {
        let _ = fs::remove_dir_all(&norm_dst);
        return Err(err).with_context(|| {
            format!(
                "复制数据到 {} 失败，原数据仍保留在 {}",
                norm_dst.display(),
                source.display()
            )
        });
    }
    config.data_dir = next_configured;
    write_config_to(config_path, &config)?;
    let cleanup_error = fs::remove_dir_all(&source)
        .err()
        .map(|err| format!("数据已复制并切换，但清理旧目录 {} 失败：{err}", source.display()));
    Ok(MoveHomeReport {
        previous: source,
        current: norm_dst,
        migrated: true,
        method: "copy".into(),
        config_file: config_path.to_path_buf(),
        cleanup_error,
    })
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn paths_equal(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

fn is_descendant(child: &Path, parent: &Path) -> bool {
    let mut cur = child.parent();
    while let Some(dir) = cur {
        if paths_equal(dir, parent) {
            return true;
        }
        cur = dir.parent();
    }
    false
}

fn dir_is_empty(path: &Path) -> Result<bool> {
    if !path.is_dir() {
        bail!("路径不是目录：{}", path.display());
    }
    Ok(fs::read_dir(path)
        .with_context(|| format!("读取目录失败：{}", path.display()))?
        .next()
        .is_none())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if file_type.is_symlink() {
            copy_symlink(&from, &to)?;
        } else if file_type.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if file_type.is_file() {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

fn copy_symlink(from: &Path, to: &Path) -> Result<()> {
    let target = fs::read_link(from)?;
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, to)?;
    }
    #[cfg(windows)]
    {
        if from.is_dir() {
            std::os::windows::fs::symlink_dir(target, to)?;
        } else {
            std::os::windows::fs::symlink_file(target, to)?;
        }
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_home_migrates_files_and_updates_config() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let config_path = temp.path().join("cfg/config.json");
        let default_dir = temp.path().join("default-home");
        let target_dir = temp.path().join("custom-home");
        fs::create_dir_all(default_dir.join("instances/lab10"))?;
        fs::write(default_dir.join("instances/lab10/state.txt"), "ok")?;

        let report = move_home_with(&config_path, &default_dir, &target_dir, true)?;
        assert!(report.migrated);
        assert_eq!(report.current, target_dir);
        assert!(!default_dir.exists());
        assert_eq!(
            fs::read_to_string(target_dir.join("instances/lab10/state.txt"))?,
            "ok"
        );
        assert_eq!(read_config_from(&config_path)?.data_dir, Some(target_dir.clone()));

        // Moving back to default clears `data_dir` in config.json.
        let back = move_home_with(&config_path, &default_dir, &default_dir, true)?;
        assert!(back.migrated);
        assert_eq!(read_config_from(&config_path)?.data_dir, None);
        assert_eq!(
            fs::read_to_string(default_dir.join("instances/lab10/state.txt"))?,
            "ok"
        );
        Ok(())
    }

    #[test]
    fn move_home_rejects_nested_and_non_empty_targets() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let config_path = temp.path().join("cfg/config.json");
        let default_dir = temp.path().join("default-home");
        fs::create_dir_all(&default_dir)?;
        fs::write(default_dir.join("a.txt"), "1")?;

        let nested = default_dir.join("sub");
        assert!(move_home_with(&config_path, &default_dir, &nested, true).is_err());

        let existing = temp.path().join("existing");
        fs::create_dir_all(&existing)?;
        fs::write(existing.join("b.txt"), "2")?;
        assert!(move_home_with(&config_path, &default_dir, &existing, true).is_err());

        // Switch-only mode accepts existing non-empty directory.
        let switched = move_home_with(&config_path, &default_dir, &existing, false)?;
        assert!(!switched.migrated);
        assert_eq!(switched.method, "switch_only");
        assert_eq!(read_config_from(&config_path)?.data_dir, Some(existing));
        Ok(())
    }
}
