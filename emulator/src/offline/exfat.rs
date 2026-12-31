//! Offline access to the single-FAT, 512-byte-sector volumes provisioned
//! on a VelaLab eMMC. Trust only validated chains, even for contiguous files.
//! Boot checksums, allocation bitmap and stream flags follow Microsoft exFAT
//! §§ 3, 6 and 7. An unsupported structure rejects the whole edit.
mod directory;
mod edit;
#[cfg(test)]
mod tests;

use super::{gpt::Partition, volume::*};
use anyhow::{Context, Result, ensure};
use directory::{Directory, decode_case_table};
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    fs::File,
};

const SECTOR: usize = 512;
const BOOT: usize = SECTOR * 12;
const MAX_METADATA: usize = 64 << 20;

impl Volume {
    pub(super) fn edit(mut self, file: &mut File, edits: &[Edit<'_>]) -> Result<()> {
        for &edit in edits {
            self.apply(file, edit)?;
        }
        self.save(file)
    }
}

pub(super) struct Volume {
    start: u64,
    heap: u64,
    fat_offset: u64,
    cluster: usize,
    root: u32,
    fat: Vec<u32>,
    bitmap: Vec<u8>,
    bitmap_chain: Vec<u32>,
    upper: Vec<u16>,
    dirs: BTreeMap<u32, Directory>,
}

fn sum(bytes: impl Iterator<Item = u8>) -> u32 {
    bytes.fold(0u32, |s, b| s.rotate_right(1).wrapping_add(u32::from(b)))
}

fn geometry(file: &mut File, part: &Partition) -> Result<Volume> {
    let disk_bytes = file.metadata()?.len();
    ensure!(
        part.bytes >= (BOOT * 2) as u64
            && part.bytes <= 4 << 30
            && part
                .start
                .checked_add(part.bytes)
                .is_some_and(|end| end <= disk_bytes),
        "exFAT 卷大小无效"
    );
    let mut boot = [0; 2 * BOOT];
    read_at(file, part.start, &mut boot)?;
    let (primary, backup) = boot.split_at_mut(BOOT);
    ensure!(
        primary[3..11] == *b"EXFAT   "
            && primary[510..512] == [0x55, 0xaa]
            && half(primary, 104) == 0x100
            && primary[108] == 9
            && (3..=8).contains(&primary[109])
            && primary[110] == 1
            && wide(primary, 72) == part.bytes / SECTOR as u64,
        "不是受支持的单 FAT exFAT 卷"
    );
    ensure!(half(primary, 106) == 0, "exFAT 卷未干净卸载或有介质错误");
    // The backup need not have the latest flags or PercentInUse.
    for pos in [106, 107, 112] {
        backup[pos] = primary[pos];
    }
    let checked = 11 * SECTOR;
    let checksum = sum(primary[..checked]
        .iter()
        .enumerate()
        .filter(|(i, _)| !matches!(i, 106 | 107 | 112))
        .map(|(_, b)| *b));
    ensure!(
        primary == backup
            && primary[checked..]
                .chunks_exact(4)
                .all(|v| v == checksum.to_le_bytes()),
        "exFAT 引导副本或校验值不一致"
    );
    let cluster = SECTOR << primary[109];
    let sectors = |i| u64::from(word(primary, i)) * SECTOR as u64;
    let fat = sectors(80);
    let fat_len = sectors(84);
    let heap = sectors(88);
    let count = u64::from(word(primary, 92));
    let root = word(primary, 96);
    ensure!(
        fat >= (2 * BOOT) as u64
            && fat_len >= (count + 2) * 4
            && fat + fat_len <= heap
            && count > 0
            && heap + count * cluster as u64 <= part.bytes
            && root >= 2
            && u64::from(root - 2) < count,
        "exFAT 数据区边界错误"
    );
    let mut bytes = vec![0; (count as usize + 2) * 4];
    read_at(file, part.start + fat, &mut bytes)?;
    let entries: Vec<_> = bytes.chunks_exact(4).map(|b| word(b, 0)).collect();
    ensure!(
        entries[0] == 0xffff_fff8 && entries[1] == u32::MAX,
        "exFAT FAT 保留项错误"
    );
    Ok(Volume {
        start: part.start,
        heap: part.start + heap,
        fat_offset: part.start + fat,
        cluster,
        root,
        fat: entries,
        bitmap: Vec::new(),
        bitmap_chain: Vec::new(),
        upper: Vec::new(),
        dirs: BTreeMap::new(),
    })
}

impl Volume {
    fn chain(&self, first: u32, bytes: Option<u64>, contiguous: bool) -> Result<Vec<u32>> {
        let count = self.fat.len() - 2;
        let expected = bytes.map(|len| len.div_ceil(self.cluster as u64));
        if expected == Some(0) {
            ensure!(first == 0, "exFAT 空文件含起始簇");
            return Ok(Vec::new());
        }
        ensure!(
            expected.is_none_or(|n| n <= count as u64),
            "exFAT 流长度越界"
        );
        let mut chain = Vec::new();
        let mut seen = HashSet::new();
        let mut current = first;
        loop {
            ensure!(
                current >= 2 && (current as usize) < self.fat.len() && seen.insert(current),
                "exFAT 簇链越界或循环"
            );
            chain.push(current);
            if contiguous {
                if Some(chain.len() as u64) == expected {
                    break;
                }
                current += 1;
            } else {
                current = self.fat[current as usize];
                if current >= 0xffff_fff8 {
                    break;
                }
            }
        }
        ensure!(
            expected.is_none_or(|n| n == chain.len() as u64),
            "exFAT 簇链与流长度不符"
        );
        Ok(chain)
    }

    fn offset(&self, cluster: u32) -> u64 {
        self.heap + u64::from(cluster - 2) * self.cluster as u64
    }

    fn load(&self, file: &mut File, chain: &[u32], bytes: &mut [u8]) -> Result<()> {
        ensure!(bytes.len() <= chain.len() * self.cluster, "exFAT 读取越界");
        for (&cluster, chunk) in chain.iter().zip(bytes.chunks_mut(self.cluster)) {
            read_at(file, self.offset(cluster), chunk)?;
        }
        Ok(())
    }

    fn allocated(&self, id: u32) -> bool {
        let bit = (id - 2) as usize;
        self.bitmap[bit / 8] & (1 << (bit % 8)) != 0
    }

    fn system_files(&mut self, file: &mut File, root: &[u8]) -> Result<Vec<u32>> {
        let mut upper_chain = Vec::new();
        for record in root.chunks_exact(32).take_while(|r| r[0] != 0) {
            if !matches!(record[0], 0x81 | 0x82) {
                continue;
            }
            let len = wide(record, 24);
            let chain = self.chain(word(record, 20), Some(len), false)?;
            if record[0] == 0x81 {
                let expected = (self.fat.len() - 2).div_ceil(8);
                ensure!(
                    record[1] == 0 && self.bitmap.is_empty() && len == expected as u64,
                    "exFAT 位图数量或长度错误"
                );
                let mut bitmap = vec![0; expected];
                self.load(file, &chain, &mut bitmap)?;
                self.bitmap = bitmap;
                self.bitmap_chain = chain;
            } else {
                ensure!(
                    self.upper.is_empty() && (2..=131072).contains(&len),
                    "exFAT 大写表数量或长度错误"
                );
                let mut table = vec![0; len as usize];
                self.load(file, &chain, &mut table)?;
                ensure!(
                    sum(table.iter().copied()) == word(record, 4),
                    "exFAT 大写表校验错误"
                );
                self.upper = decode_case_table(&table)?;
                upper_chain = chain;
            }
        }
        ensure!(
            !self.bitmap.is_empty() && !self.upper.is_empty(),
            "缺少 exFAT 位图或大写表"
        );
        Ok(upper_chain)
    }

    pub(super) fn open(file: &mut File, part: &Partition) -> Result<Self> {
        let mut volume = geometry(file, part)?;
        let root = volume.root;
        let root_chain = volume.chain(root, None, false)?;
        let mut used = vec![false; volume.fat.len()];
        let mut claim = |chain: &[u32]| -> Result<()> {
            for &id in chain {
                ensure!(
                    !std::mem::replace(&mut used[id as usize], true),
                    "exFAT 簇链交叉引用"
                );
            }
            Ok(())
        };
        claim(&root_chain)?;
        let mut pending = VecDeque::from([(root, root_chain)]);
        let mut remaining = MAX_METADATA;
        while let Some((parent, chain)) = pending.pop_front() {
            let bytes = volume.cluster * chain.len();
            remaining = remaining
                .checked_sub(bytes)
                .context("exFAT 目录总量超过限制")?;
            let mut data = vec![0; bytes];
            volume.load(file, &chain, &mut data)?;
            let id = chain[0];
            if id == root {
                claim(&volume.system_files(file, &data)?)?;
                claim(&volume.bitmap_chain)?;
            }
            let dir = volume.directory_records(parent, chain, &data, &mut claim)?;
            for item in &dir.items {
                if item.entry.kind == Kind::Directory {
                    pending.push_back((id, item.chain.clone()));
                }
            }
            volume.dirs.insert(id, dir);
        }
        ensure!(
            used.iter()
                .enumerate()
                .skip(2)
                .all(|(id, &owned)| !owned || volume.allocated(id as u32)),
            "exFAT 位图错误，已引用簇被标为空闲"
        );
        Ok(volume)
    }

    fn directory(&self, path: &str) -> Result<u32> {
        let mut id = self.root;
        for name in components(path)? {
            let dir = &self.dirs[&id];
            let index = dir
                .lookup(&self.key(name)?)
                .with_context(|| missing(path))?;
            let item = &dir.items[index];
            ensure!(item.entry.kind == Kind::Directory, "不是目录 {name}");
            id = item.chain[0];
        }
        Ok(id)
    }

    pub(super) fn list(&self, path: &str) -> Result<Vec<Entry>> {
        let id = self.directory(path)?;
        let mut entries: Vec<_> = self.dirs[&id]
            .items
            .iter()
            .map(|i| i.entry.clone())
            .collect();
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    }

    pub(super) fn read(&self, file: &mut File, path: &str, limit: usize) -> Result<Vec<u8>> {
        let (path_dir, name) = split(path)?;
        let dir = &self.dirs[&self.directory(path_dir)?];
        let index = dir
            .lookup(&self.key(name)?)
            .with_context(|| missing(path))?;
        let item = &dir.items[index];
        ensure!(
            item.entry.kind == Kind::File && item.entry.size <= limit as u64,
            "exFAT 需要限制长度内的普通文件"
        );
        let mut result = vec![0; item.entry.size as usize];
        self.load(file, &item.chain, &mut result[..item.valid as usize])?;
        Ok(result)
    }
}
