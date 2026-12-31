//! Compare the separate peripheral images against the original vendor
//! directory, independently of the stream parser used during import.
use super::*;
use crate::{
    model::{Nfc, XringBoard},
    peripheral::check_xring_vendor,
    provision::fixtures::{cached_devices, compare_romfs, ota_romfs},
};

struct Program {
    kind: &'static str,
    name: String,
    bytes: Range<usize>,
}

fn programs(board: &XringBoard, catalog: &Catalog) -> Result<[Program; 3]> {
    // Some volumes also ship an image for a different NFC chip.
    let extension = match board.nfc {
        Nfc::Sn220 => ".cesfwu",
        Nfc::Thn31 => ".bin",
    };
    let mut candidates = catalog
        .list("/nfc")?
        .into_iter()
        .filter(|e| e.kind == Kind::File && e.name.ends_with(extension));
    let nfc = candidates.next().context("没有 NFC 程序")?;
    ensure!(candidates.next().is_none(), "NFC 程序不唯一");
    let image = |kind, dir: &str, name: &str| -> Result<Program> {
        let path = format!("/{dir}/{name}");
        let bytes = catalog.file(&path, LIMIT)?;
        ensure!(!bytes.is_empty(), "{path} 为空");
        Ok(Program {
            kind,
            name: name.into(),
            bytes,
        })
    };
    Ok([
        image("gnss", "gps", board.gnss)?,
        image("touch", "touch", board.touch)?,
        image("nfc", "nfc", &nfc.name)?,
    ])
}

#[test]
#[ignore = "needs cached full OTAs for registered XRING watches"]
fn cached_xring_vendor_keeps_each_external_program() -> Result<()> {
    for model in crate::model::registered() {
        let Some(board) = &model.xring else { continue };
        for fw in model.versions {
            let raw = verified_volume(fw, "vela_vendor.bin", LIMIT as u64)?;
            let catalog = Catalog::parse(&raw)?;
            let original = &raw[..word(&raw, 8)];
            let mut marked = with_marker(original)?;
            check_xring_vendor(board, original, &marked)?;
            let expected = programs(board, &catalog)?;
            eprintln!("{}@{} NFC {}", model.board, fw.version, expected[2].name);
            for p in expected {
                let byte = p.bytes.end - 1;
                marked[byte] ^= 1;
                ensure!(
                    check_xring_vendor(board, original, &marked).is_err(),
                    "未阻止替换 {}",
                    p.name
                );
                marked[byte] ^= 1;
            }
        }
    }
    Ok(())
}

fn check_vendor(storage: &Offline, image: &Archive, start: u64) -> Result<()> {
    let device = &storage.device;
    let board = device.model.xring.as_ref().context("缺少玄戒机型")?;
    let info: serde_json::Value = crate::read_json(&device.path.join("xring.json"))?;
    ensure!(info["rpmb_bytes"] == 4 << 20 && info["user_offset"] == 4 << 20);
    let expected = programs(board, &image.catalog)?;
    if (device.model.board, device.firmware.version) == ("o62m", "3.1.115") {
        for (program, (name, len)) in expected.iter().zip([
            ("gnss_CM4.bin", 1_536_591),
            ("hyn_o62m_9217_fw.bin", 32_640),
            ("sn220tu.cesfwu", 205_074),
        ]) {
            ensure!(program.name == name && program.bytes.len() == len);
        }
    }
    for p in expected {
        let kind = p.kind;
        let record = &info["peripherals"][kind];
        let offset = start + p.bytes.start as u64;
        let actual = std::fs::read(device.path.join(format!("xring-{kind}.bin")))?;
        ensure!(
            record["source"] == p.name
                && record["bytes"] == p.bytes.len()
                && record["offset"] == offset
                && actual == image.image()[p.bytes],
            "外设程序与原包 vendor 内容或位置不一致 {kind}"
        );
        eprintln!("  {kind}: {} at {offset}, {} bytes", p.name, actual.len());
    }
    Ok(())
}

fn inspect_xring(device: &crate::Device, source: File) -> Result<()> {
    let storage = device.offline()?;
    let mut zip = zip::ZipArchive::new(source)?;
    let mut expected = ota_romfs(&mut zip)?;
    let board = storage
        .device
        .model
        .xring
        .as_ref()
        .context("缺少玄戒机型")?;
    for &name in board.romfs {
        let part = storage.partition(name)?;
        let (size, logical) = expected
            .remove(name)
            .with_context(|| format!("原包缺少 ROMFS {name}"))?;
        ensure!(part.bytes == size.next_multiple_of(1 << 20));
        let archive = storage.romfs(name)?;
        compare_romfs(&mut zip, name, logical, archive.image())?;
        if name == "vendor" {
            check_vendor(&storage, &archive, part.start)?;
        }
    }
    ensure!(expected.is_empty(), "遗漏原包 ROMFS {expected:?}");
    let data = storage.partition("user_data")?;
    ensure!(data.bytes == 2 << 30);
    let entries = storage.files("user_data")?.list("/")?;
    ensure!(storage.files("ppt")?.read("/boot_flag.txt", 128)? == b"resetcause_flag=1\n");
    eprintln!(
        "  {} ROMFS, user_data at {} MiB, {} entries",
        board.romfs.len(),
        data.start >> 20,
        entries.len()
    );
    Ok(())
}

#[test]
#[ignore = "needs cached full OTAs for registered XRING watches"]
fn cached_xring_emmc_volumes() -> Result<()> {
    cached_devices(|s| matches!(s, Storage::XringEmmc { .. }), inspect_xring)
}
