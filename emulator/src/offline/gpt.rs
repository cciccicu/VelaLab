//! Resolve a GPT partition relative to the eMMC user area, excluding
//! XRING's independent RPMB. Verify both copies before trusting an offset.
use super::{
    Offline, regular,
    volume::{read_at, wide, word},
};
use crate::Storage;
use anyhow::{Context, Result, ensure};
use crc::{CRC_32_ISO_HDLC, Crc};
use serde::Deserialize;
use std::{collections::BTreeMap, fs::File, ops::Range};

const CRC: Crc<u32> = Crc::<u32>::new(&CRC_32_ISO_HDLC);
const SECTOR: u64 = 512;

pub(super) struct Partition {
    pub start: u64,
    pub bytes: u64,
}

impl Offline {
    pub(super) fn partition(&self, name: &str) -> Result<Partition> {
        let (gib, user) = match self.device.model.storage {
            Storage::Emmc { gib, .. } | Storage::DualNorEmmc { gib, .. } => (gib, 0),
            Storage::XringEmmc { gib } => (gib, crate::xring::RPMB),
            _ => anyhow::bail!("该实例没有 eMMC"),
        };
        let mut file = regular(&self.device.path.join("emmc.img"))?;
        let bytes = u64::from(gib) << 30;
        ensure!(
            file.metadata()?.len() == user + bytes,
            "eMMC 容量与机型不符"
        );
        let table = partitions(&mut file, user, bytes / SECTOR)?;
        if table.relocated {
            check_xring_import(&self.device, &table.ranges, bytes)?;
        }
        let span = table
            .ranges
            .get(name)
            .with_context(|| format!("没有 eMMC 分区 {name}"))?;
        Ok(Partition {
            start: user + span.start * SECTOR,
            bytes: (span.end - span.start) * SECTOR,
        })
    }
}

type Ranges = BTreeMap<String, Range<u64>>;
struct Table {
    ranges: Ranges,
    relocated: bool,
}

// A firmware-written XRING table is only usable when every range still
// agrees with the absolute offsets recorded at import. Do not infer a
// missing partition from xring.json or use the record to repair a GPT.
fn check_xring_import(device: &crate::Device, ranges: &Ranges, bytes: u64) -> Result<()> {
    #[derive(Deserialize)]
    struct Import {
        board: String,
        version: String,
        user_offset: u64,
        user_bytes: u64,
        partitions: Vec<Entry>,
    }
    #[derive(Deserialize)]
    struct Entry {
        name: String,
        offset: u64,
        bytes: u64,
    }
    let file = regular(&device.path.join("xring.json"))?;
    let import: Import = serde_json::from_reader(file)?;
    ensure!(
        import.board == device.model.board
            && import.version == device.firmware.version
            && import.user_offset == crate::xring::RPMB
            && import.user_bytes == bytes
            && import.partitions.len() == ranges.len(),
        "玄戒 GPT 与导入记录不符"
    );
    let recorded: BTreeMap<_, _> = import
        .partitions
        .into_iter()
        .map(|entry| (entry.name, (entry.offset, entry.bytes)))
        .collect();
    for (name, span) in ranges {
        let offset = crate::xring::RPMB + span.start * SECTOR;
        let len = (span.end - span.start) * SECTOR;
        ensure!(
            recorded.get(name) == Some(&(offset, len)),
            "玄戒 GPT 分区偏移或长度改变 {name}"
        );
    }
    Ok(())
}

fn partitions(file: &mut File, user: u64, sectors: u64) -> Result<Table> {
    ensure!(sectors > 68, "GPT 空间不足");
    let mut primary = [0; 512];
    read_at(file, user + SECTOR, &mut primary)?;
    // XRING can move its secondary header one sector earlier on boot.
    // Both headers still report LBA 2, but the second table is physically
    // stored 32 sectors before the relocated header. The old last sector
    // can still contain a valid, obsolete header. Never fall back to it.
    let relocated = user == crate::xring::RPMB && wide(&primary, 32) == sectors - 2;
    let backup = if relocated { sectors - 2 } else { sectors - 1 };
    let count = if relocated { word(&primary, 80) } else { 128 };
    ensure!((1..=128).contains(&count), "GPT 分区数越界");
    let mut secondary = [0; 512];
    read_at(file, user + backup * SECTOR, &mut secondary)?;
    let mut previous = None;
    for (mut header, current, other, entries) in
        [(primary, 1, backup, 2), (secondary, backup, 1, backup - 32)]
    {
        let sum = word(&header, 16);
        header[16..20].fill(0);
        ensure!(
            header.starts_with(b"EFI PART")
                && word(&header, 8) == 0x10000
                && word(&header, 12) == 92
                && CRC.checksum(&header[..92]) == sum
                && wide(&header, 24) == current
                && wide(&header, 32) == other
                && wide(&header, 40) == 34
                && wide(&header, 48) == sectors - 34
                && wide(&header, 72) == if relocated { 2 } else { entries }
                && word(&header, 80) == count
                && word(&header, 84) == 128,
            "GPT 头部校验或几何参数错误"
        );
        let mut table = vec![0; 128 * 128];
        read_at(file, user + entries * SECTOR, &mut table)?;
        ensure!(
            CRC.checksum(&table[..count as usize * 128]) == word(&header, 88)
                && table[count as usize * 128..].iter().all(|&b| b == 0),
            "GPT 分区表校验失败"
        );
        let copy = (header[56..72].to_vec(), table);
        ensure!(
            previous.as_ref().is_none_or(|p| p == &copy),
            "GPT 主备副本不一致"
        );
        previous = Some(copy);
    }
    let mut partitions = BTreeMap::new();
    let mut spans = Vec::new();
    for entry in previous.context("缺少 GPT 分区表")?.1.chunks_exact(128) {
        if entry[..16] == [0; 16] {
            continue;
        }
        let units: Vec<_> = entry[56..]
            .chunks_exact(2)
            .map(|u| u16::from_le_bytes([u[0], u[1]]))
            .take_while(|&u| u != 0)
            .collect();
        let name = String::from_utf16(&units)?;
        let start = wide(entry, 32);
        let last = wide(entry, 40);
        ensure!(
            !name.is_empty() && 34 <= start && start <= last && last < backup - 32,
            "GPT 分区名称为空或越界"
        );
        ensure!(
            partitions.insert(name, start..last + 1).is_none(),
            "GPT 分区名重复"
        );
        spans.push((start, last));
    }
    spans.sort_unstable();
    ensure!(spans.windows(2).all(|w| w[0].1 < w[1].0), "GPT 分区重叠");
    ensure!(
        !relocated || partitions.len() == count as usize,
        "玄戒 GPT 有空表项"
    );
    Ok(Table {
        ranges: partitions,
        relocated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        offline::{tests::fixture, volume::write_at},
        provision::{
            self,
            emmc::{self, write_gpt},
        },
    };

    fn inspect_images(storage: &Offline, source: File) -> Result<()> {
        let mut zip = zip::ZipArchive::new(source)?;
        let mut expected = provision::fixtures::ota_romfs(&mut zip)?;
        let medium = storage.device.model.storage;
        let mut nv_start = 1 << 20;
        for &(size, _) in expected.values() {
            nv_start += size.next_multiple_of(1 << 20);
        }
        // BEST1600 boards with a sensor image keep it on BTH NOR.
        let mut sensor = match medium {
            Storage::Emmc { .. } => {
                let raw = provision::read_entry(&mut zip, "vela_sensor.bin", 64 << 20)?;
                nv_start += (raw.len() as u64).next_multiple_of(1 << 20);
                Some(raw)
            }
            Storage::DualNorEmmc { sensor: true, .. } => {
                let raw = provision::read_entry(&mut zip, "vela_sensor.bin", 1 << 20)?;
                check_sensor(storage, "bth-nor.img", 0x2bf000, &raw)?;
                None
            }
            _ => None,
        };
        ensure!(
            storage.partition("nv")?.start == nv_start,
            "nv 起点与 OTA 不符"
        );
        for image in emmc::images(medium)? {
            let name = image.name;
            let partition = storage.partition(name)?;
            if !image.romfs {
                ensure!(name == "sensor");
                let raw = sensor.take().context("不应有传感器分区")?;
                ensure!(partition.bytes == (raw.len() as u64).next_multiple_of(1 << 20));
                check_sensor(storage, "emmc.img", partition.start, &raw)?;
                continue;
            }
            let (size, length) = expected
                .remove(name)
                .with_context(|| format!("OTA 缺少 ROMFS 卷 {name}"))?;
            ensure!(partition.bytes == size.next_multiple_of(1 << 20));
            let volume = storage
                .romfs(name)
                .with_context(|| format!("读取 ROMFS 卷 {name}"))?;
            provision::fixtures::compare_romfs(&mut zip, name, length, volume.image())?;
            let count = volume.list("/")?.len();
            eprintln!("  {name}: {count} entries, {length} bytes");
        }
        ensure!(sensor.is_none(), "未检查传感器分区");
        ensure!(
            expected.is_empty(),
            "OTA 中有未映射的 ROMFS 卷 {expected:?}"
        );
        Ok(())
    }

    fn check_sensor(storage: &Offline, name: &str, start: u64, raw: &[u8]) -> Result<()> {
        let mut disk = File::open(storage.device.path.join(name))?;
        let mut readback = vec![0; raw.len()];
        read_at(&mut disk, start, &mut readback)?;
        ensure!(readback == raw, "传感器固件写入不一致");
        eprintln!("  sensor: {} bytes on {name}", raw.len());
        Ok(())
    }

    fn inspect_watch(device: &crate::Device, source: File) -> Result<()> {
        let storage = device.offline()?;
        let nv = storage.partition("nv")?;
        let data = storage.partition("data")?;
        ensure!(nv.start + nv.bytes == data.start && nv.bytes == 32 << 20);
        ensure!(data.bytes == 2048 << 20);
        let entries = storage.files("data")?.list("/")?;
        eprintln!(
            " data at {} MiB, {} entries",
            data.start >> 20,
            entries.len()
        );
        inspect_images(&storage, source)
    }

    /// Provision one temporary instance at a time. No running guest is needed.
    #[test]
    #[ignore = "needs cached full OTAs for registered BES eMMC watches"]
    fn cached_bes_emmc_volumes() -> Result<()> {
        provision::fixtures::cached_devices(
            |storage| matches!(storage, Storage::Emmc { .. } | Storage::DualNorEmmc { .. }),
            inspect_watch,
        )
    }

    #[test]
    fn partition_offsets_exclude_rpmb_and_corrupt_backup_is_rejected() -> Result<()> {
        for (board, user) in [("q63", 0), ("o65m", crate::xring::RPMB)] {
            let root = tempfile::tempdir()?;
            let d = fixture(root.path(), board)?;
            write_gpt(&d.path, 4, user, |_, add| {
                add("vendor", 12345)?;
                add("data", 2 << 20)?;
                Ok(())
            })?;
            let guard = d.offline()?;
            let part = guard.partition("data")?;
            assert_eq!(part.start, user + (2 << 20));
            assert_eq!(part.bytes, 2 << 20);
            assert!(guard.partition("missing").is_err());
            let mut file = File::options().write(true).open(d.path.join("emmc.img"))?;
            write_at(&mut file, user + (4u64 << 30) - 512, b"BAD")?;
            assert!(guard.partition("data").is_err());
        }
        Ok(())
    }

    #[test]
    fn overlapping_and_duplicate_entries_are_rejected_even_with_valid_checksums() -> Result<()> {
        for same_name in [false, true] {
            let root = tempfile::tempdir()?;
            write_gpt(root.path(), 1, 0, |_, add| {
                add("data", 1 << 20)?;
                add(if same_name { "data" } else { "more" }, 1 << 20)?;
                Ok(())
            })?;
            let mut file = File::options()
                .read(true)
                .write(true)
                .open(root.path().join("emmc.img"))?;
            let sectors = 1u64 << 21;
            if !same_name {
                for (h, t) in [(1, 2), (sectors - 1, sectors - 33)] {
                    let mut header = [0; 512];
                    let mut table = [0; 16384];
                    read_at(&mut file, h * 512, &mut header)?;
                    read_at(&mut file, t * 512, &mut table)?;
                    table.copy_within(32..48, 160);
                    header[88..92].copy_from_slice(&CRC.checksum(&table).to_le_bytes());
                    header[16..20].fill(0);
                    let crc = CRC.checksum(&header[..92]);
                    header[16..20].copy_from_slice(&crc.to_le_bytes());
                    write_at(&mut file, h * 512, &header)?;
                    write_at(&mut file, t * 512, &table)?;
                }
            }
            assert!(partitions(&mut file, 0, sectors).is_err());
        }
        Ok(())
    }

    #[test]
    fn xring_relocated_tables_must_match_each_other_and_the_import() -> Result<()> {
        const USER: u64 = crate::xring::RPMB;
        const SIZE: u64 = 4 << 30;
        const BACKUP: u64 = SIZE / 512 - 2;
        let root = tempfile::tempdir()?;
        let d = fixture(root.path(), "o65m")?;
        write_gpt(&d.path, 4, USER, |_, add| {
            add("vendor", 1 << 20)?;
            add("user_data", 2 << 20)?;
            Ok(())
        })?;
        let guard = d.offline()?;
        let mut disk = File::options()
            .read(true)
            .write(true)
            .open(d.path.join("emmc.img"))?;
        let mut primary = [0; 512];
        let mut table = [0; 16384];
        read_at(&mut disk, USER + 512, &mut primary)?;
        read_at(&mut disk, USER + 1024, &mut table)?;
        // The alternate header keeps the primary entry LBA. Place a copy
        // at BACKUP - 32 and leave the now-inactive last header untouched.
        for (current, other) in [(1, BACKUP), (BACKUP, 1)] {
            let mut header = primary;
            header[24..32].copy_from_slice(&current.to_le_bytes());
            header[32..40].copy_from_slice(&other.to_le_bytes());
            header[80..84].copy_from_slice(&2u32.to_le_bytes());
            header[88..92].copy_from_slice(&CRC.checksum(&table[..256]).to_le_bytes());
            header[16..20].fill(0);
            let crc = CRC.checksum(&header[..92]);
            header[16..20].copy_from_slice(&crc.to_le_bytes());
            write_at(&mut disk, USER + current * 512, &header)?;
        }
        let mirror = USER + (BACKUP - 32) * 512;
        write_at(&mut disk, mirror, &table)?;
        let record = |offset: u64| {
            crate::write_json(
                &d.path.join("xring.json"),
                &serde_json::json!({
                    "board": d.model.board, "version": d.firmware.version,
                    "user_offset": USER, "user_bytes": SIZE,
                    "partitions": [
                        {"name": "vendor","offset": USER+(1<<20),"bytes": 1<<20},
                        {"name": "user_data","offset": offset, "bytes": 2<<20}
                    ]
                }),
            )
        };
        let data = USER + (2 << 20);
        ensure!(guard.partition("user_data").is_err());
        record(data + 512)?;
        ensure!(guard.partition("user_data").is_err());
        record(data)?;
        ensure!(guard.partition("user_data")?.start == data);
        for at in [
            USER + 1024 + 92,
            mirror + 92,
            mirror + 400,
            USER + BACKUP * 512 + 56,
        ] {
            let mut byte = [0];
            read_at(&mut disk, at, &mut byte)?;
            write_at(&mut disk, at, &[byte[0] ^ 1])?;
            ensure!(guard.partition("user_data").is_err());
            write_at(&mut disk, at, &byte)?;
        }
        ensure!(guard.partition("vendor")?.bytes == 1 << 20);
        Ok(())
    }
}
