//! New exFAT partitions, optionally with VelaLab development files. Both
//! products' rc scripts consult the modem property before starting the cellular
//! service. There is no CP in this machine. Nothing is written on restart.
//!
//! Layout and checksums follow the Microsoft exFAT specification, §§ 3, 6, 7.
//! Only used inside a newly allocated, zero-filled GPT partition.
use crate::{
    development::Binding,
    provision::{put, words},
};
use anyhow::{Result, ensure};
use std::{
    collections::BTreeMap,
    io::{Seek, SeekFrom, Write},
};

const SECTOR: usize = 512;
const FAT: usize = 32;
const CLUSTER: usize = 32 * 1024;
const SPC: usize = CLUSTER / SECTOR;
const ROOT: u32 = 4;

fn sum32(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0u32, |sum, &b| {
        sum.rotate_right(1).wrapping_add(u32::from(b))
    })
}

fn sum16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0u16, |sum, &b| {
        sum.rotate_right(1).wrapping_add(u16::from(b))
    })
}

// An exFAT up-case mapping represents one UTF-16 unit per code point.
// Compress unchanged runs per §7.2.5. Keep expanding forms as identities.
fn upcase() -> Vec<u8> {
    let mut table = Vec::new();
    let mut run = 0u16;
    for code in 0..=u16::MAX {
        let upper = char::from_u32(u32::from(code))
            .and_then(|ch| {
                let mut chars = ch.to_uppercase();
                let c = chars.next()?;
                if chars.next().is_none() {
                    u16::try_from(c).ok()
                } else {
                    None
                }
            })
            .unwrap_or(code);
        if code == upper && run < u16::MAX {
            run += 1;
            continue;
        }
        if run != 0 {
            table.extend_from_slice(&u16::MAX.to_le_bytes());
            table.extend_from_slice(&run.to_le_bytes());
            run = 0;
        }
        table.extend_from_slice(&upper.to_le_bytes());
    }
    if run != 0 {
        table.extend_from_slice(&u16::MAX.to_le_bytes());
        table.extend_from_slice(&run.to_le_bytes());
    }
    table
}

fn boot_region(sectors: usize, heap: usize, clusters: usize) -> Result<Vec<u8>> {
    let mut boot = vec![0; 12 * SECTOR];
    put(&mut boot, 0, b"\xeb\x76\x90EXFAT   ");
    // The guest mounts a partition-local block device starting at LBA zero.
    put(&mut boot, 72, &(sectors as u64).to_le_bytes());
    words(
        &mut boot,
        80,
        &[
            FAT as u32,
            (heap - FAT) as u32,
            heap as u32,
            clusters as u32,
            ROOT,
            getrandom::u32()?,
        ],
    );
    put(&mut boot, 104, &[0, 1, 0, 0, 9, 6, 1, 0x80]);
    for i in 1..=9 {
        put(&mut boot, i * SECTOR - 2, &[0x55, 0xaa]);
    }
    // VolumeFlags and PercentInUse are excluded, even when zero.
    let mut checksum = 0u32;
    for (i, &byte) in boot[..11 * SECTOR].iter().enumerate() {
        if !matches!(i, 106 | 107 | 112) {
            checksum = checksum.rotate_right(1).wrapping_add(u32::from(byte));
        }
    }
    for field in boot[11 * SECTOR..].chunks_exact_mut(4) {
        field.copy_from_slice(&checksum.to_le_bytes());
    }
    Ok(boot)
}

type Files = BTreeMap<&'static str, Vec<u8>>;

pub(super) fn data_files(binding: &Binding) -> Result<Files> {
    binding.data_files_with(&[("persist.autorun.modemservice", "0")])
}

// Each object fits in a single contiguous cluster. The directory stream
// uses its allocated size, while ordinary files expose only their valid
// byte count. Names are from the host's closed set of initial data files.
fn entry(name: &str, cluster: u32, file: Option<&[u8]>) -> Result<Vec<u8>> {
    ensure!(
        (1..=255).contains(&name.len())
            && !matches!(name, "." | "..")
            && name
                .bytes()
                .all(|c| (32..127).contains(&c) && !br#""*/:<>?\|"#.contains(&c)),
        "XRING 初始卷文件名无效"
    );
    let bytes = file.map_or(CLUSTER, <[u8]>::len);
    ensure!(
        (1..=CLUSTER).contains(&bytes),
        "XRING 初始文件 {name} 超出单簇"
    );
    let secondaries = 1 + name.len().div_ceil(15);
    let mut set = vec![0; 32 * (1 + secondaries)];
    let attr = if file.is_some() { 0x20 } else { 0x10 };
    put(&mut set, 0, &[0x85, secondaries as u8, 0, 0, attr]);
    words(&mut set, 8, &[0x5821_0000; 3]); // 2024-01-01
    put(&mut set, 32, &[0xc0, 3, 0, name.len() as u8]);
    let uppercase: Vec<_> = name
        .to_ascii_uppercase()
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    put(&mut set, 36, &sum16(&uppercase).to_le_bytes());
    words(&mut set, 40, &[bytes as u32]);
    words(&mut set, 52, &[cluster, bytes as u32]);
    for (e, chunk) in set[64..]
        .chunks_exact_mut(32)
        .zip(name.as_bytes().chunks(15))
    {
        e[0] = 0xc1;
        for (dest, &b) in e[2..].chunks_exact_mut(2).zip(chunk) {
            dest[0] = b;
        }
    }
    let checksum = sum16(&[&set[..2], &set[4..]].concat());
    put(&mut set, 2, &checksum.to_le_bytes());
    Ok(set)
}

// Return the initialized portion of each cluster, beginning at cluster 4.
fn directories(bitmap_len: usize, table: &[u8], files: &Files) -> Result<Vec<Vec<u8>>> {
    let mut root = vec![0; 64];
    root[0] = 0x81; // allocation bitmap
    words(&mut root, 20, &[2, bitmap_len as u32]);
    root[32] = 0x82; // up-case table
    words(&mut root, 36, &[sum32(table)]);
    words(&mut root, 52, &[3, table.len() as u32]);
    let mut data = vec![root];
    let mut names = BTreeMap::new();
    for (&path, file) in files {
        let mut parent = 0;
        let mut components = path.split('/').peekable();
        while let Some(name) = components.next() {
            let directory = components.peek().is_some();
            let key = (parent, name.to_ascii_uppercase());
            if let Some(&(idx, is_dir)) = names.get(&key) {
                ensure!(directory && is_dir, "XRING 初始卷路径冲突 {path}");
                parent = idx;
                continue;
            }
            let index = data.len();
            let payload = (!directory).then_some(file.as_slice());
            let set = entry(name, ROOT + index as u32, payload)?;
            data[parent].extend(set);
            ensure!(data[parent].len() < CLUSTER, "XRING 初始目录过大");
            data.push(payload.unwrap_or_default().to_vec());
            names.insert(key, (index, directory));
            if directory {
                parent = index;
            }
        }
    }
    Ok(data)
}

pub(super) fn format(
    disk: &mut (impl Write + Seek),
    offset: u64,
    size: u64,
    files: &Files,
) -> Result<()> {
    ensure!(
        (16 << 20..=4 << 30).contains(&size) && size.is_multiple_of(CLUSTER as u64),
        "XRING 数据分区大小无效"
    );
    let sectors = usize::try_from(size / SECTOR as u64)?;
    let fat_sectors = ((sectors / SPC + 2) * 4).div_ceil(SECTOR);
    let heap = (FAT + fat_sectors).next_multiple_of(SPC);
    let clusters = (sectors - heap) / SPC;
    let boot = boot_region(sectors, heap, clusters)?;
    let table = upcase();
    let bitmap_len = clusters.div_ceil(8);
    let data = directories(bitmap_len, &table, files)?;
    ensure!(
        bitmap_len <= CLUSTER && table.len() <= CLUSTER && data.len() + 2 <= clusters,
        "XRING 初始卷容量不足"
    );
    let mut bitmap = vec![0; bitmap_len];
    for i in 0..data.len() + 2 {
        bitmap[i / 8] |= 1 << (i % 8);
    }
    let mut write = |lba: usize, bytes: &[u8]| -> Result<()> {
        disk.seek(SeekFrom::Start(offset + (lba * SECTOR) as u64))?;
        disk.write_all(bytes)?;
        Ok(())
    };
    write(0, &boot)?;
    write(12, &boot)?;
    let mut fat = [0xff; 20]; // reserved entries and three single-cluster chains
    fat[0] = 0xf8;
    write(FAT, &fat)?;
    write(heap, &bitmap)?;
    write(heap + SPC, &table)?;
    for (i, bytes) in data.iter().enumerate() {
        write(heap + SPC * (i + 2), bytes)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn le32(bytes: &[u8], at: usize) -> usize {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
    }

    #[test]
    fn volume_primary_backup_and_metadata_agree() -> Result<()> {
        let mut image = Cursor::new(vec![0x5a; SECTOR]);
        let files = Files::from([
            ("misc/bt/miwear_record.db", b"record".to_vec()),
            ("persist.db", b"properties".to_vec()),
        ]);
        format(&mut image, SECTOR as u64, 2048 << 20, &files)?;
        assert_eq!(&image.get_ref()[..SECTOR], &[0x5a; SECTOR]);
        let disk = &image.get_ref()[SECTOR..];
        let boot = &disk[..12 * SECTOR];
        assert_eq!(boot, &disk[12 * SECTOR..24 * SECTOR]);
        assert_eq!(&boot[3..11], b"EXFAT   ");
        assert_eq!(le32(boot, 72), 1 << 22);
        for sector in boot.chunks_exact(SECTOR).take(9) {
            assert_eq!(&sector[510..], [0x55, 0xaa]);
        }
        let mut input = boot[..11 * SECTOR].to_vec();
        for index in [112, 107, 106] {
            input.remove(index);
        }
        for field in boot[11 * SECTOR..].chunks_exact(4) {
            assert_eq!(field, sum32(&input).to_le_bytes());
        }

        let fat = le32(boot, 80) * SECTOR;
        let heap = le32(boot, 88) * SECTOR;
        assert_eq!(heap - fat, le32(boot, 84) * SECTOR);
        assert_eq!(heap + le32(boot, 92) * CLUSTER, 2048 << 20);
        assert_eq!(le32(boot, 96), ROOT as usize);
        assert_eq!(le32(disk, fat), 0xfffffff8);
        for cluster in 1..=4 {
            assert_eq!(le32(disk, fat + 4 * cluster), 0xffffffff);
        }
        // Allocation bitmap, upcase, root, misc, bt, record, properties.
        assert_eq!(&disk[heap..heap + 2], [0x7f, 0]);
        let root = &disk[heap + 2 * CLUSTER..];
        assert_eq!(root[0], 0x81);
        assert_eq!(le32(root, 24), le32(boot, 92).div_ceil(8));
        assert_eq!(root[32], 0x82);
        let len = le32(root, 56);
        let table = &disk[heap + CLUSTER..][..len];
        assert_eq!(le32(root, 36), sum32(table) as usize);
        assert_eq!(&root[3 * CLUSTER..][..6], b"record");
        assert_eq!(&root[4 * CLUSTER..], b"properties");
        Ok(())
    }

    #[test]
    fn upcase_table_expands_to_all_utf16_units() {
        let bytes = upcase();
        let mut words = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]));
        let mut entries = Vec::new();
        while let Some(word) = words.next() {
            if word != u16::MAX {
                entries.push(word);
                continue;
            }
            let run = words.next().expect("missing up-case run length");
            let index = entries.len();
            entries.extend((index..index + usize::from(run)).map(|i| u16::try_from(i).unwrap()));
        }
        assert_eq!(entries.len(), 65536);
        for (key, value) in [('a', 'A'), ('é', 'É'), ('β', 'Β'), ('ß', 'ß'), ('米', '米')] {
            assert_eq!(entries[key as usize], value as u16);
        }
    }

    #[test]
    fn rejects_invalid_paths_collisions_and_oversized_objects() {
        for path in ["", "a/", "a//b", "../b", "/a", "a\\b", "a\0b", "bad*"] {
            assert!(directories(32, &[], &Files::from([(path, vec![1])])).is_err());
        }
        for path in ["a/b", "A", "a/B"] {
            assert!(directories(32, &[], &Files::from([("a", vec![1]), (path, vec![2])])).is_err());
        }
        assert!(entry("x", 5, Some(&[])).is_err());
        assert!(entry("x", 5, Some(&vec![1; CLUSTER + 1])).is_err());
        assert!(entry(&"x".repeat(256), 5, None).is_err());
        let mut sink = Cursor::new(Vec::new());
        for bad in [0, 8 << 20, (16 << 20) + 512, 5 << 30] {
            assert!(format(&mut sink, 0, bad, &Files::new()).is_err());
        }
        assert!(sink.into_inner().is_empty());
    }
}
