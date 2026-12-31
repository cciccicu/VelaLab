//! Install peripheral flash from the selected vendor or resource ROMFS.
use crate::{
    model::{Nfc, XringBoard},
    provision::nand::NandData,
};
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

// Follow explicit directory names only. Never follow links or build a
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
        // Some resource OTAs use genromfs's default timestamp label.
        // Keep the independent eMMC vendor label exact.
        let volume = &header[16..];
        let named = volume
            .strip_prefix(label.as_bytes())
            .is_some_and(|v| v.first() == Some(&0));
        let generated = label == "resource"
            && volume.starts_with(b"rom ")
            && volume[4..12].iter().all(u8::is_ascii_hexdigit)
            && volume[12] == 0;
        ensure!(
            &header[..8] == b"-rom1fs-" && (named || generated),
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
        let mut pos = HEADER;
        for component in folder.split('/') {
            pos = self.lookup(pos, 1, |n| n == component.as_bytes())?.offset;
        }
        let mut file = self.lookup(pos, 2, matches)?;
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

pub(crate) const GNSS_IMAGE: &str = "bes-gnss.bin";

// Provision alongside the partition, while its actual location and size are known.
// Startup only attaches the resulting image and never rewrites it.
fn install_gnss<R: Read + Seek>(dir: &Path, mut volume: RomFs<R>, path: &str) -> Result<()> {
    let (folder, name) = path.rsplit_once('/').context("缺少 GNSS 程序目录")?;
    let image = volume
        .program(folder, |n| n == name.as_bytes())
        .with_context(|| format!("查找 GNSS 程序 {path}"))?;
    volume.copy(&dir.join(GNSS_IMAGE), &image)
}

pub(super) fn resource_gnss(dir: &Path, pages: u32, program: &str) -> Result<()> {
    let disk = NandData::new(File::open(dir.join("nand.img"))?, pages)?;
    let size = disk.size();
    install_gnss(dir, RomFs::open(disk, 0, size, "resource")?, program)
}

pub(super) fn vendor_gnss(dir: &Path, offset: u64, bytes: u64, program: &str) -> Result<()> {
    let disk = File::open(dir.join("emmc.img"))?;
    install_gnss(dir, RomFs::open(disk, offset, bytes, "vendor")?, program)
}

pub(super) fn ag3335_version(program: &[u8]) -> Result<&str> {
    const ID: &[u8] = b"AG3335M_V";
    let mut found = None;
    for (i, _) in program
        .windows(ID.len())
        .enumerate()
        .filter(|(_, w)| *w == ID)
    {
        let tail = &program[i..];
        let Some(end) = tail.iter().take(64).position(|&b| b == 0) else {
            continue;
        };
        let Some(version) = tail[..end]
            .strip_suffix(b",D,N")
            .or_else(|| tail[..end].strip_suffix(b",S,N"))
        else {
            continue;
        };
        ensure!(
            found.is_none()
                && version.len() > ID.len()
                && version
                    .iter()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_')),
            "GNSS 接收器程序中的版本不唯一或格式错误"
        );
        found = Some(std::str::from_utf8(version)?);
    }
    found.context("GNSS 接收器程序中未找到版本")
}

fn thn31(name: &[u8]) -> bool {
    name.len() == 10
        && name.starts_with(b"D1")
        && name.ends_with(b".bin")
        && name[2..6].iter().all(u8::is_ascii_hexdigit)
}

fn xring_programs<R: Read + Seek>(vendor: &mut RomFs<R>, board: &XringBoard) -> Result<Programs> {
    Ok(Programs {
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
    })
}

// XRING records absolute offsets at import and attaches separate read-only
// images to QEMU. A stopped vendor replacement cannot relocate or replace
// the programs independently of those files.
pub(crate) fn check_xring_vendor(board: &XringBoard, before: &[u8], after: &[u8]) -> Result<()> {
    let locate = |data: &[u8]| -> Result<[Image; 3]> {
        let mut vendor = RomFs::open(std::io::Cursor::new(data), 0, data.len() as u64, "vendor")?;
        let Programs { gnss, touch, nfc } = xring_programs(&mut vendor, board)?;
        Ok([gnss, touch, nfc])
    };
    for (old, new) in locate(before)?.into_iter().zip(locate(after)?) {
        let bytes = old.offset as usize..(old.offset + old.bytes) as usize;
        ensure!(
            old.source == new.source
                && old.offset == new.offset
                && old.bytes == new.bytes
                && before[bytes.clone()] == after[bytes],
            "ROMFS 替换会移动或更改 XRING 外设程序 {}",
            old.source
        );
    }
    Ok(())
}

pub(super) fn xring(dir: &Path, board: &XringBoard, base: u64, bytes: u64) -> Result<Programs> {
    let mut vendor = RomFs::open(File::open(dir.join("emmc.img"))?, base, bytes, "vendor")?;
    let programs = xring_programs(&mut vendor, board)?;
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
    use crate::{
        Model,
        provision::nand::{PAGE, STRIDE},
    };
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
    fn generated_romfs_labels_are_specific_to_resource_volumes() {
        let mut data = image("gnss_demo.bin");
        data[16..28].copy_from_slice(b"rom 6a71ab02");
        let open = |bytes: &[u8], label| {
            RomFs::open(Cursor::new(bytes), 0, bytes.len() as u64, label).is_ok()
        };
        assert!(open(&data, "resource"));
        assert!(!open(&data, "vendor"));
        data[28] = b'a';
        assert!(!open(&data, "resource"));
        data[28] = 0;
        data[27] = b'z';
        assert!(!open(&data, "resource"));
    }

    #[test]
    fn receiver_image_spans_nand_pages_without_spare_bytes() -> Result<()> {
        let mut data = image("gnss_demo.bin");
        data.resize(3 * PAGE, 0);
        let size = data.len() as u32;
        data[8..12].copy_from_slice(&size.to_be_bytes());
        data[16..24].copy_from_slice(b"resource");
        data[80..86].copy_from_slice(b"vendor");
        data[96..128].fill(0);
        data[96..100].copy_from_slice(&1u32.to_be_bytes());
        data[100..104].copy_from_slice(&128u32.to_be_bytes());
        data[112..115].copy_from_slice(b"gps");
        data[136..140].copy_from_slice(&(size - 160).to_be_bytes());
        for (i, b) in data[160..].iter_mut().enumerate() {
            *b = (i % 251) as u8;
        }
        let mut flash = vec![0xff; 3 * STRIDE];
        for (i, page) in data.chunks(PAGE).enumerate() {
            flash[i * STRIDE..i * STRIDE + PAGE].copy_from_slice(page);
        }
        let dir = tempfile::tempdir()?;
        let model = Model::find("p65")?;
        let Some(crate::model::GnssReceiver::Spi) = model.sensors.gnss else {
            panic!("Watch 6 must use SPI");
        };
        let path = model.versions[0].layout.gnss_program.unwrap();
        let storage = dir.path().join("nand.img");
        let receiver = dir.path().join("bes-gnss.bin");
        std::fs::write(&storage, &flash[..2 * STRIDE])?;
        assert!(resource_gnss(dir.path(), 3, path).is_err());
        assert!(!receiver.exists());
        std::fs::write(&storage, flash)?;
        assert!(resource_gnss(dir.path(), 3, "vendor/gps/gps.conf").is_err());
        let band = Model::find("p67")?;
        let Some(crate::model::GnssReceiver::UartWithChip { chip }) = band.sensors.gnss else {
            panic!("Band 10 Pro must select the fitted UART receiver");
        };
        assert_eq!(chip, "AG3335M");
        let program = band.versions[0].layout.gnss_program.unwrap();
        // The other resource layout has a same-named binary. Never fall back
        // to a filename search across chipset directories.
        assert!(resource_gnss(dir.path(), 3, program).is_err());
        resource_gnss(dir.path(), 3, path)?;
        assert_eq!(std::fs::read(receiver)?, &data[160..]);
        Ok(())
    }

    #[test]
    fn airoha_factory_id_is_unique_and_bounded() -> Result<()> {
        let id = b"AG3335M_V3.1.0.dev5_1_20260702191819,D,N\0";
        assert_eq!(ag3335_version(id)?, "AG3335M_V3.1.0.dev5_1_20260702191819");
        assert_eq!(ag3335_version(b"prefixAG3335M_V7,S,N\0")?, "AG3335M_V7");
        assert!(ag3335_version(&id.repeat(2)).is_err());
        assert!(ag3335_version(&id[..id.len() - 1]).is_err());
        assert!(ag3335_version(b"AG3335M_V1\nkey=2,D,N\0").is_err());
        assert!(
            ag3335_version(&format!("AG3335M_V{},D,N\0", "x".repeat(51)).into_bytes()).is_err()
        );
        Ok(())
    }

    #[test]
    fn receiver_flash_uses_the_bes_vendor_partition() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let program = Model::find("n62")?.versions[0].layout.gnss_program.unwrap();
        let mut data = image("gnss_CM4.bin");
        data[160..672].fill(0x35);
        let offset = 1024;
        let disk = [vec![0; offset], data.clone()].concat();
        std::fs::write(root.join("emmc.img"), disk)?;
        assert!(vendor_gnss(root, offset as u64, 512, program).is_err());
        assert!(!root.join(GNSS_IMAGE).exists());
        vendor_gnss(root, offset as u64, data.len() as u64, program)?;
        assert_eq!(std::fs::read(root.join(GNSS_IMAGE))?, &data[160..672]);
        Ok(())
    }

    #[test]
    fn xring_gnss_is_the_filename_inside_the_gps_directory() -> Result<()> {
        for (model, name) in [("o62m", "gnss_CM4.bin"), ("o65m", "gnss_demo.bin")] {
            let board = Model::find(model)?.xring.as_ref().unwrap();
            let file = find(&image(name), board.gnss)?;
            assert_eq!(file.source, name);
        }
        Ok(())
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
