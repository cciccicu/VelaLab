// SPDX-License-Identifier: AGPL-3.0-only
//! Offline package inspection. Transport, runtime policy and device target
//! discovery belong to the companion, never to this crate.
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::HashSet,
    fs,
    io::{self, Cursor, Read},
    path::{Path, PathBuf},
};

pub use native::{ABI_MAJOR, ABI_MINOR, RESOURCE_MAX, valid_module_id};
pub use velalab_watchface_format::{
    Face, package::load as unpack_watchface, valid_face_id, watchface,
};

/// Flat resource names as accepted by the Supervisor
/// (canopus_supervisor_upload.c, CANOPUS_FS_NAME_MAX).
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

fn read_rpk_manifest(entry: zip::read::ZipFile<'_>) -> Result<Value> {
    let size = entry.size();
    ensure!(size <= 4 * 1024 * 1024, "RPK manifest 过大");
    let mut bytes = Vec::with_capacity(size as usize);
    let actual = entry.take(size + 1).read_to_end(&mut bytes)?;
    ensure!(actual as u64 == size, "RPK manifest 大小不符");
    serde_json::from_slice(&bytes).context("RPK manifest.json 无效")
}

/// Check the application entry and root manifest without decompressing all assets.
pub fn rpk_manifest(path: &Path) -> Result<Value> {
    let file = fs::File::open(path).with_context(|| format!("无法读取 {}", path.display()))?;
    let mut archive = zip::ZipArchive::new(file).context("RPK ZIP 无效")?;
    ensure!(
        ["app.js", "app.jsc"].iter().any(|name| archive
            .by_name(name)
            .is_ok_and(|entry| entry.is_file() && entry.size() > 0)),
        "RPK 缺少非空应用入口 app.jsc 或 app.js"
    );
    let entry = archive
        .by_name("manifest.json")
        .context("RPK 根目录缺少 manifest.json")?;
    read_rpk_manifest(entry)
}

/// The build event and the installer identify a package by the same wire fields.
#[doc(hidden)]
pub fn rpk_identity(manifest: &Value) -> Result<(&str, i64)> {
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
    Ok((package, version_code))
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
            manifest = Some(read_rpk_manifest(entry)?);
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
    let (package, version_code) = rpk_identity(&manifest)?;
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
    Canopus(Box<NativeManifest>),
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
            return Ok(Contents::Canopus(Box::new(native(data, target)?)));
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
