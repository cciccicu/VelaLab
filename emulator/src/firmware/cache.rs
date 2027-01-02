//! One cache entry per release filename, even when several boards use it.
//! Inspection never creates a directory, starts a download or follows links.
pub(crate) mod managed;
pub(crate) use managed::{hold, publish};

use crate::{Host, Model};
use anyhow::{Context, Result, ensure};
use std::{collections::BTreeMap, fs, io::ErrorKind, path::Path};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub enum State {
    Missing,
    /// Only the file length was checked. This is not an integrity verdict.
    Present,
    WrongSize,
    NotRegular,
}

#[derive(Debug, serde::Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Entry {
    pub versions: Vec<Version>,
    pub download_bytes: u64,
    pub cached_bytes: u64,
    pub state: State,
    /// An intact local receipt. Removal will recheck it and the content.
    pub managed: bool,
}

#[derive(Debug, serde::Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Inventory {
    pub files: BTreeMap<&'static str, Entry>,
    /// Logical bytes of catalog files. Does not include unrelated files,
    /// temporary downloads, device storage or the cost of directories.
    pub cached_bytes: u64,
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Version {
    pub board: &'static str,
    pub version: &'static str,
}

impl Host {
    /// One row per OTA, including every board sharing that download.
    pub fn firmware_cache(&self) -> Result<Inventory> {
        inventory(&velalab_paths::firmware_cache()?)
    }

    /// Remove only a verified managed download. The version must be explicit.
    pub fn remove_cached_firmware(&self, board: &str, version: &str) -> Result<managed::Cleanup> {
        let selected = Model::select(Model::resolve(board)?.board, Some(version))?;
        ensure!(
            !selected.firmware.local_only,
            "固件 {} 仅支持从本地导入原厂全量 OTA，不使用固件缓存",
            selected.firmware.version
        );
        managed::remove(&velalab_paths::firmware_cache()?, selected.firmware)
    }
}

fn regular(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return false;
        }
    }
    metadata.file_type().is_file()
}

fn inspect(path: &Path, size: u64) -> Result<(State, u64)> {
    match fs::symlink_metadata(path) {
        Ok(m) if !regular(&m) => Ok((State::NotRegular, 0)),
        Ok(m) if m.len() == size => Ok((State::Present, size)),
        Ok(m) => Ok((State::WrongSize, m.len())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok((State::Missing, 0)),
        Err(e) => Err(e).with_context(|| format!("读取固件缓存 {}", path.display())),
    }
}

pub(crate) fn inventory(directory: &Path) -> Result<Inventory> {
    let mut files = BTreeMap::<_, Entry>::new();
    let mut cached_bytes = 0u64;
    for model in crate::model::registered() {
        for firmware in model.versions {
            if firmware.local_only {
                continue;
            }
            let selection = Version {
                board: model.board,
                version: firmware.version,
            };
            let name = firmware.filename();
            if let Some(existing) = files.get_mut(name) {
                // The catalog test checks agreement on both length and hash.
                existing.versions.push(selection);
                continue;
            }
            let (state, bytes) = inspect(&directory.join(name), firmware.bytes)?;
            cached_bytes = cached_bytes
                .checked_add(bytes)
                .context("固件缓存大小溢出")?;
            files.insert(
                name,
                Entry {
                    versions: vec![selection],
                    download_bytes: firmware.bytes,
                    cached_bytes: bytes,
                    state,
                    managed: state == State::Present
                        && managed::owned(&directory.join(name), firmware)?,
                },
            );
        }
    }
    Ok(Inventory {
        files,
        cached_bytes,
    })
}

#[cfg(test)]
mod tests;
