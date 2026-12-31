//! Original OTA integration tests. Use local files only. Create one
//! private, temporary instance at a time through the real import path.
use crate::{Device, Host, Storage, firmware::cache::managed::verified_file, model};
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::Read,
};
use zip::ZipArchive;

pub(crate) fn cached_devices(
    include: fn(Storage) -> bool,
    inspect: fn(&Device, File) -> Result<()>,
) -> Result<()> {
    let cache = velalab_paths::firmware_cache()?;
    let mut inspected = false;
    for model in model::registered().filter(|m| include(m.storage)) {
        for firmware in model.versions {
            let target = format!("{}@{}", model.board, firmware.version);
            eprint!("{target}:");
            let check = || -> Result<()> {
                let source = cache.join(firmware.filename());
                let ota = verified_file(&source, firmware)?;
                let root = tempfile::tempdir_in(velalab_paths::home()?)?;
                let host = Host::new("unused-worker", "unused-qemu", root.path());
                let path = host.path("sample")?;
                let selected = model::Selection { model, firmware };
                let stage = super::prepare(&path)?;
                let config = super::from_ota(stage.path(), &source, selected, &mut |_| {})?;
                crate::write_json(&stage.path().join("device.json"), &config)?;
                super::publish(stage, &path)?;
                inspect(&host.device("sample")?, ota)
            };
            check().with_context(|| target)?;
            inspected = true;
        }
    }
    ensure!(inspected, "没有符合条件的固件");
    Ok(())
}

// Discover ROMFS files from the OTA headers independently of the
// partition list used by provisioning. Check both directions so an
// omitted image cannot silently disappear from this test as well.
pub(crate) fn ota_romfs(zip: &mut ZipArchive<File>) -> Result<BTreeMap<String, (u64, usize)>> {
    let mut expected = BTreeMap::new();
    for index in 0..zip.len() {
        let mut file = zip.by_index(index)?;
        let Some(name) = file
            .name()
            .strip_prefix("vela_")
            .and_then(|s| s.strip_suffix(".bin"))
            .map(str::to_owned)
        else {
            continue;
        };
        let mut header = [0; 12];
        file.read_exact(&mut header)?;
        if &header[..8] == b"-rom1fs-" {
            let length = u32::from_be_bytes(header[8..12].try_into()?) as usize;
            ensure!(expected.insert(name, (file.size(), length)).is_none());
        }
    }
    Ok(expected)
}

// Compare only the logical volume. Original packages may pad it to a
// sector boundary. Keep the second copy bounded even for large app volumes.
pub(crate) fn compare_romfs(
    zip: &mut ZipArchive<File>,
    name: &str,
    logical: usize,
    image: &[u8],
) -> Result<()> {
    ensure!(
        image.len() == logical && logical >= 32,
        "ROMFS 长度不匹配 {name}"
    );
    let mut entry = zip.by_name(&format!("vela_{name}.bin"))?;
    let mut buf = vec![0; logical.min(1 << 20)];
    for bytes in image.chunks(buf.len()) {
        entry.read_exact(&mut buf[..bytes.len()])?;
        ensure!(
            &buf[..bytes.len()] == bytes,
            "ROMFS {name} 与原包内容不一致"
        );
    }
    Ok(())
}

// Match the installed path back to the original archive. Indexed packages
// can stage auxiliary firmware outside /system. Reject ambiguous origins.
pub(crate) fn original_system_files(
    source: File,
    paths: &BTreeSet<String>,
    mut inspect: impl FnMut(&str, &[u8]) -> Result<()>,
) -> Result<()> {
    match super::Source::read(source)? {
        super::Source::Archive(mut zip) => {
            for path in paths {
                let name = path.strip_prefix('/').context("需要根目录内的路径")?;
                let bytes = super::read_entry(&mut zip, name, super::MAX_NAND)?;
                inspect(path, &bytes)?;
            }
        }
        super::Source::Indexed(raw) => {
            let index = super::index::Index::parse(&raw)?;
            let names: BTreeSet<_> = index.paths().collect();
            for name in index.paths().filter_map(|p| p.strip_prefix("/system/")) {
                ensure!(
                    paths.contains(&format!("/{name}")),
                    "遗漏原包中的系统文件 {name}"
                );
            }
            for path in paths {
                let system = format!("/system{path}");
                let staged = format!("/data/ota{path}");
                let original = match (
                    names.contains(system.as_str()),
                    names.contains(staged.as_str()),
                ) {
                    (true, false) => system,
                    (false, true) => staged,
                    _ => anyhow::bail!("无法唯一匹配原包中的系统文件 {path}"),
                };
                let bytes = index.extract(&original, super::MAX_NAND)?;
                inspect(path, &bytes)?;
            }
        }
    }
    Ok(())
}
