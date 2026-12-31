use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::{ErrorKind, Read},
    path::Path,
};
use tempfile::NamedTempFile;

/// Publish only validated downloads. A concurrent writer may have won the
/// race, so return its independently verified contents in that case. Never
/// replace a failed cache entry or fall back to a network request for it.
pub(super) fn verified_cache<T>(
    path: &Path,
    fetch: impl FnOnce(&NamedTempFile) -> Result<()>,
    verify: impl Fn(&Path) -> Result<T>,
) -> Result<(bool, T)> {
    match fs::symlink_metadata(path) {
        Ok(_) => return Ok((true, verify(path)?)),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let parent = path.parent().context("缺少下载缓存目录")?;
    fs::create_dir_all(parent)?;
    let tmp = NamedTempFile::new_in(parent)?;
    fetch(&tmp)?;
    let checked = verify(tmp.path())?;
    match tmp.persist_noclobber(path) {
        Ok(_) => Ok((false, checked)),
        Err(e) if e.error.kind() == ErrorKind::AlreadyExists => Ok((true, verify(path)?)),
        Err(e) => Err(e.into()),
    }
}

pub(super) fn download(tmp: &NamedTempFile, url: &str, size: u64) -> Result<()> {
    let response = reqwest::blocking::Client::builder()
        .https_only(true)
        .build()?
        .get(url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .with_context(|| format!("下载 {url} 失败"))?;
    let bytes = std::io::copy(&mut response.take(size + 1), &mut tmp.as_file())?;
    ensure!(bytes <= size, "下载内容超出预期大小");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_downloads_and_racing_writers_do_not_replace_existing_bytes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("cache/package");
        let read = |p: &Path| {
            let data = fs::read(p)?;
            ensure!(data.len() == 3, "不完整");
            Ok(data)
        };
        let result = verified_cache(&path, |tmp| Ok(fs::write(tmp.path(), b"x")?), read);
        assert!(result.is_err());
        assert!(!path.try_exists()?);
        let (cached, bytes) = verified_cache(
            &path,
            |tmp| {
                fs::write(tmp.path(), b"one")?;
                fs::write(&path, b"two")?;
                Ok(())
            },
            read,
        )?;
        assert!(cached);
        assert_eq!(bytes, b"two");
        assert_eq!(fs::read(&path)?, bytes);

        fs::write(&path, b"x")?;
        assert!(verified_cache(&path, |_| panic!("unexpected download"), read).is_err());
        assert_eq!(fs::read(&path)?, b"x");
        Ok(())
    }
}
