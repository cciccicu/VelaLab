//! Only a successful download can originate an ownership receipt. A
//! filename, a matching digest or a previous instance is never sufficient.
use super::{State, inspect, regular};
use crate::Firmware;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, ErrorKind, Seek, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};
use tempfile::NamedTempFile;

#[derive(Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    sha256: String,
    volume: u64,
    file: u64,
    modified: SystemTime,
}

#[cfg(unix)]
fn identity(file: &File) -> io::Result<(u64, u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let m = file.metadata()?;
    Ok((m.dev(), m.ino(), m.nlink()))
}

#[cfg(windows)]
fn identity(file: &File) -> io::Result<(u64, u64, u64)> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    let mut m = BY_HANDLE_FILE_INFORMATION::default();
    // The handle remains owned by file. The buffer is initialized on success.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut m) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((
        m.dwVolumeSerialNumber.into(),
        (u64::from(m.nFileIndexHigh) << 32) | u64::from(m.nFileIndexLow),
        m.nNumberOfLinks.into(),
    ))
}

fn receipt(file: &File, fw: &Firmware) -> Result<Option<Receipt>> {
    let (volume, id, links) = identity(file)?;
    let metadata = file.metadata()?;
    if id == 0 || links != 1 || !regular(&metadata) || metadata.len() != fw.bytes {
        return Ok(None);
    }
    Ok(Some(Receipt {
        sha256: fw.sha256.to_owned(),
        volume,
        file: id,
        modified: metadata.modified()?,
    }))
}

fn marker(path: &Path, fw: &Firmware) -> PathBuf {
    path.with_file_name(format!(".{}.velalab-download", fw.filename()))
}

fn recorded(path: &Path, fw: &Firmware) -> Result<Option<Receipt>> {
    let note = marker(path, fw);
    match fs::symlink_metadata(&note) {
        Ok(m) if regular(&m) && m.len() <= 512 => {
            Ok(serde_json::from_slice::<Receipt>(&fs::read(&note)?).ok())
        }
        Ok(_) => Ok(None),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn verify(mut file: &File, fw: &Firmware) -> Result<()> {
    ensure!(file.metadata()?.len() == fw.bytes, "固件下载长度与目录不符");
    file.rewind()?;
    let mut hash = Sha256::new();
    let len = io::copy(&mut file, &mut hash)?;
    ensure!(
        len == fw.bytes && hex::encode(hash.finalize()) == fw.sha256,
        "固件 {} 的 SHA-256 与目录不符",
        fw.filename()
    );
    Ok(())
}

// Offline checks never admit a file or claim ownership. Verify the handle
// that the reader will actually consume, holding it against cleanup.
#[cfg(test)]
pub(crate) fn verified_file(path: &Path, fw: &Firmware) -> Result<File> {
    let mut file = hold(path, false)?.context("目录未登记此缓存文件")?;
    verify(&file, fw)?;
    file.rewind()?;
    Ok(file)
}

/// Admission after successful OTA import. Never replace a file that arrived
/// during the download, including a manually supplied copy.
pub(crate) fn publish(tmp: NamedTempFile, path: &Path, fw: &Firmware) -> Result<()> {
    ensure!(
        path.file_name() == Some(fw.filename().as_ref()),
        "缓存文件名不符"
    );
    verify(tmp.as_file(), fw)?;
    tmp.as_file().try_lock().context("固件临时文件正在使用")?;
    let file = match tmp.persist_noclobber(path) {
        Ok(file) => file,
        Err(e) if e.error.kind() == ErrorKind::AlreadyExists => {
            ensure!(
                inspect(path, fw.bytes)?.0 == State::Present,
                "缓存路径已被占用"
            );
            return verify(&File::open(path)?, fw);
        }
        Err(e) => return Err(e).with_context(|| format!("保存固件 {}", path.display())),
    };
    let Some(stamp) = receipt(&file, fw)? else {
        return Ok(()); // No reliable file identity. Leave the cache protected.
    };
    let mut note = NamedTempFile::new_in(path.parent().context("无效固件目录")?)?;
    note.write_all(&serde_json::to_vec(&stamp)?)?;
    match note.persist_noclobber(marker(path, fw)) {
        Ok(_) => Ok(()),
        Err(e) if e.error.kind() == ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e).context("保存固件缓存来源"),
    }
}

/// Coordinate import and cleanup on the OTA itself. Explicit selection of a
/// cached source permanently relinquishes ownership, including via a symlink.
pub(crate) fn hold(path: &Path, explicit: bool) -> Result<Option<File>> {
    let canonical;
    let path = if explicit {
        canonical = path.canonicalize()?;
        let Some(parent) = canonical.parent() else {
            return Ok(None);
        };
        let cache = velalab_paths::firmware_cache()?;
        if !cache.try_exists()? || parent != cache.canonicalize()? {
            return Ok(None);
        }
        canonical.as_path()
    } else {
        path
    };
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return Ok(None);
    };
    let Some(fw) = crate::model::registered()
        .flat_map(|m| m.versions)
        .find(|fw| name.eq_ignore_ascii_case(fw.filename()))
    else {
        return Ok(None);
    };
    protect(path, fw, explicit)
}

pub(super) fn owned(path: &Path, fw: &Firmware) -> Result<bool> {
    let Some(stamp) = recorded(path, fw)? else {
        return Ok(false);
    };
    Ok(receipt(&File::open(path)?, fw)?.as_ref() == Some(&stamp))
}

fn protect(path: &Path, fw: &Firmware, explicit: bool) -> Result<Option<File>> {
    let file = File::open(path)?;
    file.try_lock_shared().context("固件缓存正在清理")?;
    if explicit
        && let Some(stamp) = recorded(path, fw)?
        && (stamp.volume, stamp.file) == {
            let (volume, id, _) = identity(&file)?;
            (volume, id)
        }
    {
        match fs::remove_file(marker(path, fw)) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e).context("保留显式指定的固件源文件"),
        }
    }
    Ok(Some(file))
}

#[derive(Debug, PartialEq, serde::Serialize)]
#[serde(tag = "result", rename_all = "snake_case")]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub enum Cleanup {
    Missing,
    Protected,
    Removed {
        bytes: u64,
        // A failed sidecar cleanup cannot undo the successful OTA removal.
        marker_error: Option<String>,
    },
}

pub(crate) fn remove(directory: &Path, fw: &Firmware) -> Result<Cleanup> {
    let path = directory.join(fw.filename());
    match inspect(&path, fw.bytes)?.0 {
        State::Missing => return Ok(Cleanup::Missing),
        State::Present => {}
        _ => return Ok(Cleanup::Protected),
    }
    let Some(stamp) = recorded(&path, fw)? else {
        return Ok(Cleanup::Protected);
    };
    let file = File::open(&path)?;
    file.try_lock().context("固件缓存仍在使用")?;
    if receipt(&file, fw)?.as_ref() != Some(&stamp) {
        return Ok(Cleanup::Protected);
    }
    verify(&file, fw)?;
    // Revalidate the name, ownership and file identity after the long read.
    if inspect(&path, fw.bytes)?.0 != State::Present
        || recorded(&path, fw)?.as_ref() != Some(&stamp)
        || receipt(&File::open(&path)?, fw)?.as_ref() != Some(&stamp)
    {
        return Ok(Cleanup::Protected);
    }
    fs::remove_file(&path).with_context(|| format!("清理固件缓存 {}", path.display()))?;
    let marker_error = fs::remove_file(marker(&path, fw))
        .err()
        .map(|e| e.to_string());
    Ok(Cleanup::Removed {
        bytes: fw.bytes,
        marker_error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    const CONTENT: &[u8] = b"abc";

    fn release() -> Firmware {
        Firmware {
            version: "1",
            url: "https://example.invalid/release.bin",
            bytes: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            layout: &crate::firmware::layout::CLASSIC_V8,
            local_only: false,
            quick_app_note: None,
        }
    }

    fn store(root: &Path, data: &[u8]) -> Result<PathBuf> {
        let mut tmp = NamedTempFile::new_in(root)?;
        tmp.write_all(data)?;
        let fw = release();
        let path = root.join(fw.filename());
        publish(tmp, &path, &fw)?;
        Ok(path)
    }

    #[test]
    fn cleanup_is_scoped_to_unused_verified_downloads() -> Result<()> {
        let root = tempdir()?;
        let fw = release();
        let path = store(root.path(), CONTENT)?;
        let other = root.path().join("local.bin");
        fs::write(&other, CONTENT)?;
        assert!(owned(&path, &fw)?);
        let guard = protect(&path, &fw, false)?;
        assert!(remove(root.path(), &fw).is_err());
        assert!(path.is_file());
        drop(guard);
        assert_eq!(
            remove(root.path(), &fw)?,
            Cleanup::Removed {
                bytes: 3,
                marker_error: None
            }
        );
        assert_eq!(remove(root.path(), &fw)?, Cleanup::Missing);
        assert!(!marker(&path, &fw).exists());
        assert_eq!(fs::read(other)?, CONTENT);
        Ok(())
    }

    #[test]
    fn explicit_reuse_permanently_protects_the_source() -> Result<()> {
        let root = tempdir()?;
        let fw = release();
        let path = store(root.path(), CONTENT)?;
        drop(protect(&path, &fw, true)?);
        assert!(!owned(&path, &fw)?);
        assert_eq!(remove(root.path(), &fw)?, Cleanup::Protected);
        assert_eq!(fs::read(path)?, CONTENT);
        Ok(())
    }

    #[test]
    fn publication_never_adopts_or_overwrites_a_manual_copy() -> Result<()> {
        let root = tempdir()?;
        let fw = release();
        let path = root.path().join(fw.filename());
        assert!(store(root.path(), b"bad").is_err());
        assert!(store(root.path(), b"abcd").is_err());
        assert!(!path.exists());
        fs::write(&path, b"bad")?;
        assert!(store(root.path(), CONTENT).is_err());
        assert_eq!(fs::read(&path)?, b"bad");
        fs::write(&path, CONTENT)?;
        store(root.path(), CONTENT)?;
        assert_eq!(remove(root.path(), &fw)?, Cleanup::Protected);
        Ok(())
    }

    #[test]
    fn changed_contents_or_replaced_file_are_never_removed() -> Result<()> {
        let root = tempdir()?;
        let fw = release();
        let path = store(root.path(), CONTENT)?;
        let modified = fs::metadata(&path)?.modified()?;
        fs::write(&path, b"bad")?;
        File::options()
            .write(true)
            .open(&path)?
            .set_modified(modified)?;
        assert!(remove(root.path(), &fw).is_err());
        assert_eq!(fs::read(&path)?, b"bad");
        fs::rename(&path, root.path().join("old"))?;
        fs::write(&path, CONTENT)?;
        File::options()
            .write(true)
            .open(&path)?
            .set_modified(modified)?;
        assert_eq!(remove(root.path(), &fw)?, Cleanup::Protected);
        fs::write(marker(&path, &fw), b"damaged")?;
        assert_eq!(remove(root.path(), &fw)?, Cleanup::Protected);
        assert_eq!(fs::read(path)?, CONTENT);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_and_hard_links_are_not_cleanup_candidates() -> Result<()> {
        let root = tempdir()?;
        let fw = release();
        let path = store(root.path(), CONTENT)?;
        let other = root.path().join("outside.bin");
        fs::hard_link(&path, &other)?;
        assert_eq!(remove(root.path(), &fw)?, Cleanup::Protected);
        fs::remove_file(&path)?;
        std::os::unix::fs::symlink(&other, &path)?;
        assert_eq!(remove(root.path(), &fw)?, Cleanup::Protected);
        assert_eq!(fs::read(other)?, CONTENT);
        Ok(())
    }
}
