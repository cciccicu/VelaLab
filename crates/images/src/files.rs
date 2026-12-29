//! Size limits apply before allocation, including when the input grows during a read.
use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};
use tempfile::NamedTempFile;

pub const MAX_PNG: usize = 32 * 1024 * 1024;
pub const MAX_PIXELS: usize = 4 * 1024 * 1024;

pub fn read(path: &Path, max: usize) -> Result<Vec<u8>> {
    // A FIFO may block in open() before we could inspect the file handle.
    let info = fs::metadata(path).with_context(|| format!("无法访问 {}", path.display()))?;
    ensure!(info.is_file(), "{} 不是普通文件", path.display());
    let file = File::open(path).with_context(|| format!("无法打开 {}", path.display()))?;
    let meta = file.metadata()?;
    ensure!(meta.is_file(), "{} 不是普通文件", path.display());
    ensure!(
        meta.len() <= max as u64,
        "{} 超过 {max} 字节",
        path.display()
    );
    let mut data = Vec::with_capacity(meta.len() as usize);
    file.take((max as u64).saturating_add(1))
        .read_to_end(&mut data)
        .with_context(|| format!("读取 {} 失败", path.display()))?;
    ensure!(data.len() <= max, "{} 超过 {max} 字节", path.display());
    Ok(data)
}

pub fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

/// Keep the old artifact intact even if writing, synchronizing or publishing fails.
/// A sibling file is essential for atomic replacement on both NTFS and Unix.
pub fn publish(path: &Path, data: &[u8]) -> Result<()> {
    let dir = parent(path);
    fs::create_dir_all(dir).with_context(|| format!("不能创建目录 {}", dir.display()))?;
    if let Ok(meta) = path.symlink_metadata() {
        ensure!(
            meta.is_file(),
            "拒绝覆盖目录、链接或特殊文件 {}",
            path.display()
        );
    }
    let mut file = NamedTempFile::new_in(dir)?;
    file.write_all(data)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

pub fn pixels(w: u32, h: u32) -> Result<usize> {
    let n = u64::from(w) * u64::from(h);
    ensure!(
        w <= 65535 && h <= 65535 && (1..=MAX_PIXELS as u64).contains(&n),
        "图片尺寸 {w}×{h} 无效，最多 {MAX_PIXELS} 像素"
    );
    Ok(n as usize)
}

/// Publish directory-based operations only after the last record was checked.
pub fn new_directory<T>(dest: &Path, write: impl FnOnce(&Path) -> Result<T>) -> Result<T> {
    ensure!(
        !dest.try_exists()?,
        "目标目录 {} 已存在，请指定新目录",
        dest.display()
    );
    let parent = parent(dest);
    fs::create_dir_all(parent)?;
    let stage = tempfile::Builder::new()
        .prefix(".velalab-")
        .tempdir_in(parent)?;
    let result = write(stage.path())?;
    fs::rename(stage.path(), dest).with_context(|| format!("发布目录 {} 失败", dest.display()))?;
    let _ = stage.keep();
    Ok(result)
}
