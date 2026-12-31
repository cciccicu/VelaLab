//! Exercise the real YAFFS2 and raw ROMFS image paths without starting a
//! device. Never use a provisioned image as its own reference.
use super::*;
use crate::{Device, peripheral::GNSS_IMAGE, provision::fixtures};
use std::collections::BTreeSet;

fn check_system(storage: &Offline, source: File) -> Result<()> {
    let mut system = storage.files("system")?;
    let mut files = BTreeSet::new();
    let mut dirs = vec![String::new()];
    while let Some(dir) = dirs.pop() {
        let parent = if dir.is_empty() { "/" } else { &dir };
        for entry in system.list(parent)? {
            let path = format!("{dir}/{}", entry.name);
            match entry.kind {
                Kind::Directory => dirs.push(path),
                Kind::File => {
                    ensure!(files.insert(path));
                }
                _ => anyhow::bail!("全新系统卷中含有链接或特殊文件 {path}"),
            }
        }
    }
    ensure!(!files.is_empty() && storage.device.identity().system_files == Some(files.len()));
    let mut embedded = 0;
    fixtures::original_system_files(source, &files, |path, original| {
        let data = system.read(path, original.len())?;
        ensure!(data == original, "YAFFS2 文件内容与原包不一致 {path}");
        if original.starts_with(b"-rom1fs-") {
            let volume =
                Catalog::parse(&data).with_context(|| format!("系统卷内的 ROMFS {path}"))?;
            volume.list("/")?;
            embedded += 1;
        }
        Ok(())
    })?;
    eprintln!(" {} files, {embedded} embedded ROMFS", files.len());
    Ok(())
}

fn check_raw(storage: &Offline, source: File, audio: bool) -> Result<()> {
    let mut zip = zip::ZipArchive::new(source)?;
    let expected = fixtures::ota_romfs(&mut zip)?;
    ensure!(expected.contains_key("resource") && expected.contains_key("audio_img") == audio);
    for (name, (size, logical)) in &expected {
        let archive = storage.romfs(name)?;
        fixtures::compare_romfs(&mut zip, name, *logical, archive.image())?;
        archive.list("/")?;
        if name == "resource" {
            let pages = size.div_ceil(PAGE as u64) as u32;
            ensure!(storage.device.identity().system_pages == Some(pages));
            if let Some(program) = storage.device.firmware.layout.gnss_program {
                let external = std::fs::read(storage.device.path.join(GNSS_IMAGE))?;
                ensure!(
                    archive.read(&format!("/{program}"), LIMIT)? == external,
                    "独立 GNSS 镜像不匹配 {program}"
                );
            }
        }
    }
    eprintln!(" {} raw ROMFS", expected.len());
    Ok(())
}

fn inspect(device: &Device, source: File) -> Result<()> {
    let storage = device.offline()?;
    let layout = nand::installed(&device.path, device.model.storage)?;
    eprint!(
        " system {:?}, audio {:?}, data {:?}",
        layout.system, layout.audio, layout.data
    );
    let firmware = device.firmware;
    let mut data = storage.files("data")?;
    let config = format!("/{}", firmware.layout.quick_app_config);
    let seed = serde_json::to_vec(&serde_json::json!({"fw.version":firmware.version}))?;
    ensure!(
        data.read(&config, seed.len())? == seed,
        "数据卷版本文件不符"
    );
    match device.model.storage {
        Storage::Yaffs { .. } | Storage::IndexedYaffs { .. } => check_system(&storage, source),
        Storage::Resource { .. } => check_raw(&storage, source, layout.audio.is_some()),
        _ => anyhow::bail!("需要 NAND 机型"),
    }
}

#[test]
#[ignore = "needs cached full OTAs for all registered NAND devices"]
fn cached_nand_volumes() -> Result<()> {
    fixtures::cached_devices(
        |s| {
            matches!(
                s,
                Storage::Yaffs { .. } | Storage::IndexedYaffs { .. } | Storage::Resource { .. }
            )
        },
        inspect,
    )
}
