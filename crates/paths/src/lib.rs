//! User data is independent of the installation directory and Cargo profile.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    env,
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
    time::SystemTime,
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

    ensure!(
        !is_root_dir(&norm_dst),
        "目标数据目录不能是磁盘或文件系统根目录：{}。请指定专用子目录（例如在盘符下新建 velalab 文件夹）",
        norm_dst.display()
    );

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

    if migrate && norm_dst.exists() && !dir_is_empty(&norm_dst)? {
        bail!(
            "目标目录已存在且非空：{}。请选择空目录，或使用不迁移数据的仅切换模式",
            norm_dst.display()
        );
    }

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

    if let Some(parent) = norm_dst.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("创建上级目录失败：{}", parent.display()))?;
    }

    let dst_existed_empty = norm_dst.exists();
    // Remove empty destination dir so atomic fs::rename can succeed on same volume.
    if dst_existed_empty {
        fs::remove_dir(&norm_dst).with_context(|| {
            format!(
                "目标空目录 {} 当前无法移动替换，请关闭占用该目录的程序后重试",
                norm_dst.display()
            )
        })?;
    }

    match fs::rename(&source, &norm_dst) {
        Ok(()) => {
            config.data_dir = next_configured;
            if let Err(err) = write_config_to(config_path, &config) {
                let _ = fs::rename(&norm_dst, &source);
                if dst_existed_empty {
                    let _ = fs::create_dir(&norm_dst);
                }
                return Err(err);
            }
            let cleanup_error = relocate_official_vvds(&norm_src, &norm_dst).err().map(|e| {
                format!("数据目录已移动，但更新官方模拟器路径失败：{e:#}")
            });
            return Ok(MoveHomeReport {
                previous: source,
                current: norm_dst,
                migrated: true,
                method: "rename".into(),
                config_file: config_path.to_path_buf(),
                cleanup_error,
            });
        }
        Err(err) if is_cross_device(&err) => {}
        Err(err) => {
            if dst_existed_empty {
                let _ = fs::create_dir(&norm_dst);
            }
            return Err(err).with_context(|| {
                format!(
                    "移动数据目录 {} 到 {} 失败，请关闭占用目录中文件的终端、资源管理器或其它程序后重试",
                    source.display(),
                    norm_dst.display()
                )
            });
        }
    }

    copy_and_switch(
        config_path,
        &mut config,
        next_configured,
        &source,
        &norm_src,
        &norm_dst,
        dst_existed_empty,
    )
}

fn copy_and_switch(
    config_path: &Path,
    config: &mut GlobalConfig,
    next_configured: Option<PathBuf>,
    source: &Path,
    norm_src: &Path,
    norm_dst: &Path,
    dst_existed_empty: bool,
) -> Result<MoveHomeReport> {
    if !norm_dst.exists() {
        fs::create_dir_all(norm_dst)
            .with_context(|| format!("创建目标数据目录失败：{}", norm_dst.display()))?;
    }
    if let Err(err) = copy_dir_recursive(source, norm_dst, norm_src, norm_dst, 0) {
        if dst_existed_empty {
            let _ = clear_dir_contents(norm_dst);
        } else {
            let _ = remove_dir_all_writable(norm_dst);
        }
        return Err(err).with_context(|| {
            format!(
                "复制数据到 {} 失败，原数据仍保留在 {}",
                norm_dst.display(),
                source.display()
            )
        });
    }

    let mut warnings = Vec::new();
    if let Err(err) = refresh_firmware_receipts(norm_src, norm_dst) {
        warnings.push(format!("更新固件缓存所有权记录失败：{err:#}"));
    }
    if let Err(err) = relocate_official_vvds(norm_src, norm_dst) {
        warnings.push(format!("更新官方模拟器路径失败：{err:#}"));
    }

    config.data_dir = next_configured;
    write_config_to(config_path, config)?;
    if let Err(err) = remove_dir_all_writable(source) {
        warnings.push(format!(
            "数据已复制并切换，但清理旧目录 {} 失败：{err}",
            source.display()
        ));
    }
    let cleanup_error = (!warnings.is_empty()).then(|| warnings.join("；"));
    Ok(MoveHomeReport {
        previous: source.to_path_buf(),
        current: norm_dst.to_path_buf(),
        migrated: true,
        method: "copy".into(),
        config_file: config_path.to_path_buf(),
        cleanup_error,
    })
}

fn is_root_dir(path: &Path) -> bool {
    path.parent().is_none()
}

fn is_cross_device(err: &io::Error) -> bool {
    if err.kind() == io::ErrorKind::CrossesDevices {
        return true;
    }
    #[cfg(windows)]
    if err.raw_os_error() == Some(17) {
        return true;
    }
    false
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

const MAX_COPY_DEPTH: usize = 64;
const SPARSE_COPY_THRESHOLD: u64 = 1024 * 1024;

fn copy_dir_recursive(
    src: &Path,
    dst: &Path,
    root_src: &Path,
    root_dst: &Path,
    depth: usize,
) -> Result<()> {
    ensure!(
        depth < MAX_COPY_DEPTH,
        "目录嵌套层级过深或存在循环链接：{}",
        src.display()
    );
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if file_type.is_symlink() {
            copy_symlink(&from, &to, root_src, root_dst, depth)?;
        } else if file_type.is_dir() {
            copy_dir_recursive(&from, &to, root_src, root_dst, depth + 1)?;
        } else if file_type.is_file() {
            copy_file_preserving(&from, &to)?;
        }
    }
    Ok(())
}

fn copy_file_preserving(from: &Path, to: &Path) -> Result<()> {
    let meta = fs::metadata(from)?;
    let len = meta.len();
    if len <= SPARSE_COPY_THRESHOLD {
        fs::copy(from, to)?;
        if let Ok(mtime) = meta.modified()
            && let Ok(file) = File::options().write(true).open(to)
        {
            let _ = file.set_modified(mtime);
        }
        return Ok(());
    }

    let mut reader = File::open(from)?;
    let mut writer = File::create(to)?;
    #[cfg(windows)]
    enable_sparse_if_supported(&writer);

    let mut buf = vec![0u8; 1024 * 1024];
    let mut pending_zeros = 0u64;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if buf[..n].iter().all(|&b| b == 0) {
            pending_zeros += n as u64;
        } else {
            if pending_zeros > 0 {
                writer.seek(SeekFrom::Current(pending_zeros as i64))?;
                pending_zeros = 0;
            }
            writer.write_all(&buf[..n])?;
        }
    }
    writer.set_len(len)?;
    writer.flush()?;
    if let Ok(mtime) = meta.modified() {
        let _ = writer.set_modified(mtime);
    }
    drop(writer);
    let _ = fs::set_permissions(to, meta.permissions());
    Ok(())
}

#[cfg(windows)]
fn enable_sparse_if_supported(file: &File) {
    use std::{os::windows::io::AsRawHandle, ptr};
    use windows_sys::Win32::System::{IO::DeviceIoControl, Ioctl::FSCTL_SET_SPARSE};

    let mut bytes = 0;
    // SAFETY: `file` is an open synchronous handle owned by the caller.
    // FSCTL_SET_SPARSE with null input sets the sparse attribute without writing data.
    unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            FSCTL_SET_SPARSE,
            ptr::null(),
            0,
            ptr::null_mut(),
            0,
            &mut bytes,
            ptr::null_mut(),
        );
    }
}

fn copy_symlink(
    from: &Path,
    to: &Path,
    root_src: &Path,
    root_dst: &Path,
    depth: usize,
) -> Result<()> {
    let target = fs::read_link(from)?;
    let rewritten = if target.is_absolute() {
        rewrite_path_prefix(&target, root_src, root_dst).unwrap_or(target)
    } else {
        target
    };
    #[cfg(unix)]
    {
        let _ = depth;
        std::os::unix::fs::symlink(rewritten, to)?;
        Ok(())
    }
    #[cfg(windows)]
    {
        let is_dir = fs::metadata(from).map(|m| m.is_dir()).unwrap_or(false);
        let res = if is_dir {
            std::os::windows::fs::symlink_dir(&rewritten, to)
        } else {
            std::os::windows::fs::symlink_file(&rewritten, to)
        };
        match res {
            Ok(()) => Ok(()),
            // Windows accounts without Developer Mode or Administrator privileges
            // get ERROR_PRIVILEGE_NOT_HELD (1314) when creating symlinks. Fall
            // back to copying the resolved target so cross-volume migration works.
            Err(err)
                if err.raw_os_error() == Some(1314)
                    || err.kind() == io::ErrorKind::PermissionDenied =>
            {
                match fs::metadata(from) {
                    Ok(meta) if meta.is_dir() => {
                        copy_dir_recursive(from, to, root_src, root_dst, depth + 1)
                    }
                    Ok(meta) if meta.is_file() => copy_file_preserving(from, to),
                    _ => Ok(()), // Skip dangling symlinks instead of aborting migration.
                }
            }
            Err(err) => Err(err.into()),
        }
    }
}

fn remove_dir_all_writable(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
            make_tree_writable(path);
            fs::remove_dir_all(path)
        }
        Err(err) => Err(err),
    }
}

fn clear_dir_contents(dir: &Path) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let ft = entry.file_type()?;
        if ft.is_dir() && !ft.is_symlink() {
            remove_dir_all_writable(&path)?;
        } else {
            if let Ok(meta) = fs::symlink_metadata(&path) {
                let mut perms = meta.permissions();
                if perms.readonly() {
                    perms.set_readonly(false);
                    let _ = fs::set_permissions(&path, perms);
                }
            }
            let _ = fs::remove_file(&path).or_else(|_| fs::remove_dir(&path));
        }
    }
    Ok(())
}

fn make_tree_writable(root: &Path) {
    let mut stack = vec![root.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(meta) = fs::symlink_metadata(&current) else {
            continue;
        };
        if !meta.file_type().is_symlink() {
            let mut perms = meta.permissions();
            if perms.readonly() {
                perms.set_readonly(false);
                let _ = fs::set_permissions(&current, perms);
            }
            if meta.is_dir()
                && let Ok(entries) = fs::read_dir(&current)
            {
                for entry in entries.flatten() {
                    stack.push(entry.path());
                }
            }
        }
    }
}

fn rewrite_path_prefix(path: &Path, old_prefix: &Path, new_prefix: &Path) -> Option<PathBuf> {
    let norm = normalize_path(path);
    let old_components: Vec<_> = old_prefix.components().collect();
    let path_components: Vec<_> = norm.components().collect();
    if path_components.len() < old_components.len() {
        return None;
    }
    for (a, b) in old_components.iter().zip(path_components.iter()) {
        let eq = {
            #[cfg(windows)]
            {
                a.as_os_str()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
            }
            #[cfg(not(windows))]
            {
                a == b
            }
        };
        if !eq {
            return None;
        }
    }
    let mut out = new_prefix.to_path_buf();
    for comp in &path_components[old_components.len()..] {
        out.push(comp.as_os_str());
    }
    Some(out)
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct FirmwareReceipt {
    sha256: String,
    volume: u64,
    file: u64,
    modified: SystemTime,
}

#[cfg(unix)]
fn file_identity(file: &File) -> io::Result<(u64, u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let m = file.metadata()?;
    Ok((m.dev(), m.ino(), m.nlink()))
}

#[cfg(windows)]
fn file_identity(file: &File) -> io::Result<(u64, u64, u64)> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    let mut m = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: `file` is owned and open for the duration of the call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut m) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((
        m.dwVolumeSerialNumber.into(),
        (u64::from(m.nFileIndexHigh) << 32) | u64::from(m.nFileIndexLow),
        m.nNumberOfLinks.into(),
    ))
}

/// Update managed firmware download ownership receipts after a cross-volume copy.
/// Only receipts that validly matched the source file before migration are updated,
/// preserving the invariant that unowned/manual files are never adopted.
fn refresh_firmware_receipts(old_home: &Path, new_home: &Path) -> Result<()> {
    let old_cache = old_home.join("cache/firmware");
    let new_cache = new_home.join("cache/firmware");
    if !new_cache.is_dir() || !old_cache.is_dir() {
        return Ok(());
    }
    const SUFFIX: &str = ".velalab-download";
    for entry in fs::read_dir(&new_cache)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        let Some(firmware_name) = name_str
            .strip_prefix('.')
            .and_then(|s| s.strip_suffix(SUFFIX))
        else {
            continue;
        };
        if firmware_name.is_empty() {
            continue;
        }
        let receipt_path = entry.path();
        let Ok(bytes) = fs::read(&receipt_path) else {
            continue;
        };
        let Ok(old_receipt) = serde_json::from_slice::<FirmwareReceipt>(&bytes) else {
            continue;
        };
        let old_fw = old_cache.join(firmware_name);
        let new_fw = new_cache.join(firmware_name);
        let (Ok(old_file), Ok(new_file)) = (File::open(&old_fw), File::open(&new_fw)) else {
            continue;
        };
        let (Ok((old_vol, old_id, old_links)), Ok(old_meta)) =
            (file_identity(&old_file), old_file.metadata())
        else {
            continue;
        };
        let Ok(old_mod) = old_meta.modified() else {
            continue;
        };
        if old_links != 1
            || old_vol != old_receipt.volume
            || old_id != old_receipt.file
            || old_mod != old_receipt.modified
        {
            continue;
        }
        let (Ok((new_vol, new_id, new_links)), Ok(new_meta)) =
            (file_identity(&new_file), new_file.metadata())
        else {
            continue;
        };
        let Ok(new_mod) = new_meta.modified() else {
            continue;
        };
        if new_id == 0 || new_links != 1 || new_meta.len() != old_meta.len() {
            continue;
        }
        let updated = FirmwareReceipt {
            sha256: old_receipt.sha256,
            volume: new_vol,
            file: new_id,
            modified: new_mod,
        };
        fs::write(&receipt_path, serde_json::to_vec(&updated)?)?;
    }
    Ok(())
}

/// Update absolute paths stored inside official SDK VVD descriptors so existing
/// official emulator instances keep working after moving the data directory.
fn relocate_official_vvds(old_home: &Path, new_home: &Path) -> Result<()> {
    let vvds_dir = new_home.join("official/vvds");
    if !vvds_dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(&vvds_dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str.starts_with('.') {
            continue;
        }
        let vvd_home = entry.path();

        let stamp = vvd_home.join(".velalab-vvd.json");
        if stamp.is_file()
            && let Ok(text) = fs::read_to_string(&stamp)
            && let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&text)
            && rewrite_json_paths(&mut value, old_home, new_home)
        {
            let body = serde_json::to_string_pretty(&value)?;
            fs::write(&stamp, body)?;
        }

        let ini_dir = vvd_home.join(".vela/vvd");
        let desc_ini = ini_dir.join(format!("{name_str}.ini"));
        if desc_ini.is_file() {
            rewrite_ini_paths(&desc_ini, &["path"], old_home, new_home)?;
        }
        let config_ini = ini_dir.join(format!("{name_str}.vvd/config.ini"));
        if config_ini.is_file() {
            rewrite_ini_paths(
                &config_ini,
                &["image.sysdir.1", "image.sysdir.2"],
                old_home,
                new_home,
            )?;
        }
    }
    Ok(())
}

fn rewrite_json_paths(value: &mut serde_json::Value, old_home: &Path, new_home: &Path) -> bool {
    let mut changed = false;
    match value {
        serde_json::Value::String(s) => {
            let p = Path::new(s.as_str());
            if p.is_absolute()
                && let Some(rewritten) = rewrite_path_prefix(p, old_home, new_home)
                && let Some(text) = rewritten.to_str()
            {
                *s = text.to_owned();
                changed = true;
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                changed |= rewrite_json_paths(item, old_home, new_home);
            }
        }
        serde_json::Value::Object(map) => {
            for val in map.values_mut() {
                changed |= rewrite_json_paths(val, old_home, new_home);
            }
        }
        _ => {}
    }
    changed
}

fn rewrite_ini_paths(file: &Path, keys: &[&str], old_home: &Path, new_home: &Path) -> Result<()> {
    let text = fs::read_to_string(file)?;
    let line_ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let trailing_newline = text.ends_with('\n');
    let mut changed = false;
    let mut lines = Vec::new();
    for line in text.lines() {
        let mut updated = line.to_owned();
        if let Some((k, raw_v)) = line.split_once('=')
            && keys.contains(&k.trim())
        {
            let trimmed = raw_v.trim();
            // Node's `ini` package escapes backslashes as `\\` on Windows.
            let escaped = trimmed.contains(r"\\");
            let unescaped = if escaped {
                trimmed.replace(r"\\", r"\")
            } else {
                trimmed.to_owned()
            };
            let path = Path::new(&unescaped);
            if path.is_absolute()
                && let Some(rewritten) = rewrite_path_prefix(path, old_home, new_home)
                && let Some(rewritten_str) = rewritten.to_str()
            {
                let formatted = if escaped {
                    rewritten_str.replace('\\', r"\\")
                } else {
                    rewritten_str.to_owned()
                };
                updated = format!("{k}={formatted}");
                changed = true;
            }
        }
        lines.push(updated);
    }
    if changed {
        let mut out = lines.join(line_ending);
        if trailing_newline {
            out.push_str(line_ending);
        }
        fs::write(file, out)?;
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

    #[test]
    fn move_home_rejects_root_and_non_empty_target_for_empty_source() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let config_path = temp.path().join("cfg/config.json");
        let missing_source = temp.path().join("missing-home");
        let existing = temp.path().join("existing");
        fs::create_dir_all(&existing)?;
        fs::write(existing.join("personal.txt"), "keep")?;

        // Even when source does not exist yet, migrate=true must refuse non-empty target.
        assert!(move_home_with(&config_path, &missing_source, &existing, true).is_err());

        // Root paths are always rejected in both migrate and switch-only modes.
        #[cfg(windows)]
        let root = Path::new(r"C:\");
        #[cfg(not(windows))]
        let root = Path::new("/");
        assert!(move_home_with(&config_path, &missing_source, root, true).is_err());
        assert!(move_home_with(&config_path, &missing_source, root, false).is_err());
        Ok(())
    }

    #[test]
    fn copy_migration_handles_readonly_sparse_receipts_and_official_vvd() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let config_path = temp.path().join("cfg/config.json");
        let source = temp.path().join("old-home");
        let target = temp.path().join("new-home");

        // 1. Read-only file inside toolchains.
        let ro_file = source.join("toolchains/tool/readonly.txt");
        fs::create_dir_all(ro_file.parent().unwrap())?;
        fs::write(&ro_file, "locked")?;
        let mut perms = fs::metadata(&ro_file)?.permissions();
        perms.set_readonly(true);
        fs::set_permissions(&ro_file, perms)?;

        // 2. Sparse-like file > 1 MiB (head + zero hole + tail).
        let sparse_path = source.join("instances/watch1/emmc.img");
        fs::create_dir_all(sparse_path.parent().unwrap())?;
        {
            let mut f = File::create(&sparse_path)?;
            f.write_all(b"HEAD")?;
            f.seek(SeekFrom::Start(3 * 1024 * 1024))?;
            f.write_all(b"TAIL")?;
            f.set_len(4 * 1024 * 1024)?;
        }

        // 3. Managed firmware cache file + valid receipt, plus an invalid receipt.
        let fw_dir = source.join("cache/firmware");
        fs::create_dir_all(&fw_dir)?;
        let fw_file = fw_dir.join("fw.bin");
        fs::write(&fw_file, b"firmware-bytes")?;
        let opened = File::open(&fw_file)?;
        let (vol, id, _) = file_identity(&opened)?;
        let modified = opened.metadata()?.modified()?;
        drop(opened);
        let receipt = FirmwareReceipt {
            sha256: "abc".into(),
            volume: vol,
            file: id,
            modified,
        };
        fs::write(
            fw_dir.join(".fw.bin.velalab-download"),
            serde_json::to_vec(&receipt)?,
        )?;
        let manual_file = fw_dir.join("manual.bin");
        fs::write(&manual_file, b"manual")?;
        let bad_receipt = FirmwareReceipt {
            sha256: "def".into(),
            volume: vol.wrapping_add(1),
            file: id.wrapping_add(1),
            modified,
        };
        fs::write(
            fw_dir.join(".manual.bin.velalab-download"),
            serde_json::to_vec(&bad_receipt)?,
        )?;

        // 4. Official VVD descriptor & INI files with absolute paths.
        let vvd_home = source.join("official/vvds/demo");
        let vvd_dir = vvd_home.join(".vela/vvd/demo.vvd");
        fs::create_dir_all(&vvd_dir)?;
        let pkg_dir = source.join("official/packages/img/1");
        fs::create_dir_all(&pkg_dir)?;
        fs::write(
            vvd_home.join(".velalab-vvd.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "name": "demo",
                "home": vvd_home,
                "image": { "directory": pkg_dir },
            }))?,
        )?;
        let vvd_dir_str = vvd_dir.to_string_lossy();
        let pkg_dir_str = pkg_dir.to_string_lossy();
        fs::write(
            vvd_home.join(".vela/vvd/demo.ini"),
            format!("path={}\n", vvd_dir_str.replace('\\', r"\\")),
        )?;
        fs::write(
            vvd_dir.join("config.ini"),
            format!("image.sysdir.2={pkg_dir_str}\n"),
        )?;

        let mut cfg = GlobalConfig::default();
        let norm_src = normalize_path(&source);
        let norm_dst = normalize_path(&target);
        let report = copy_and_switch(
            &config_path,
            &mut cfg,
            Some(norm_dst.clone()),
            &source,
            &norm_src,
            &norm_dst,
            false,
        )?;

        assert_eq!(report.method, "copy");
        assert!(
            report.cleanup_error.is_none(),
            "unexpected cleanup_error: {:?}",
            report.cleanup_error
        );
        assert!(!source.exists());
        assert_eq!(
            fs::read_to_string(target.join("toolchains/tool/readonly.txt"))?,
            "locked"
        );

        // Verify sparse file size & payload.
        let copied_sparse = File::open(target.join("instances/watch1/emmc.img"))?;
        assert_eq!(copied_sparse.metadata()?.len(), 4 * 1024 * 1024);
        let mut r = copied_sparse;
        let mut head = [0u8; 4];
        r.read_exact(&mut head)?;
        assert_eq!(&head, b"HEAD");
        r.seek(SeekFrom::Start(3 * 1024 * 1024))?;
        let mut tail = [0u8; 4];
        r.read_exact(&mut tail)?;
        assert_eq!(&tail, b"TAIL");

        // Verify owned receipt updated to new file identity, bad receipt untouched.
        let new_fw = File::open(target.join("cache/firmware/fw.bin"))?;
        let (nvol, nid, _) = file_identity(&new_fw)?;
        let nmod = new_fw.metadata()?.modified()?;
        let updated: FirmwareReceipt =
            serde_json::from_slice(&fs::read(target.join("cache/firmware/.fw.bin.velalab-download"))?)?;
        assert_eq!(updated.volume, nvol);
        assert_eq!(updated.file, nid);
        assert_eq!(updated.modified, nmod);

        let untouched: FirmwareReceipt = serde_json::from_slice(&fs::read(
            target.join("cache/firmware/.manual.bin.velalab-download"),
        )?)?;
        assert_eq!(untouched, bad_receipt);

        // Verify Official VVD paths relocated.
        let new_vvd_home = normalize_path(&target.join("official/vvds/demo"));
        let new_pkg_dir = normalize_path(&target.join("official/packages/img/1"));
        let vvd_json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(new_vvd_home.join(".velalab-vvd.json"))?)?;
        assert_eq!(vvd_json["home"].as_str(), new_vvd_home.to_str());
        assert_eq!(vvd_json["image"]["directory"].as_str(), new_pkg_dir.to_str());
        let ini_text = fs::read_to_string(new_vvd_home.join(".vela/vvd/demo.ini"))?;
        let new_vvd_dir = normalize_path(&new_vvd_home.join(".vela/vvd/demo.vvd"));
        assert!(
            ini_text.contains(
                &new_vvd_dir
                    .to_string_lossy()
                    .replace('\\', r"\\")
            ),
            "demo.ini not relocated: {ini_text}"
        );
        let cfg_ini = fs::read_to_string(new_vvd_dir.join("config.ini"))?;
        assert!(
            cfg_ini.contains(&*new_pkg_dir.to_string_lossy()),
            "config.ini not relocated: {cfg_ini}"
        );
        Ok(())
    }
}
