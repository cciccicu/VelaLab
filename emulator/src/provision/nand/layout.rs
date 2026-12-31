//! BES NAND descriptors in the stock AP. Each row contains a padded 104-byte
//! name, first page, page count and flags. The AP can include multiple flash
//! densities; the two halves of a table need not be adjacent or in order.
use super::NAND_PAGES;
use crate::{
    Storage,
    provision::{AP, MAX_IMAGE, word},
};
use anyhow::{Context, Result, bail, ensure};
use memchr::memmem::find_iter;
use std::{fs::File, io::Read, ops::Range, path::Path};

const ROW: usize = 116;
const NAME: usize = 104;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Layout {
    pub system: Range<u32>,
    pub audio: Option<Range<u32>>,
    pub data: Range<u32>,
}

fn field(name: &str) -> [u8; NAME] {
    let mut bytes = [0; NAME];
    bytes[..name.len()].copy_from_slice(name.as_bytes());
    bytes
}

fn pages(row: &[u8]) -> Result<Range<u32>> {
    ensure!(row.len() >= ROW, "AP 的 NAND 分区表不完整");
    let start = word(row, NAME) as u32;
    let count = word(row, NAME + 4) as u32;
    let end = start.checked_add(count).context("NAND 分区溢出")?;
    ensure!(
        count != 0
            && start.is_multiple_of(64)
            && count.is_multiple_of(64)
            && end <= NAND_PAGES as u32
            && word(row, NAME + 8) == 0,
        "不支持的 NAND 分区边界或标志 {start}..{end}"
    );
    Ok(start..end)
}

pub(crate) fn layout(ap: &[u8], storage: Storage) -> Result<Layout> {
    let (name, expected) = match storage {
        Storage::Yaffs { pages, .. } | Storage::IndexedYaffs { pages, .. } => {
            ("nand_system", pages)
        }
        Storage::Resource { pages } => ("resource", pages),
        _ => bail!("该机型未使用 NAND"),
    };
    // QEMU presents a 512 MiB NAND. Prefer its table where available.
    // Older APs (e.g. N66) describe only 256 MiB; the unmapped tail is
    // never part of /data. Keep crash dumps and NV outside the mount.
    let mut largest = 0;
    let mut selected = None;
    for pos in find_iter(ap, &field("nand_data")) {
        let data = pages(&ap[pos..])?;
        let mut capacity = data.end;
        let mut tail = &ap[pos + ROW..];
        for suffix in ["coredump", "nand_nv"] {
            if tail.starts_with(&field(suffix)) {
                let range = pages(tail)?;
                ensure!(range.start == capacity, "NAND {suffix} 边界不连续");
                capacity = range.end;
                tail = &tail[ROW..];
            }
        }
        ensure!(
            matches!(capacity, 65536 | 131072 | 262144),
            "未知 NAND 容量 {capacity} 页"
        );
        if capacity > largest {
            largest = capacity;
            selected = Some(data);
        } else if capacity == largest && selected.as_ref() != Some(&data) {
            selected = None;
        }
    }
    let data = selected.context("AP 缺少唯一匹配的 nand_data 分区")?;
    for pos in find_iter(ap, &field(name)) {
        let system = pages(&ap[pos..])?;
        if system != (0..expected) {
            continue;
        }
        let next = &ap[pos + ROW..];
        let audio = next
            .starts_with(&field("audio_img"))
            .then(|| pages(next))
            .transpose()?;
        if let Some(ref audio) = audio {
            ensure!(
                audio.start == system.end,
                "NAND audio_img 与资源分区边界不连续"
            );
        }
        if audio.as_ref().unwrap_or(&system).end == data.start {
            return Ok(Layout {
                system,
                audio,
                data,
            });
        }
    }
    bail!(
        "AP 的 {name} 分区与机型容量 {expected} 页或 nand_data 起点 {} 不匹配",
        data.start
    )
}

pub(crate) fn installed(dir: &Path, storage: Storage) -> Result<Layout> {
    let mut ap = Vec::new();
    File::open(dir.join(AP))?
        .take(MAX_IMAGE + 1)
        .read_to_end(&mut ap)?;
    ensure!(ap.len() as u64 <= MAX_IMAGE, "实例 AP 大小超限");
    layout(&ap, storage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provision::words;

    fn table(rows: &[(&str, u32, u32)]) -> Vec<u8> {
        let mut ap = vec![0x41; 17];
        for &(name, start, count) in rows {
            let mut row = [0; ROW];
            row[..NAME].copy_from_slice(&field(name));
            words(&mut row, NAME, &[start, count, 0]);
            ap.extend(row);
        }
        ap
    }

    #[test]
    fn old_ap_may_leave_the_second_half_unmapped() -> Result<()> {
        let ap = table(&[("nand_system", 0, 57600), ("nand_data", 57600, 73472)]);
        let found = layout(
            &ap,
            Storage::IndexedYaffs {
                pages: 57600,
                required: &[],
            },
        )?;
        assert_eq!(found.system, 0..57600);
        assert_eq!(found.data, 57600..131072);
        assert_eq!(found.audio, None);
        assert!(
            layout(
                &ap,
                Storage::Yaffs {
                    pages: 65536,
                    magic: "test"
                }
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn matching_density_is_not_necessarily_first_or_last() -> Result<()> {
        let ap = table(&[
            ("nand_data", 65536, 65536),
            ("nand_data", 65536, 196608),
            ("nand_data", 65536, 65536),
            ("resource", 0, 65536),
        ]);
        let found = layout(&ap, Storage::Resource { pages: 65536 })?;
        assert_eq!(found.data, 65536..262144);
        Ok(())
    }

    #[test]
    fn auxiliary_partitions_are_outside_the_data_volume() -> Result<()> {
        let p67 = table(&[
            ("resource", 0, 102400),
            ("resource", 0, 69120),
            ("nand_data", 102400, 133120),
            ("coredump", 235520, 25600),
            ("nand_nv", 261120, 1024),
            ("nand_data", 69120, 59904),
            ("coredump", 129024, 1024),
            ("nand_nv", 130048, 1024),
        ]);
        let found = layout(&p67, Storage::Resource { pages: 102400 })?;
        assert_eq!(found.data, 102400..235520);
        assert!(layout(&p67, Storage::Resource { pages: 69120 }).is_err());
        let q65 = table(&[
            ("resource", 0, 120320),
            ("audio_img", 120320, 2560),
            ("resource", 0, 65536),
            ("nand_data", 122880, 118784),
            ("coredump", 241664, 20480),
            ("nand_data", 65536, 65536),
        ]);
        let found = layout(&q65, Storage::Resource { pages: 120320 })?;
        assert_eq!(found.audio, Some(120320..122880));
        assert_eq!(found.data, 122880..241664);
        Ok(())
    }

    #[test]
    fn unknown_overlapping_truncated_and_ambiguous_tables_are_rejected() {
        let storage = Storage::Resource { pages: 65536 };
        let mut ap = table(&[("resource", 0, 65536), ("nand_data", 65536, 196608)]);
        for n in 0..ap.len() {
            assert!(layout(&ap[..n], storage).is_err());
        }
        for (start, count) in [
            (65536, 0),
            (65535, 196609),
            (65536, 65535),
            (65536, u32::MAX),
            (65536, 262144),
        ] {
            let bad = table(&[("resource", 0, 65536), ("nand_data", start, count)]);
            assert!(layout(&bad, storage).is_err());
        }
        ap.extend(table(&[("nand_data", 32768, 229376)]));
        assert!(layout(&ap, storage).is_err());
        let overlap = table(&[
            ("resource", 0, 65536),
            ("nand_data", 65536, 195584),
            ("coredump", 260096, 2048),
        ]);
        assert!(layout(&overlap, storage).is_err());
    }
}
