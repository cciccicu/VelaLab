//! Read a saved log from a GPT partition without mounting the guest's eMMC.
use super::{MAX_BYTES, read_at, word};
use anyhow::{Context, Result, bail, ensure};
use std::{collections::HashSet, fs::File};

fn wide(buf: &[u8], pos: usize) -> u64 {
    u64::from_le_bytes(buf[pos..pos + 8].try_into().unwrap())
}

struct Volume<'a> {
    file: &'a mut File,
    fat: u64,
    heap: u64,
    count: u32,
    cluster_size: usize,
}

struct Entry {
    cluster: u32,
    contiguous: bool,
    len: usize,
}

impl Volume<'_> {
    fn load(&mut self, entry: Entry) -> Result<Vec<u8>> {
        ensure!(entry.len <= MAX_BYTES, "exFAT 日志或目录长度异常");
        let mut data = vec![0; entry.len];
        let mut cluster = entry.cluster;
        let mut visited = HashSet::new();
        for (i, dest) in data.chunks_mut(self.cluster_size).enumerate() {
            if i != 0 {
                if entry.contiguous {
                    cluster += 1;
                } else {
                    let mut next = [0; 4];
                    read_at(self.file, self.fat + u64::from(cluster) * 4, &mut next)?;
                    cluster = u32::from_le_bytes(next);
                }
            }
            ensure!(
                cluster >= 2 && cluster - 2 < self.count && visited.insert(cluster),
                "exFAT 日志簇链不完整或存在循环"
            );
            let pos = self.heap + u64::from(cluster - 2) * self.cluster_size as u64;
            read_at(self.file, pos, dest)?;
        }
        Ok(data)
    }
}

fn find(dir: &[u8], name: &str) -> Result<Entry> {
    let mut records = dir.chunks_exact(32);
    while let Some(item) = records.next() {
        if item[0] == 0 {
            break;
        }
        if item[0] != 0x85 || item[1] < 2 {
            continue;
        }
        let stream = records.next().context("exFAT 目录记录不完整")?;
        let mut utf16 = Vec::new();
        for record in records.by_ref().take(item[1] as usize - 1) {
            if record[0] == 0xc1 {
                utf16.extend(
                    record[2..]
                        .chunks_exact(2)
                        .map(|p| u16::from_le_bytes([p[0], p[1]])),
                );
            }
        }
        if stream[0] == 0xc0
            && utf16
                .into_iter()
                .take(stream[3] as usize)
                .eq(name.encode_utf16())
        {
            return Ok(Entry {
                cluster: word(stream, 20),
                contiguous: stream[1] & 2 != 0,
                len: usize::try_from(wide(stream, 8))?,
            });
        }
    }
    bail!("固件尚未创建 {name}")
}

pub(super) fn read(
    file: &mut File,
    base: u64,
    partition: &str,
    folder: &str,
    name: &str,
) -> Result<Vec<u8>> {
    // write_gpt places 128 entries of 128 bytes at LBA 2, after any RPMB.
    let mut table = [0; 128 * 128];
    read_at(file, base + 1024, &mut table)?;
    let part = table
        .chunks_exact(128)
        .find(|entry| {
            entry[56..]
                .chunks_exact(2)
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .take_while(|&c| c != 0)
                .eq(partition.encode_utf16())
        })
        .with_context(|| format!("找不到日志分区 {partition}"))?;
    let first = wide(part, 32);
    let last = wide(part, 40);
    ensure!(
        first <= last && last < (file.metadata()?.len() - base) / 512,
        "日志分区越界"
    );
    let start = base + first * 512;
    let mut boot = [0; 512];
    read_at(file, start, &mut boot)?;
    ensure!(
        &boot[3..11] == b"EXFAT   " && boot[108] == 9 && boot[109] <= 14,
        "无法识别 exFAT 日志分区"
    );
    let mut volume = Volume {
        file,
        fat: start + u64::from(word(&boot, 80)) * 512,
        heap: start + u64::from(word(&boot, 88)) * 512,
        cluster_size: 512 << boot[109],
        count: word(&boot, 92),
    };
    ensure!(
        volume.heap + u64::from(volume.count) * volume.cluster_size as u64
            <= base + (last + 1) * 512,
        "exFAT 簇超出分区"
    );
    // Vela's top-level log directory is created on the first root cluster.
    let root = volume.load(Entry {
        cluster: word(&boot, 96),
        contiguous: false,
        len: volume.cluster_size,
    })?;
    let dir = volume.load(find(&root, folder)?)?;
    volume.load(find(&dir, name)?)
}
