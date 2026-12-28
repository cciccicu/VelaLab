//! Bounded ROMFS reads for the vendor peripheral images and the optional
//! quickapp preload list. Never use guest filenames as host paths.
use crate::model::{Nfc, XringBoard};
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

const HEADER: u64 = 32;
const MAX_FLASH: u64 = 4 << 20;

#[derive(Serialize)]
struct Image {
    source: String,
    offset: u64,
    bytes: u64,
}

#[derive(Serialize)]
pub(super) struct Programs {
    gnss: Image,
    touch: Image,
    nfc: Image,
}

// Only two directory levels are needed. Never follow links or build a
// host path from a guest filename. Inode offsets are volume-relative.
struct RomFs<R> {
    disk: R,
    base: u64,
    end: u64,
}

impl<R: Read + Seek> RomFs<R> {
    fn header(&mut self, pos: u64) -> Result<[u8; 32]> {
        ensure!(
            pos.is_multiple_of(16) && pos + HEADER <= self.end,
            "ROMFS 文件头偏移异常 {pos:#x}"
        );
        let mut data = [0; 32];
        self.disk.seek(SeekFrom::Start(
            self.base.checked_add(pos).context("ROMFS 偏移溢出")?,
        ))?;
        self.disk.read_exact(&mut data)?;
        Ok(data)
    }

    fn open(mut disk: R, base: u64, end: u64, label: &str) -> Result<Self> {
        ensure!(base.checked_add(end).is_some(), "{label} 偏移溢出");
        disk.seek(SeekFrom::Start(base))?;
        let mut rom = Self { disk, base, end };
        let header = rom.header(0)?;
        ensure!(
            &header[..8] == b"-rom1fs-"
                && header[16..]
                    .strip_prefix(label.as_bytes())
                    .is_some_and(|v| v.first() == Some(&0)),
            "缺少 {label} ROMFS"
        );
        let size = u64::from(u32::from_be_bytes(header[8..12].try_into()?));
        ensure!((HEADER..=end).contains(&size), "{label} 长度越界");
        rom.end = size;
        Ok(rom)
    }

    fn lookup(
        &mut self,
        mut pos: u64,
        kind: u32,
        matches: impl Fn(&[u8]) -> bool,
    ) -> Result<Image> {
        let mut found = None;
        for _ in 0..4096 {
            let node = self.header(pos)?;
            let next = u32::from_be_bytes(node[..4].try_into()?);
            let mut block: [u8; 16] = node[16..].try_into()?;
            let mut name = Vec::new();
            let mut data = pos + HEADER;
            loop {
                if let Some(n) = block.iter().position(|&b| b == 0) {
                    name.extend_from_slice(&block[..n]);
                    break;
                }
                name.extend_from_slice(&block);
                data += 16;
                ensure!(name.len() < 256 && data <= self.end, "ROMFS 文件名未结束");
                self.disk.read_exact(&mut block)?;
            }
            if matches(&name) {
                let source = String::from_utf8(name)?;
                ensure!(found.is_none(), "ROMFS 中存在多个匹配项 {source}");
                ensure!(next & 7 == kind, "ROMFS {source} 类型不符");
                let link = u64::from(u32::from_be_bytes(node[4..8].try_into()?));
                let bytes = u64::from(u32::from_be_bytes(node[8..12].try_into()?));
                let offset = match kind {
                    1 if link >= data && link + HEADER <= self.end => link,
                    2 if bytes > 0 && data + bytes <= self.end => data,
                    _ => bail!("ROMFS {source} 偏移或长度越界"),
                };
                found = Some(Image {
                    source,
                    offset,
                    bytes,
                });
            }
            let following = u64::from(next & !15);
            if following == 0 {
                return found.context("ROMFS 目录内未找到目标项");
            }
            ensure!(following >= data, "ROMFS 目录回绕 {pos:#x}");
            pos = following;
        }
        bail!("ROMFS 目录项过多")
    }

    fn program(&mut self, folder: &str, matches: impl Fn(&[u8]) -> bool) -> Result<Image> {
        let dir = self.lookup(HEADER, 1, |n| n == folder.as_bytes())?;
        let mut file = self.lookup(dir.offset, 2, matches)?;
        ensure!(
            (512..=MAX_FLASH).contains(&file.bytes),
            "ROMFS 外设程序大小无效"
        );
        file.offset += self.base;
        Ok(file)
    }

    fn copy(&mut self, dest: &Path, image: &Image) -> Result<()> {
        self.disk.seek(SeekFrom::Start(image.offset))?;
        let mut out = File::create(dest)?;
        let size = std::io::copy(&mut self.disk.by_ref().take(image.bytes), &mut out)?;
        ensure!(size == image.bytes, "{} 提前结束", image.source);
        Ok(())
    }
}

// Read the same bytes the guest will see, before publishing the disk.
pub(super) fn preload_manifest(dir: &Path, base: u64, bytes: u64) -> Result<Vec<u8>> {
    let mut rom = RomFs::open(File::open(dir.join("emmc.img"))?, base, bytes, "quickapp")?;
    let entry = rom.lookup(HEADER, 2, |n| n == b"rpk_info.json")?;
    ensure!(entry.bytes <= 1 << 20, "预装清单过大");
    rom.disk.seek(SeekFrom::Start(base + entry.offset))?;
    let mut buf = vec![0; entry.bytes as usize];
    rom.disk.read_exact(&mut buf)?;
    Ok(buf)
}

fn thn31(name: &[u8]) -> bool {
    name.len() == 10
        && name.starts_with(b"D1")
        && name.ends_with(b".bin")
        && name[2..6].iter().all(u8::is_ascii_hexdigit)
}

pub(super) fn provision(dir: &Path, board: &XringBoard, base: u64, bytes: u64) -> Result<Programs> {
    let mut vendor = RomFs::open(File::open(dir.join("emmc.img"))?, base, bytes, "vendor")?;
    let programs = Programs {
        gnss: vendor
            .program("gps", |n| n == board.gnss.as_bytes())
            .context("查找 AG3335M")?,
        touch: vendor
            .program("touch", |n| n == board.touch.as_bytes())
            .context("查找 CST9217")?,
        nfc: vendor
            .program("nfc", |n| match board.nfc {
                Nfc::Thn31 => thn31(n),
                Nfc::Sn220 => n == b"sn220tu.cesfwu",
            })
            .context("查找 NFC 控制器")?,
    };
    for (name, image) in [
        ("xring-gnss.bin", &programs.gnss),
        ("xring-touch.bin", &programs.touch),
        ("xring-nfc.bin", &programs.nfc),
    ] {
        vendor
            .copy(&dir.join(name), image)
            .with_context(|| format!("复制外设程序 {}", image.source))?;
    }
    Ok(programs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn image(name: &str) -> Vec<u8> {
        let mut data = vec![0u8; 1024];
        data[..8].copy_from_slice(b"-rom1fs-");
        data[8..12].copy_from_slice(&1024u32.to_be_bytes());
        data[16..22].copy_from_slice(b"vendor");
        for (pos, next, sub, size, title) in [
            (32usize, 65u32, 32u32, 0u32, "."),
            (64, 1, 96, 0, "gps"),
            (96, 130, 0, 0, "gps.conf"),
            (128, 2, 0, 512, name),
        ] {
            data[pos..pos + 4].copy_from_slice(&next.to_be_bytes());
            data[pos + 4..pos + 8].copy_from_slice(&sub.to_be_bytes());
            data[pos + 8..pos + 12].copy_from_slice(&size.to_be_bytes());
            data[pos + 16..pos + 16 + title.len()].copy_from_slice(title.as_bytes());
        }
        data
    }

    fn find(data: &[u8], name: &str) -> Result<Image> {
        RomFs::open(Cursor::new(data), 0, data.len() as u64, "vendor")?
            .program("gps", |n| n == name.as_bytes())
    }

    #[test]
    fn peripheral_follows_vendor_entries() -> Result<()> {
        for (name, pos) in [
            ("gnss_CM4.bin", 160),
            ("hyn_firmware.bin", 176),
            ("hyn_o62m_9217_fw.bin", 176),
        ] {
            let data = image(name);
            let item = find(&data, name)?;
            assert_eq!((item.offset, item.bytes), (pos, 512));
            assert!(find(&data, "gnss_demo.bin").is_err());
        }
        Ok(())
    }

    #[test]
    fn reject_links_loops_and_truncation() {
        let name = "gnss_CM4.bin";
        for (offset, field) in [(128, 0u32), (96, 98), (68, 97), (8, 640), (136, u32::MAX)] {
            let mut data = image(name);
            data[offset..offset + 4].copy_from_slice(&field.to_be_bytes());
            assert!(find(&data, name).is_err(), "offset {offset}");
        }
        let mut data = image(name);
        data[144..].fill(b'A');
        assert!(find(&data, name).is_err());
    }

    #[test]
    fn preload_manifest_stays_on_its_own_volume() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("emmc.img");
        let mut data = image("unused");
        data[16..24].copy_from_slice(b"quickapp");
        let json = br#"{"appList":[{"package":"com.example"}]}"#;
        data[64..68].copy_from_slice(&2u32.to_be_bytes());
        data[72..76].copy_from_slice(&(json.len() as u32).to_be_bytes());
        data[80..94].copy_from_slice(b"rpk_info.json\0");
        data[96..96 + json.len()].copy_from_slice(json);
        std::fs::write(&path, [&[0u8; 512][..], &data].concat())?;
        assert_eq!(preload_manifest(tmp.path(), 512, 1024)?, json);
        assert!(preload_manifest(tmp.path(), 0, 1024).is_err());
        assert!(preload_manifest(tmp.path(), 512, 768).is_err());
        Ok(())
    }

    #[test]
    fn reject_ambiguous_thn31_revisions() -> Result<()> {
        let mut data = image("D11A06.bin");
        assert!(thn31(b"D11A07.bin") && !thn31(b"D1/000.bin"));
        data[128..132].copy_from_slice(&706u32.to_be_bytes());
        data.resize(1536, 0);
        data[8..12].copy_from_slice(&1536u32.to_be_bytes());
        data[704..708].copy_from_slice(&2u32.to_be_bytes());
        data[712..716].copy_from_slice(&512u32.to_be_bytes());
        data[720..730].copy_from_slice(b"D11A07.bin");
        let mut rom = RomFs::open(Cursor::new(data), 0, 1536, "vendor")?;
        assert!(rom.program("gps", thn31).is_err());
        Ok(())
    }
}
