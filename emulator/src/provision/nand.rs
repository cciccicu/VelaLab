//! Main NAND layouts. Each 2048-byte page is followed by a 64-byte spare area.
mod layout;
mod reader;
pub(crate) use layout::{installed, layout};
pub(crate) use reader::NandData;

use super::{manifest, put, words};
use anyhow::{Result, ensure};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufWriter, Seek, SeekFrom, Write},
    ops::Range,
    path::Path,
};

pub(crate) const PAGE: usize = 2048;
pub(crate) const STRIDE: usize = PAGE + 64;
pub(crate) const CHUNK: usize = PAGE - 16;
pub(crate) const NAND_PAGES: usize = 4096 * 64;

fn new(dir: &Path) -> Result<BufWriter<File>> {
    Ok(BufWriter::with_capacity(
        1 << 20,
        File::create(dir.join("nand.img"))?,
    ))
}

pub(super) fn resource(dir: &Path, file: manifest::Image<'_>, limit: u32) -> Result<u32> {
    let mut flash = new(dir)?;
    let count = romfs(&mut flash, file, "vela_resource.bin", limit)?;
    finish(flash, count)
}

pub(super) const AUDIO: &str = "vela_audio_img.bin";

pub(super) fn audio(dir: &Path, file: manifest::Image<'_>, range: Range<u32>) -> Result<()> {
    let mut flash = File::options().write(true).open(dir.join("nand.img"))?;
    ensure!(
        range.start < range.end && u64::from(range.end) * STRIDE as u64 <= flash.metadata()?.len(),
        "音频分区越界"
    );
    flash.seek(SeekFrom::Start(u64::from(range.start) * STRIDE as u64))?;
    let mut flash = BufWriter::new(flash);
    romfs(&mut flash, file, AUDIO, range.end - range.start)?;
    flash.flush()?;
    Ok(())
}

fn romfs(
    flash: &mut impl Write,
    mut file: manifest::Image<'_>,
    name: &str,
    limit: u32,
) -> Result<u32> {
    let size = file.size();
    ensure!(
        size >= 8 && size <= u64::from(limit) * PAGE as u64,
        "{name} 分区大小无效 {size}"
    );
    let mut page = [0xff; STRIDE];
    let pages = size.div_ceil(PAGE as u64) as u32;
    for i in 0..pages {
        let n = (size as usize - i as usize * PAGE).min(PAGE);
        file.read_exact(&mut page[..n])?;
        if i == 0 {
            manifest::romfs(name, size, &page[..n])?;
            if name == AUDIO {
                ensure!(
                    page[16..n].starts_with(b"audio_img\0"),
                    "NAND 音频分区卷名不符"
                );
            }
        }
        page[n..PAGE].fill(0xff);
        flash.write_all(&page)?;
    }
    file.finish()?;
    Ok(pages)
}

// YAFFS2 in-band tags: 2032 bytes of payload + 16 tag bytes + 64 spare.
pub(super) fn yaffs(dir: &Path, files: &BTreeMap<&str, Vec<u8>>, limit: u32) -> Result<u32> {
    ensure!(!files.is_empty(), "固件缺少 /system 资源，请使用全量包");
    let mut flash = new(dir)?;
    let count = write_files(&mut flash, files, limit)?;
    finish(flash, count)
}

// A distinct YAFFS mount with its own root, object numbers and sequence.
// The boundary is the *partition capacity*, never the used /system pages.
pub(crate) fn data(dir: &Path, files: &BTreeMap<&str, Vec<u8>>, range: Range<u32>) -> Result<()> {
    let start = range.start;
    ensure!(
        start != 0
            && start < range.end
            && range.end <= NAND_PAGES as u32
            && start.is_multiple_of(64)
            && range.end.is_multiple_of(64),
        "NAND /data 边界无效"
    );
    let mut flash = File::options().write(true).open(dir.join("nand.img"))?;
    flash.seek(SeekFrom::Start(u64::from(start) * STRIDE as u64))?;
    // Fresh development metadata is deliberately confined to one erase block.
    write_files(&mut flash, files, 64)?;
    flash.flush()?;
    Ok(())
}

// Shared by initial provisioning and offline creation. The in-band
// shrink field at offset 492 and the regular one at 508 must agree.
pub(crate) fn object_header(
    parent: u32,
    name: &str,
    directory: bool,
    size: u32,
    date: u32,
) -> [u8; CHUNK] {
    let kind = if directory { 3 } else { 1 };
    let mut header = [0xff; CHUNK];
    words(&mut header, 0, &[kind, parent]);
    header[10..266].fill(0);
    put(&mut header, 10, name.as_bytes());
    words(
        &mut header,
        268,
        &[
            if directory { 0o755 } else { 0o644 },
            0,
            0,
            date,
            date,
            date,
            if directory { u32::MAX } else { size },
        ],
    );
    words(&mut header, 460, &[0, date, 0, date, 0, date, 0, 0]);
    words(&mut header, 492, &[0, 0]);
    words(&mut header, 504, &[0, 0]);

    header
}

fn write_files(flash: &mut impl Write, files: &BTreeMap<&str, Vec<u8>>, limit: u32) -> Result<u32> {
    let mut count = 0u32;
    {
        let mut emit = |content: &[u8], object, chunk, size| -> Result<()> {
            ensure!(count < limit, "YAFFS 文件超出分区容量");
            let mut page = [0xff; STRIDE];
            put(&mut page, 0, content);
            words(
                &mut page,
                CHUNK,
                &[0x1001 + count / 64, object, chunk, size],
            );
            flash.write_all(&page)?;
            count += 1;
            Ok(())
        };
        let mut dirs = BTreeMap::from([("", 1u32)]);
        let mut oid = 256u32;
        const DATE: u32 = 946_684_800;
        for (&path, data) in files {
            let mut parent = 1;
            let mut start = 0;
            for name in path.split('/') {
                ensure!(
                    !matches!(name, "" | "." | "..")
                        && !name.contains(['\0', '\\'])
                        && name.len() <= 255,
                    "无效的 YAFFS 文件名 {name}"
                );
                let end = start + name.len();
                let current = &path[..end];
                start = end + 1;
                if let Some(&id) = dirs.get(current) {
                    parent = id;
                    continue;
                }
                let directory = end < path.len();
                ensure!(
                    !directory || !files.contains_key(current),
                    "YAFFS 路径同时是文件和目录 {current}"
                );
                let kind = if directory { 3 } else { 1 };
                let size = if directory { 0 } else { data.len() as u32 };
                oid += 1;
                let header = object_header(parent, name, directory, size, DATE);
                emit(&header, oid | kind << 28, 0x80000000 | parent, size)?;
                if directory {
                    dirs.insert(current, oid);
                    parent = oid;
                } else {
                    for (i, chunk) in data.chunks(CHUNK).enumerate() {
                        emit(chunk, oid, i as u32 + 1, chunk.len() as u32)?;
                    }
                }
            }
        }
    }
    Ok(count)
}

fn finish(mut flash: BufWriter<File>, count: u32) -> Result<u32> {
    let erased = vec![0xff; 1 << 20];
    let mut left = (NAND_PAGES - count as usize) * STRIDE;
    while left != 0 {
        let n = left.min(erased.len());
        flash.write_all(&erased[..n])?;
        left -= n;
    }
    flash.flush()?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_begins_at_erase_boundary_with_its_own_inband_tags() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("nand.img");
        let erased = vec![0xff; 128 * STRIDE];
        std::fs::write(&path, &erased)?;
        let files = BTreeMap::from([("misc/test", vec![42; CHUNK + 1])]);
        assert!(data(tmp.path(), &files, 63..128).is_err());
        data(tmp.path(), &files, 64..128)?;
        let image = std::fs::read(path)?;
        assert_eq!(&image[..64 * STRIDE], &erased[..64 * STRIDE]);
        let tags = |i: usize| {
            let start = (64 + i) * STRIDE + CHUNK;
            std::array::from_fn::<_, 4, _>(|j| super::super::word(&image[start..], 4 * j))
        };
        assert_eq!(tags(0), [0x1001, 0x3000_0101, 0x8000_0001, 0]);
        assert_eq!(tags(1), [0x1001, 0x1000_0102, 0x8000_0101, CHUNK + 1]);
        assert_eq!(tags(2), [0x1001, 258, 1, CHUNK]);
        assert_eq!(tags(3), [0x1001, 258, 2, 1]);
        let last = 67 * STRIDE;
        assert_eq!(image[last], 42);
        assert_eq!(&image[last + 1..last + CHUNK], &erased[1..CHUNK]);
        assert_eq!(&image[last + PAGE..], &erased[last + PAGE..]);
        Ok(())
    }

    #[test]
    fn reject_invalid_yaffs_paths_and_partition_overflow() {
        for bad in ["", "/file", "a/../b", "a//b", "a/.", "a\\b", "a\0b"] {
            let files = BTreeMap::from([(bad, vec![1])]);
            assert!(write_files(&mut std::io::sink(), &files, 64).is_err());
        }
        let collision = BTreeMap::from([("a", vec![1]), ("a/b", vec![2])]);
        assert!(write_files(&mut std::io::sink(), &collision, 64).is_err());
        let full = BTreeMap::from([("a", vec![0; CHUNK + 1])]);
        assert!(write_files(&mut std::io::sink(), &full, 2).is_err());
    }

    #[test]
    #[ignore = "requires cached q65 4.100.121 and 4.100.133 full OTAs"]
    fn q65_audio_is_an_independent_romfs_with_erased_spares() -> Result<()> {
        // Equal image and audio partition sizes do not imply equal ROMFS
        // lengths or equal data boundaries after the audio partition.
        for (file, romfs_bytes, data_end) in [
            (
                "miwear.watch.q65_v4.100.121_full_bb1b593b.bin",
                2_254_944,
                241664,
            ),
            (
                "miwear.watch.q65_v4.100.133_full_d3e0a75a.bin",
                2_255_008,
                262144,
            ),
        ] {
            check_q65_audio(file, romfs_bytes, data_end)?;
        }
        Ok(())
    }

    fn check_q65_audio(file: &str, romfs_bytes: u32, data_end: u32) -> Result<()> {
        use crate::{
            Storage,
            provision::{AP, MAX_IMAGE, read_entry},
        };
        use std::io::Read;
        use zip::ZipArchive;
        let ota = velalab_paths::firmware_cache()?.join(file);
        let _lease = crate::firmware::cache::hold(&ota, false)?;
        let mut zip = ZipArchive::new(File::open(ota)?)?;
        let ap = read_entry(&mut zip, AP, MAX_IMAGE)?;
        let images = manifest::Images::load(&mut zip, &ap)?;
        let layout = layout(&ap, Storage::Resource { pages: 120320 })?;
        assert_eq!(layout.system, 0..120320);
        assert_eq!(layout.data, 122880..data_end);
        let range = layout.audio.unwrap();
        assert_eq!(range, layout.system.end..layout.data.start);
        let max = u64::from(range.end - range.start) * PAGE as u64;
        let raw = read_entry(&mut zip, AUDIO, max)?;
        assert_eq!(raw.len(), 2_256_896);
        assert_eq!(u32::from_be_bytes(raw[8..12].try_into()?), romfs_bytes);

        let root = tempfile::tempdir()?;
        let mut flash = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(root.path().join("nand.img"))?;
        let start = u64::from(range.start) * STRIDE as u64;
        flash.seek(SeekFrom::Start(start - 1))?;
        let mut before = vec![0xff; 2 + (range.end - range.start) as usize * STRIDE];
        before[0] = 0xab;
        *before.last_mut().unwrap() = 0xcd;
        flash.write_all(&before)?;
        assert!(
            audio(
                root.path(),
                images.open(&mut zip, AUDIO, max)?,
                range.start..range.start + 1
            )
            .is_err()
        );
        audio(root.path(), images.open(&mut zip, AUDIO, max)?, range)?;
        let mut after = vec![0; before.len()];
        flash.seek(SeekFrom::Start(start - 1))?;
        flash.read_exact(&mut after)?;
        for (i, page) in raw.chunks(PAGE).enumerate() {
            put(&mut before, 1 + i * STRIDE, page);
        }
        ensure!(before == after, "音频卷数据、带外区或相邻分区不匹配");
        Ok(())
    }
}
