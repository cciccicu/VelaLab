//! Pinned copies of the upstream Manager manifest entries. Fetching an
//! installer never selects, runs, or updates it on a device.
use crate::target::Target;
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

const REVISION: &str = "b954cd0a169214af6dc80c9face59f656e07c22f";
const VERSION: u32 = 131329;
pub(super) const FACE_ID: &str = "000000000000";

#[derive(Debug, Serialize)]
struct Release {
    filename: &'static str,
    size: u64,
    sha256: &'static str,
}

fn select(resource: &str) -> Result<Release> {
    Ok(match resource {
        "xmb9p" => Release {
            filename: "ci-9p-190.v131329.bin",
            size: 584418,
            sha256: "88acbc6e57684318eb5cdd570ba26f88aefba34f8bd7a9c82c61ae1352020600",
        },
        "xmb10" | "xmb10nfc" => Release {
            filename: "ci-10-28+33.v131329.bin",
            size: 523213,
            sha256: "1c11fefe9d04fcc693527a4970fd4f49a217c2eabcc42d2c3f52cd0b11ce5754",
        },
        "xmb10p" => Release {
            filename: "ci-10p-043-036.v131329.bin",
            size: 696582,
            sha256: "0f10364bc023c79b93ff697877990238b857b880645ed00835434435c48de333",
        },
        "xmb11" | "xmb11nfc" => Release {
            filename: "ci-11-139+155+179+188+211+230.v131329.bin",
            size: 1148365,
            sha256: "476dccc3dcc9a1151cacb4dc5fc4c75f0d729054912116339ceb81324d9e23d3",
        },
        _ => anyhow::bail!("公开 Manager 2.1.1 未提供 {resource} 资源"),
    })
}

#[derive(Serialize)]
pub(super) struct Download {
    release: Release,
    revision: &'static str,
    face: artifacts::Face,
    path: PathBuf,
    cached: bool,
    #[serde(skip)]
    pub bytes: Vec<u8>,
}

pub(super) fn digest(target: &Target) -> Result<&'static str> {
    Ok(select(target.resource)?.sha256)
}

pub(super) async fn fetch(target: &Target) -> Result<Download> {
    let cache = velalab_paths::home()?
        .join("cache/canopus/manager")
        .join(REVISION);
    let target = target.clone();
    tokio::task::spawn_blocking(move || acquire(&cache, &target)).await?
}

fn acquire(cache: &Path, target: &Target) -> Result<Download> {
    let release = select(target.resource)?;
    let path = cache.join(release.filename);
    let read = |p: &Path| {
        release
            .validate(p, &target.target_id)
            .with_context(|| format!("核对 Manager {}", p.display()))
    };
    let (cached, (face, bytes)) = crate::download::verified_cache(
        &path,
        |tmp| download(tmp, release.filename, release.size),
        read,
    )?;
    Ok(Download {
        release,
        revision: REVISION,
        face,
        path,
        cached,
        bytes,
    })
}

impl Release {
    fn validate(&self, path: &Path, target_id: &str) -> Result<(artifacts::Face, Vec<u8>)> {
        ensure!(
            fs::symlink_metadata(path)?.is_file(),
            "Manager 缓存不是普通文件"
        );
        let mut bytes = Vec::new();
        fs::File::open(path)?
            .take(self.size + 1)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() as u64 == self.size, "Manager 文件大小不匹配");
        ensure!(
            hex::encode(Sha256::digest(&bytes)) == self.sha256,
            "Manager SHA-256 不匹配"
        );
        let face = artifacts::watchface(&bytes)?;
        ensure!(
            face.id == FACE_ID && face.version_code == VERSION && !face.mwz,
            "Manager 表盘 ID 或版本不符"
        );
        // This exact filename immediately precedes the ELF in this pinned
        // release. The hash above authenticates the entire resource.
        let needle = format!("canopus_supervisor-{target_id}.bin\x7fELF");
        ensure!(
            memchr::memmem::find(&bytes, needle.as_bytes()).is_some(),
            "Manager 缺少 {target_id} 的 Supervisor"
        );
        Ok((face, bytes))
    }
}

fn download(tmp: &NamedTempFile, filename: &str, size: u64) -> Result<()> {
    let url = format!(
        "https://raw.githubusercontent.com/Searchstars/Canopus-Manager-AstroBox-Release/{REVISION}/{filename}"
    );
    crate::download::download(tmp, &url, size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::target::TARGETS;
    use velalab_emulator::Model;

    #[test]
    fn corrupted_cache_is_reported_without_replacing_it() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let target = Target::select(Model::find("q66")?, "4.100.179")?;
        let release = select(target.resource)?;
        let path = dir.path().join(release.filename);
        fs::write(&path, b"partial")?;
        assert!(acquire(dir.path(), &target).is_err());
        assert_eq!(fs::read(&path)?, b"partial");
        fs::write(&path, vec![0; release.size as usize])?;
        assert!(acquire(dir.path(), &target).is_err());
        assert_eq!(fs::metadata(&path)?.len(), release.size);
        assert!(select("xmb9").is_err());
        Ok(())
    }

    #[test]
    #[ignore = "downloads the pinned upstream manifest and four Manager files"]
    fn pinned_manifest_and_all_supervisors() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let tmp = NamedTempFile::new()?;
        download(&tmp, "manifest_v2.json", 65536)?;
        let bytes = fs::read(tmp.path())?;
        assert_eq!(
            hex::encode(Sha256::digest(&bytes)),
            "1a333abdae5c4754132c236fc92f5dd759165ae2bdd8d1bfe02999ccaa9be10a"
        );
        let manifest: serde_json::Value = serde_json::from_slice(&bytes)?;
        let mut fresh = 0;
        let mut checked = 0;
        for board in ["n67", "o66", "o66nfc", "p67", "q66", "q66nfc"] {
            let model = Model::find(board)?;
            for &(id, _) in TARGETS {
                let (_, version) = id.rsplit_once('-').unwrap();
                let Ok(target) = Target::select(model, version) else {
                    continue;
                };
                assert_eq!(target.target_id, id);
                let entry = &manifest["downloads"][target.resource];
                let file = acquire(dir.path(), &target)?;
                assert_eq!(file.release.filename, entry["file_name"]);
                assert_eq!(VERSION, entry["versionCode"]);
                assert_eq!(entry["version"], "2.1.1");
                assert_eq!(file.bytes.len() as u64, file.release.size);
                assert!(file.release.validate(&file.path, "unsupported").is_err());
                fresh += usize::from(!file.cached);
                checked += 1;
            }
        }
        assert_eq!((fresh, checked), (4, 19));
        Ok(())
    }
}
