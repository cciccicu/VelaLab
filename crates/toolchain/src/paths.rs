//! File operations shared by project discovery and native build tools.
use anyhow::{Context, Result, ensure};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub fn absolute(path: &Path) -> Result<PathBuf> {
    dunce::canonicalize(path).with_context(|| format!("无法访问 {}", path.display()))
}

/// npm scripts and Canopus share intermediate directories within a project.
/// Exclude concurrent writers across processes. No lock file is
/// written to the source tree. Closing the handle releases the lock on failure.
pub fn writer(root: &Path) -> Result<fs::File> {
    let acquire = || -> Result<fs::File> {
        #[cfg(not(windows))]
        {
            let dir = fs::File::open(root)?;
            dir.try_lock()?;
            Ok(dir)
        }
        #[cfg(windows)]
        {
            use std::hash::{DefaultHasher, Hash, Hasher};
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE;
            let mut hasher = DefaultHasher::new();
            root.hash(&mut hasher);
            let name = format!("velalab-{:016x}.lock", hasher.finish());
            Ok(fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .share_mode(0)
                .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
                .open(std::env::temp_dir().join(name))?)
        }
    };
    acquire().with_context(|| {
        format!(
            "无法独占工程 {}，请检查权限或等待其他构建和安装结束",
            root.display()
        )
    })
}

pub fn read(path: &Path) -> Result<Vec<u8>> {
    let meta = fs::metadata(path).with_context(|| format!("无法读取 {}", path.display()))?;
    ensure!(
        meta.is_file() && meta.len() <= 32 * 1024 * 1024,
        "不是普通工程文件或超过 32 MiB"
    );
    Ok(fs::read(path)?)
}

pub fn excluded_dir(path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    matches!(
        name.as_str(),
        ".git"
            | ".hg"
            | ".svn"
            | ".local"
            | ".velalab"
            | "node_modules"
            | "bower_components"
            | ".pnpm"
            | ".yarn"
            | "vendor"
            | ".cache"
            | "target"
            | "build"
            | "dist"
            | "out"
            | "output"
            | "coverage"
            | "__macosx"
    ) || name.starts_with(".temp_")
}

/// The provider stages on a private path. The last step uses a temporary file
/// in the destination filesystem, so a failed copy never replaces a good build.
pub fn publish(source: &Path, output: &Path) -> Result<PathBuf> {
    let name = source.file_name().context("缺少产物文件名")?;
    ensure!(
        source.symlink_metadata()?.is_file() && source.metadata()?.len() > 0,
        "无效的产物 {}",
        source.display()
    );
    fs::create_dir_all(output).map_err(|e| write_error(output, e))?;
    let destination = absolute(output)?.join(name);
    if absolute(source)? == destination {
        return Ok(destination);
    }
    let mut temp = tempfile::NamedTempFile::new_in(output).map_err(|e| write_error(output, e))?;
    let mut src = fs::File::open(source)?;
    let count = io::copy(&mut src, &mut temp)
        .with_context(|| format!("复制产物到 {}", destination.display()))?;
    ensure!(
        count > 0 && count == src.metadata()?.len(),
        "产物复制不完整"
    );
    temp.persist(&destination)
        .map_err(|e| write_error(&destination, e.error))?;
    Ok(destination)
}

// Keep the lock alongside the tool so it survives removal on both Windows and Unix.
pub fn version_writer(dir: &Path) -> Result<fs::File> {
    let path = dir.with_added_extension("lock");
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(|e| write_error(&path, e))?;
    file.try_lock()
        .with_context(|| format!("工具正在使用中 {}", dir.display()))?;
    Ok(file)
}

pub fn version_reader(dir: &Path) -> Result<fs::File> {
    let path = dir.with_added_extension("lock");
    let file = fs::File::open(&path).with_context(|| {
        format!(
            "无法读取工具版本锁 {}，若缺失请重新安装此版本",
            path.display()
        )
    })?;
    file.try_lock_shared()
        .with_context(|| format!("工具正在安装或移除 {}", dir.display()))?;
    Ok(file)
}

pub fn write_error(path: &Path, error: std::io::Error) -> anyhow::Error {
    let reason = match error.kind() {
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => {
            "写入权限不足，无法写入"
        }
        _ => "无法写入",
    };
    anyhow::Error::new(error).context(format!("{reason} {}", path.display()))
}
