//! BES and XRING eMMC. Partition names are used by the guest's mount scripts.
mod exfat;
use super::{manifest::Images, put, words};
use crate::Storage;
use anyhow::{Context, Result, ensure};
use crc::{CRC_32_ISO_HDLC, Crc};
pub(crate) use exfat::format;
use std::{
    fs::File,
    io::{Seek, SeekFrom, Write},
    path::Path,
};
use uuid::Uuid;
use zip::ZipArchive;

const SECTOR: u64 = 512;
const MIB: u64 = 1 << 20;
const CRC: Crc<u32> = Crc::<u32>::new(&CRC_32_ISO_HDLC);
const BASIC_DATA: Uuid = Uuid::from_u128(0xebd0a0a2_b9e5_4433_87c0_68b6b72699c7);
// Names follow the updater and the AP mount script.
const DUAL_NOR_IMAGES: &[&str] = &[
    "vendor",
    "system",
    "app",
    "misc",
    "i18n",
    "font",
    "watchface",
    "quickapp",
];
const S5_IMAGES: &[&str] = &[
    "vendor",
    "system",
    "app",
    "health",
    "misc",
    "i18n",
    "font",
    "watchface",
    "quickapp",
    "cp_image",
    "audio_image",
    "sensor",
    "store",
];
// Quick-app installation needs more than a GiB of free space on /data.
const WRITABLE: &[(&str, u64)] = &[("nv", 32), ("data", 2048), ("userlog", 64)];

pub(crate) struct Image {
    pub name: &'static str,
    pub romfs: bool,
}

/// eMMC partition order on BES boards. Sensor firmware is a raw image.
pub(crate) fn images(storage: Storage) -> Result<impl Iterator<Item = Image>> {
    let (common, extra) = match storage {
        Storage::DualNorEmmc { recovery, .. } => (DUAL_NOR_IMAGES, recovery.then_some("recovery")),
        Storage::Emmc {
            factory_partition, ..
        } => (S5_IMAGES, factory_partition.then_some("factory")),
        _ => anyhow::bail!("该机型不使用 BES eMMC 分区"),
    };
    Ok(common.iter().copied().chain(extra).map(|name| Image {
        name,
        romfs: name != "sensor",
    }))
}

pub(super) fn build(
    dir: &Path,
    zip: &mut ZipArchive<File>,
    manifest: &Images,
    gib: u32,
    selected: crate::model::Selection,
    data: &std::collections::BTreeMap<&str, Vec<u8>>,
    report: &mut dyn FnMut(crate::CreateProgress),
) -> Result<()> {
    let model = selected.model;
    write_gpt(dir, gib, 0, |disk, add| {
        for Image { name, romfs } in images(model.storage)? {
            let file = format!("vela_{name}.bin");
            let part = manifest.open(zip, &file, u64::from(gib) << 30)?;
            let bytes = part.size();
            let offset = add(name, bytes)?;
            disk.seek(SeekFrom::Start(offset))?;
            part.copy_to(&mut *disk, romfs)?;
            if name == "vendor"
                && let Some(program) = selected.firmware.layout.gnss_program
            {
                crate::peripheral::vendor_gnss(dir, offset, bytes, program)?;
            }
        }
        report(crate::CreateProgress::WritingData);
        for &(name, mib) in WRITABLE {
            let name = match (name, model.storage) {
                ("userlog", Storage::DualNorEmmc { log_partition, .. }) => log_partition,
                _ => name,
            };
            let offset = add(name, mib * MIB)?;
            if name == "data" {
                format(disk, offset, mib * MIB, data)?;
            }
        }
        Ok(())
    })
}

/// GPT LBAs are relative to the eMMC user area. The closure receives
/// absolute file offsets after any boot/RPMB partitions in the backing file.
pub(crate) fn write_gpt(
    dir: &Path,
    gib: u32,
    user_offset: u64,
    fill: impl FnOnce(&mut File, &mut dyn FnMut(&str, u64) -> Result<u64>) -> Result<()>,
) -> Result<()> {
    let size = u64::from(gib) << 30;
    let sectors = size / SECTOR;
    let mut disk = File::create(dir.join("emmc.img"))?;
    #[cfg(windows)]
    crate::sparse::enable_if_supported(&disk);
    disk.set_len(user_offset.checked_add(size).context("eMMC 容量溢出")?)?;
    let mut table = [0u8; 128 * 128];
    let mut start = MIB;
    let mut entries = table.chunks_exact_mut(128);
    let mut add = |name: &str, len: u64| -> Result<u64> {
        ensure!(len > 0 && len <= size, "无效的 eMMC 分区大小 {name}");
        let end = start + len.next_multiple_of(MIB);
        ensure!(end <= size - 34 * SECTOR, "eMMC 分区 {name} 超出磁盘容量");
        let entry = entries.next().context("GPT 分区过多")?;
        put(entry, 0, &BASIC_DATA.to_bytes_le());
        put(entry, 16, &Uuid::new_v4().to_bytes_le());
        put(entry, 32, &(start / SECTOR).to_le_bytes());
        put(entry, 40, &(end / SECTOR - 1).to_le_bytes());
        for (dest, unit) in entry[56..].chunks_exact_mut(2).zip(name.encode_utf16()) {
            dest.copy_from_slice(&unit.to_le_bytes());
        }
        Ok(user_offset + std::mem::replace(&mut start, end))
    };
    fill(&mut disk, &mut add)?;

    let mut mbr = [0u8; 512];
    put(&mut mbr, 446, &[0, 0, 2, 0, 0xee, 0xff, 0xff, 0xff]);
    words(
        &mut mbr,
        454,
        &[1, (sectors - 1).min(u32::MAX.into()) as u32],
    );
    put(&mut mbr, 510, &[0x55, 0xaa]);
    let guid = Uuid::new_v4();
    let table_crc = CRC.checksum(&table);
    let header = |current: u64, other: u64, entries: u64| {
        let mut h = [0u8; 512];
        put(&mut h, 0, b"EFI PART");
        words(&mut h, 8, &[0x10000, 92]);
        put(&mut h, 24, &current.to_le_bytes());
        put(&mut h, 32, &other.to_le_bytes());
        put(&mut h, 40, &34u64.to_le_bytes());
        put(&mut h, 48, &(sectors - 34).to_le_bytes());
        put(&mut h, 56, &guid.to_bytes_le());
        put(&mut h, 72, &entries.to_le_bytes());
        words(&mut h, 80, &[128, 128, table_crc]);
        let crc = CRC.checksum(&h[..92]);
        words(&mut h, 16, &[crc]);
        h
    };
    disk.seek(SeekFrom::Start(user_offset))?;
    disk.write_all(&mbr)?;
    disk.write_all(&header(1, sectors - 1, 2))?;
    disk.write_all(&table)?;
    disk.seek(SeekFrom::Start(user_offset + (sectors - 33) * SECTOR))?;
    disk.write_all(&table)?;
    disk.write_all(&header(sectors - 1, 1, sectors - 33))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Model;

    #[test]
    fn bes_images_follow_the_board_and_leave_sensor_firmware_raw() -> Result<()> {
        for (board, count, last, raw_sensor) in [
            ("o62", 8, "quickapp", false),
            ("n62w", 9, "recovery", false),
            ("q63", 13, "store", true),
            ("p62", 14, "factory", true),
        ] {
            let model = Model::select(board, None)?.model;
            let parts: Vec<_> = images(model.storage)?.collect();
            assert_eq!(parts.len(), count, "{board}");
            assert_eq!(parts.last().unwrap().name, last, "{board}");
            let raw: Vec<_> = parts
                .iter()
                .filter(|image| !image.romfs)
                .map(|image| image.name)
                .collect();
            assert_eq!(raw, if raw_sensor { vec!["sensor"] } else { vec![] });
        }
        assert!(images(Model::select("o65m", None)?.model.storage).is_err());
        Ok(())
    }
}
