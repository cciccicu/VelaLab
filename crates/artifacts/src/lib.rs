// SPDX-License-Identifier: AGPL-3.0-only
//! Local preflight uses the same AstroBox parsers as the worker. It cannot
//! establish whether a guest accepts a file, or which target a guest runs.
use anyhow::{Context, Result, ensure};
use corelib::device::{
    canopus::package,
    xiaomi::{config::ResConfig, resutils},
};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::HashSet,
    fs,
    io::{self, Cursor, Read},
    path::{Path, PathBuf},
};

pub use corelib::device::canopus::{
    CANOPUS_ABI_MAJOR as ABI_MAJOR, CANOPUS_ABI_MINOR as ABI_MINOR,
    is_valid_module_id as valid_module_id,
};

pub use package::RESOURCE_MAX;

/// Supervisor validates flat resource names more strictly than Core's TAR
/// parser (canopus_supervisor_upload.c, CANOPUS_FS_NAME_MAX).
pub fn check_resource_name(name: &str) -> Result<()> {
    ensure!(
        (1..=63).contains(&name.len())
            && !name.starts_with('.')
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
        "Supervisor 资源名 {name:?} 无效，须为 1 至 63 字节的 ASCII 字母、数字、点、下划线或短横线，不能以点开头"
    );
    Ok(())
}

pub fn read_file(path: &Path) -> Result<Vec<u8>> {
    let meta = fs::metadata(path).with_context(|| format!("无法读取 {}", path.display()))?;
    ensure!(
        meta.is_file() && meta.len() != 0,
        "产物不是非空普通文件 {}",
        path.display()
    );
    fs::read(path).with_context(|| format!("无法读取产物 {}", path.display()))
}

#[derive(Debug, Serialize)]
pub struct RpkInfo {
    pub package: String,
    pub version_code: i64,
    pub version_name: Option<String>,
    pub toolkit: Option<String>,
    pub bytecode: bool,
    /// Presence only. This is deliberately not a signature trust decision.
    pub certificate_present: bool,
}

pub fn rpk(data: &[u8]) -> Result<RpkInfo> {
    let mut archive = zip::ZipArchive::new(Cursor::new(data)).context("RPK ZIP 无效")?;
    let mut names = HashSet::new();
    let mut total = 0_u64;
    let mut certificate_present = false;
    let mut app = false;
    let mut bytecode = false;
    let mut manifest = None;
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        ensure!(
            entry.enclosed_name().is_some() && names.insert(entry.name().to_owned()),
            "RPK 路径无效或重复 {}",
            entry.name()
        );
        total = total.saturating_add(entry.size());
        ensure!(total <= 256 * 1024 * 1024, "RPK 解压后超过 256 MiB");
        let size = entry.size();
        if entry.name() == "manifest.json" {
            ensure!(size <= 4 * 1024 * 1024, "RPK manifest 过大");
            let mut bytes = Vec::with_capacity(size as usize);
            let actual = entry.take(size + 1).read_to_end(&mut bytes)?;
            ensure!(actual as u64 == size, "RPK manifest 大小不符");
            manifest =
                Some(serde_json::from_slice::<Value>(&bytes).context("RPK manifest.json 无效")?);
        } else if !entry.is_dir() && entry.size() != 0 {
            match entry.name() {
                "app.jsc" => {
                    bytecode = true;
                    app = true;
                }
                "app.js" => app = true,
                "META-INF/CERT" => certificate_present = true,
                _ => {}
            }
            // Drain to EOF for the zip reader's CRC check. Never extract a path.
            let count = io::copy(&mut entry.take(size + 1), &mut io::sink())?;
            ensure!(count == size, "RPK 条目大小不符");
        }
    }
    let manifest = manifest.context("RPK 根目录缺少 manifest.json")?;
    let package = manifest["package"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .context("RPK 缺少包名")?;
    let version_code = manifest["versionCode"]
        .as_i64()
        .context("RPK 缺少整数 versionCode")?;
    ensure!(
        u32::try_from(version_code).is_ok(),
        "RPK versionCode 超出设备协议范围"
    );
    ensure!(app, "RPK 缺少非空应用入口 app.jsc 或 app.js");
    Ok(RpkInfo {
        package: package.to_owned(),
        version_code,
        version_name: manifest["versionName"].as_str().map(str::to_owned),
        toolkit: manifest["packageInfo"]["toolkit"]
            .as_str()
            .map(str::to_owned),
        bytecode,
        certificate_present,
    })
}

pub fn valid_face_id(id: &str) -> bool {
    (1..=24).contains(&id.len())
        && id.bytes().any(|b| b.is_ascii_alphanumeric())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

#[derive(Debug, Serialize)]
pub struct Face {
    pub id: String,
    pub version_code: Option<u32>,
    pub mwz: bool,
}

pub fn watchface(data: &[u8]) -> Result<Face> {
    let mwz = resutils::is_zip(data);
    let layout = ResConfig::default();
    let mut resource_id = None;
    if mwz {
        // Resource utilities may read the complete inner bin. Reject oversized
        // entries before asking the shared parser to allocate a buffer.
        let mut zip = zip::ZipArchive::new(Cursor::new(data)).context("MWZ 容器无效")?;
        let mut total = 0_u64;
        let mut names = HashSet::new();
        let mut root_bin = None;
        let mut any_bin = None;
        for index in 0..zip.len() {
            let file = zip.by_index(index)?;
            total = total.saturating_add(file.size());
            ensure!(total <= 256 * 1024 * 1024, "MWZ 解压后超过 256 MiB");
            ensure!(
                file.enclosed_name().is_some() && names.insert(file.name().to_owned()),
                "MWZ 路径无效或重复 {}",
                file.name()
            );
            ensure!(file.name() != "manifest.json", "快应用不是 MWZ 表盘");
            // Same bin selection as AstroBox's get_watchface_version_code.
            // XML can override the ID lookup but never the actual payload.
            if !file.is_dir() && file.name().to_ascii_lowercase().ends_with(".bin") {
                any_bin.get_or_insert(index);
                if !file.name().contains('/') {
                    root_bin.get_or_insert(index);
                }
            }
            let size = file.size();
            ensure!(
                io::copy(&mut file.take(size + 1), &mut io::sink())? == size,
                "MWZ 条目大小不符"
            );
        }
        let index = root_bin.or(any_bin).context("MWZ 缺少表盘 bin 文件")?;
        let mut header = vec![0; layout.watchface_id_offset + layout.watchface_id_field_len];
        zip.by_index(index)?
            .read_exact(&mut header)
            .context("MWZ 内部表盘文件头被截断")?;
        ensure!(
            resutils::get_watchface_version_code(&header).is_some(),
            "MWZ 内部表盘文件头无效"
        );
        resource_id =
            Some(resutils::get_watchface_id(&header, &layout).context("MWZ 内部表盘缺少 ID")?);
    } else {
        ensure!(
            data.starts_with(&[0x5a, 0xa5, 0x34, 0x12]),
            "缺少小米表盘文件头"
        );
    }
    let id = resutils::get_watchface_id(data, &layout).context("表盘 ID 无效或文件被截断")?;
    if let Some(actual) = resource_id {
        ensure!(
            id == actual,
            "MWZ 声明的 ID {id} 与内部表盘 ID {actual} 不符"
        );
    }
    let version_code = resutils::get_watchface_version_code(data);
    // Core can recover an ID from description.xml alone. Deployment needs
    // the actual Xiaomi resource, including its declared version, as well.
    ensure!(
        !mwz || version_code.is_some(),
        "MWZ 缺少有效的小米表盘 bin 文件"
    );
    ensure!(valid_face_id(&id), "表盘 ID 无效");
    Ok(Face {
        id,
        version_code,
        mwz,
    })
}

mod elf;
mod native;
pub use native::{
    NativeManifest, NativeTarget, native, native_header, prepare_native, unsupported_container,
};

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Contents {
    QuickApp(RpkInfo),
    Watchface(Face),
    Canopus(NativeManifest),
}

#[derive(Debug, Serialize)]
pub struct Inspection {
    pub path: PathBuf,
    pub bytes: u64,
    #[serde(flatten)]
    pub contents: Contents,
}

pub fn inspect_artifact(path: &Path, target: Option<&str>) -> Result<Inspection> {
    let path =
        dunce::canonicalize(path).with_context(|| format!("找不到产物 {}", path.display()))?;
    let data = read_file(&path)?;
    inspect_bytes(path, &data, target)
}

pub fn inspect_bytes(path: PathBuf, data: &[u8], target: Option<&str>) -> Result<Inspection> {
    let contents = (|| -> Result<_> {
        if native_header(data) {
            return Ok(Contents::Canopus(native(data, target)?));
        }
        let named_module = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("canopus"));
        if named_module && target.is_some() {
            return Err(unsupported_container());
        }
        ensure!(target.is_none(), "仅 Canopus 包使用固件 target_id 校验");
        if data.starts_with(b"PK\x03\x04") {
            let zip = zip::ZipArchive::new(Cursor::new(data)).context("ZIP 无效")?;
            if zip.file_names().any(|n| n == "manifest.json") {
                return Ok(Contents::QuickApp(rpk(data)?));
            }
        }
        match watchface(data) {
            Ok(face) => Ok(Contents::Watchface(face)),
            Err(_) if named_module => Err(unsupported_container()),
            Err(e) => Err(e),
        }
    })()
    .with_context(|| format!("检查产物 {}", path.display()))?;
    Ok(Inspection {
        path,
        bytes: data.len() as u64,
        contents,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::{ZipWriter, write::FileOptions};

    #[test]
    fn mwz_must_match_its_binary_identity_including_leading_zeroes() {
        fn wrap(id: &str, res: &[u8]) -> Vec<u8> {
            let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
            zip.start_file("description.xml", FileOptions::default())
                .unwrap();
            write!(zip, "<theme><_id>{id}</_id></theme>").unwrap();
            zip.start_file("preview/icon.bin", FileOptions::default())
                .unwrap();
            zip.write_all(b"thumbnail").unwrap();
            zip.start_file("resource.bin", FileOptions::default())
                .unwrap();
            zip.write_all(res).unwrap();
            zip.finish().unwrap().into_inner()
        }
        let mut header = [0; 64];
        header[..4].copy_from_slice(&[0x5a, 0xa5, 0x34, 0x12]);
        header[40..45].copy_from_slice(b"00123");
        assert_eq!(watchface(&wrap("00123", &header)).unwrap().id, "00123");
        assert!(watchface(&wrap("123", &header)).is_err());
        assert!(watchface(&wrap("00123", &header[..8])).is_err());
        header[40..45].fill(0);
        assert!(watchface(&wrap("00123", &header)).is_err());
    }

    #[test]
    fn an_xml_id_without_a_watchface_binary_is_not_a_deployable_artifact() {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("description.xml", FileOptions::default())
            .unwrap();
        zip.write_all(b"<theme><_id>123456</_id></theme>").unwrap();
        let data = zip.finish().unwrap().into_inner();
        assert!(watchface(&data).is_err());
        assert!(watchface(&[0x5a, 0xa5, 0x34, 0x12, 0, 0, 0, 0]).is_err());
        assert!(watchface(b"not a watchface").is_err());
    }
}
