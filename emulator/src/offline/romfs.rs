//! Read-only ROMFS browsing and whole-volume replacement. The original OTA
//! and AP remain unchanged. Never modify a mounted filesystem or resolve a
//! guest link as a path on the host.
mod catalog;
#[cfg(test)]
mod tests;

use super::{Offline, gpt::Partition, regular, volume::*};
use crate::{
    Storage,
    provision::nand::{self, NandData, PAGE, STRIDE},
};
use anyhow::{Context, Result, ensure};
use catalog::{Catalog, word};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    ops::Range,
};

const LIMIT: usize = 512 << 20;

enum Backing {
    Nand(Range<u32>),
    Emmc(Partition),
    System(String),
}

pub struct Archive {
    data: Vec<u8>,
    catalog: Catalog,
}

impl Archive {
    pub fn label(&self) -> &str {
        &self.catalog.label
    }

    pub fn image(&self) -> &[u8] {
        &self.data
    }

    pub fn list(&self, path: &str) -> Result<Vec<Entry>> {
        self.catalog.list(path)
    }

    pub fn read(&self, path: &str, limit: usize) -> Result<&[u8]> {
        Ok(&self.data[self.catalog.file(path, limit)?])
    }
}

impl Offline {
    pub fn romfs(&self, name: &str) -> Result<Archive> {
        self.backing(name)?.open(self, name)
    }

    fn backing(&self, name: &str) -> Result<Backing> {
        let device = &self.device;
        Ok(match device.model.storage {
            Storage::Resource { .. } => {
                let layout = nand::installed(&device.path, device.model.storage)?;
                Backing::Nand(match name {
                    "resource" => layout.system,
                    "audio_img" => layout.audio.context("没有 NAND 音频卷")?,
                    _ => anyhow::bail!("没有 NAND ROMFS 卷 {name}"),
                })
            }
            Storage::Yaffs { .. } | Storage::IndexedYaffs { .. } => {
                ensure!(
                    !name.is_empty()
                        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
                    "无效的系统 ROMFS 卷名"
                );
                Backing::System(format!("/{name}.bin"))
            }
            _ => Backing::Emmc(self.partition(name)?),
        })
    }
}

fn catalog(storage: Storage, name: &str, image: &[u8]) -> Result<Catalog> {
    if matches!(storage, Storage::Emmc { .. }) && name == "store" {
        Catalog::store(image)
    } else {
        Catalog::parse(image)
    }
}

fn load(mut file: impl Read + Seek, start: u64, capacity: u64) -> Result<Vec<u8>> {
    ensure!(capacity >= 32, "ROMFS 分区过小");
    file.seek(SeekFrom::Start(start))?;
    let mut header = [0; 16];
    file.read_exact(&mut header)?;
    let len = word(&header, 8);
    ensure!(
        &header[..8] == b"-rom1fs-" && (32..=LIMIT).contains(&len) && len as u64 <= capacity,
        "ROMFS 标识或容量错误"
    );
    // The S5 store placeholder is the only supported header-only image.
    // Read its physical OTA padding too so a damaged prefix cannot hide it.
    let physical = if len == 32 {
        ensure!(capacity >= catalog::STORE_IMAGE_LEN as u64, "空卷分区过小");
        catalog::STORE_IMAGE_LEN
    } else {
        len
    };
    let mut raw = vec![0; physical];
    raw[..16].copy_from_slice(&header);
    file.read_exact(&mut raw[16..])?;
    Ok(raw)
}

impl Backing {
    fn open(&self, storage: &Offline, name: &str) -> Result<Archive> {
        let dir = &storage.device.path;
        let mut data = match self {
            Backing::System(path) => storage.files("system")?.read(path, LIMIT)?,
            Backing::Nand(range) => {
                let disk = regular(&dir.join("nand.img"))?;
                ensure!(
                    disk.metadata()?.len() == (nand::NAND_PAGES * STRIDE) as u64,
                    "NAND 容量不符"
                );
                load(
                    NandData::new(disk, range.end)?,
                    u64::from(range.start) * PAGE as u64,
                    (range.len() * PAGE) as u64,
                )?
            }
            Backing::Emmc(part) => load(regular(&dir.join("emmc.img"))?, part.start, part.bytes)?,
        };
        let catalog = catalog(storage.device.model.storage, name, &data)?;
        data.truncate(word(&data, 8));
        Ok(Archive { data, catalog })
    }
}

impl Offline {
    pub fn replace_romfs(&mut self, name: &str, new: &[u8]) -> Result<()> {
        ensure!(new.len() <= LIMIT, "ROMFS 镜像超限");
        let next = catalog(self.device.model.storage, name, new)?;
        let backing = self.backing(name)?;
        let old = backing.open(self, name)?;
        ensure!(old.label() == next.label, "ROMFS 卷名不匹配");
        let model = self.device.model;
        if name == "vendor"
            && let Some(board) = &model.xring
        {
            crate::peripheral::check_xring_vendor(board, old.image(), new)?;
        }
        if matches!(
            (&backing, name),
            (Backing::Nand(_), "resource") | (Backing::Emmc(_), "vendor")
        ) && let Some(program) = self.device.firmware.layout.gnss_program
        {
            let path = format!("/{program}");
            ensure!(
                old.read(&path, LIMIT)? == &new[next.file(&path, LIMIT)?],
                "ROMFS 替换会改变独立 GNSS 程序"
            );
        }
        drop(old);
        match &backing {
            Backing::System(path) => {
                // The firmware exposes this file through a sector-based loop
                // device. Keep the final partial sector readable after mount.
                let mut padded = new.to_vec();
                padded.resize(padded.len().next_multiple_of(512), 0);
                self.edit_files(
                    "system",
                    &[Edit::Put {
                        path,
                        data: &padded,
                        replace: true,
                    }],
                )
            }
            Backing::Emmc(part) => {
                ensure!(
                    new.len() as u64 <= part.bytes,
                    "ROMFS 镜像超过 GPT 分区容量"
                );
                self.edit_image("emmc.img", |file| {
                    write_at(file, part.start, new)?;
                    let mut used = new.len() as u64;
                    let blank = vec![0; 1 << 20];
                    while used < part.bytes {
                        let n = (part.bytes - used).min(blank.len() as u64) as usize;
                        write_at(file, part.start + used, &blank[..n])?;
                        used += n as u64;
                    }
                    Ok(())
                })
            }
            Backing::Nand(range) => {
                ensure!(
                    new.len() <= range.len() * PAGE,
                    "ROMFS 镜像超过 NAND 分区容量"
                );
                self.edit_image("nand.img", |file| write_nand(file, range.clone(), new))
            }
        }
    }
}

fn write_nand(file: &mut File, pages: Range<u32>, image: &[u8]) -> Result<()> {
    ensure!(
        pages.start < pages.end
            && pages.start.is_multiple_of(64)
            && pages.end.is_multiple_of(64)
            && image.len() <= pages.len() * PAGE
            && u64::from(pages.end) * STRIDE as u64 <= file.metadata()?.len(),
        "ROMFS NAND 边界无效"
    );
    let mut block = vec![0; 64 * STRIDE];
    let mut chunks = image.chunks(PAGE);
    for start in pages.step_by(64) {
        let pos = u64::from(start) * STRIDE as u64;
        read_at(file, pos, &mut block)?;
        for page in block.chunks_exact_mut(STRIDE) {
            ensure!(
                page[PAGE..].iter().all(|&b| b == 0xff),
                "ROMFS 出现未知 NAND 带外记录"
            );
            let part = chunks.next().unwrap_or_default();
            page[..part.len()].copy_from_slice(part);
            page[part.len()..PAGE].fill(0xff);
        }
        write_at(file, pos, &block)?;
    }
    Ok(())
}
