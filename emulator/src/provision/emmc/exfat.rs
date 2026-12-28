//! BEST1600 mounts /data without autoformat and requires exFAT. Only
//! allocate the metadata of a fresh sparse partition. All locations
//! are volume-relative. Microsoft exFAT specification §§3–7.
use super::{SECTOR, put, words};
use anyhow::{Context, Result, ensure};
use std::{
    fs::File,
    io::{Seek, SeekFrom, Write},
};
use uuid::Uuid;

pub(super) fn format(disk: &mut File, offset: u64, bytes: u64) -> Result<()> {
    const FAT: u32 = 2048;
    const SPC: u32 = 64;
    const CLUSTER: u32 = SPC * SECTOR as u32;
    let sectors = u32::try_from(bytes / SECTOR)?;
    let fat_sectors = (sectors / SPC + 2).div_ceil(SECTOR as u32 / 4);
    let heap = (FAT + fat_sectors).next_multiple_of(SPC);
    let count = sectors.checked_sub(heap).context("exFAT 缺少数据区")? / SPC;
    let bitmap = count.div_ceil(8);
    let upcase = upcase_table();
    ensure!(
        count >= 3 && bitmap <= CLUSTER && upcase.len() <= CLUSTER as usize,
        "exFAT 系统文件与数据区大小不匹配"
    );

    // Clusters 2, 3, 4 contain the bitmap, up-case table and root.
    let mut boot = [0; 12 * 512];
    put(&mut boot, 0, b"\xeb\x76\x90EXFAT   ");
    put(&mut boot, 64, &(offset / SECTOR).to_le_bytes());
    put(&mut boot, 72, &u64::from(sectors).to_le_bytes());
    words(&mut boot, 80, &[FAT, fat_sectors, heap, count, 4]);
    put(&mut boot, 100, &Uuid::new_v4().as_bytes()[..4]);
    put(
        &mut boot,
        104,
        &[0, 1, 0, 0, 9, SPC.trailing_zeros() as u8, 1, 0x80],
    );
    for i in 1..=9 {
        put(&mut boot, i * 512 - 2, &[0x55, 0xaa]);
    }
    let sum = checksum(&boot[..11 * 512], true);
    for chunk in boot[11 * 512..].chunks_exact_mut(4) {
        chunk.copy_from_slice(&sum.to_le_bytes());
    }
    disk.seek(SeekFrom::Start(offset))?;
    disk.write_all(&boot)?;
    disk.write_all(&boot)?;
    disk.seek(SeekFrom::Start(offset + u64::from(FAT) * SECTOR))?;
    disk.write_all(&0xffff_fff8u32.to_le_bytes())?;
    disk.write_all(&[0xff; 16])?;

    let base = offset + u64::from(heap) * SECTOR;
    disk.seek(SeekFrom::Start(base))?;
    disk.write_all(&[0b111])?;
    disk.seek(SeekFrom::Start(base + u64::from(CLUSTER)))?;
    disk.write_all(&upcase)?;
    let mut root = [0; 96];
    root[0] = 0x83;
    root[32] = 0x81;
    words(&mut root, 32 + 20, &[2, bitmap]);
    root[64] = 0x82;
    words(&mut root, 64 + 4, &[checksum(&upcase, false)]);
    words(&mut root, 64 + 20, &[3, upcase.len() as u32]);
    disk.seek(SeekFrom::Start(base + 2 * u64::from(CLUSTER)))?;
    disk.write_all(&root)?;
    Ok(())
}

fn checksum(bytes: &[u8], boot: bool) -> u32 {
    bytes.iter().enumerate().fold(0u32, |sum, (i, &b)| {
        if boot && matches!(i, 106 | 107 | 112) {
            sum
        } else {
            sum.rotate_right(1).wrapping_add(u32::from(b))
        }
    })
}

// Map UTF-16 code units one-to-one. Multi-code-point uppercase forms
// and surrogate code units stay unchanged. Compress runs of identities.
fn upcase_table() -> Vec<u8> {
    let mut table = Vec::new();
    let mut same = 0u16;
    for code in 0..=u16::MAX {
        let upper = char::from_u32(u32::from(code))
            .and_then(|c| {
                let mut chars = c.to_uppercase();
                let first = chars.next()? as u32;
                chars.next().is_none().then_some(first)
            })
            .and_then(|c| u16::try_from(c).ok())
            .unwrap_or(code);
        if code == upper && code != u16::MAX {
            same += 1;
            continue;
        }
        if same != 0 {
            table.extend_from_slice(&u16::MAX.to_le_bytes());
            table.extend_from_slice(&same.to_le_bytes());
            same = 0;
        }
        table.extend_from_slice(&upper.to_le_bytes());
    }
    table
}
