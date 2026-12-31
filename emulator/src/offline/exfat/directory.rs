//! The checksummed primary, stream and filename records form a single set.
//! Keep the original timestamps, attributes and UTF-16 case mapping when
//! moving an object. Reject unfamiliar active records before any edit.
use super::{Entry, Kind, Volume, half, wide, word};
use crate::provision::{put, words};
use anyhow::{Context, Result, ensure};
use chrono::{Datelike, Timelike};
use std::collections::BTreeSet;

pub(super) struct Directory {
    pub parent: u32,
    pub chain: Vec<u32>,
    pub system: Vec<u8>,
    pub items: Vec<Item>,
    pub dirty: bool,
}

pub(super) struct Item {
    pub entry: Entry,
    pub key: Vec<u16>,
    pub valid: u64,
    pub chain: Vec<u32>,
    raw: Vec<u8>,
}

pub(super) fn decode_case_table(bytes: &[u8]) -> Result<Vec<u16>> {
    let mut table = Vec::with_capacity(65536);
    let mut words = bytes.chunks_exact(2).map(|b| half(b, 0));
    while let Some(unit) = words.next() {
        if unit == u16::MAX && table.len() != u16::MAX as usize {
            let run = usize::from(words.next().context("exFAT 大写表缺少长度")?);
            ensure!(
                run > 0 && table.len() + run <= 65536,
                "exFAT 大写表索引越界"
            );
            for _ in 0..run {
                table.push(table.len() as u16);
            }
        } else {
            table.push(unit);
        }
    }
    ensure!(
        bytes.len().is_multiple_of(2) && table.len() == 65536,
        "exFAT 大写表长度错误"
    );
    Ok(table)
}

fn name_hash(key: &[u16]) -> u16 {
    key.iter()
        .flat_map(|unit| unit.to_le_bytes())
        .fold(0u16, |v, b| v.rotate_right(1).wrapping_add(u16::from(b)))
}

fn checksum(set: &[u8]) -> u16 {
    set[..2]
        .iter()
        .chain(&set[4..])
        .fold(0u16, |v, &b| v.rotate_right(1).wrapping_add(u16::from(b)))
}

fn now() -> u32 {
    let t = chrono::Utc::now();
    ((t.year().clamp(1980, 2107) as u32 - 1980) << 25)
        | (t.month() << 21)
        | (t.day() << 16)
        | (t.hour() << 11)
        | (t.minute() << 5)
        | (t.second() / 2)
}

impl Item {
    pub fn new(name: &str, key: Vec<u16>, kind: Kind) -> Self {
        let mut raw = vec![0; 64];
        raw[0] = 0x85;
        raw[4] = if kind == Kind::Directory { 0x10 } else { 0x20 };
        words(&mut raw, 8, &[now(); 3]);
        raw[22..25].fill(0x80); // timestamps in UTC
        raw[32] = 0xc0;
        let mut item = Self {
            entry: Entry {
                name: String::new(),
                kind,
                size: 0,
            },
            key: Vec::new(),
            valid: 0,
            chain: Vec::new(),
            raw,
        };
        item.set_name(name, key);
        item
    }

    pub fn writable(&self) -> Result<()> {
        ensure!(self.raw[4] & 1 == 0, "exFAT 对象为只读");
        Ok(())
    }

    fn finish(&mut self) {
        let checksum = checksum(&self.raw);
        put(&mut self.raw, 2, &checksum.to_le_bytes());
    }

    pub fn set_name(&mut self, name: &str, key: Vec<u16>) {
        let units: Vec<_> = name.encode_utf16().collect();
        let records = units.len().div_ceil(15);
        self.raw.resize(64 + 32 * records, 0);
        self.raw[64..].fill(0);
        self.raw[1] = (1 + records) as u8;
        self.raw[35] = units.len() as u8;
        put(&mut self.raw, 36, &name_hash(&key).to_le_bytes());
        for (record, part) in self.raw[64..].chunks_exact_mut(32).zip(units.chunks(15)) {
            record[0] = 0xc1;
            for (slot, unit) in record[2..].chunks_exact_mut(2).zip(part) {
                slot.copy_from_slice(&unit.to_le_bytes());
            }
        }
        self.entry.name = name.into();
        self.key = key;
        self.finish();
    }

    /// Host allocations always use an explicit FAT chain, even if adjacent.
    pub fn set_stream(&mut self, chain: Vec<u32>, len: u64) {
        self.entry.size = len;
        self.valid = len;
        self.chain = chain;
        self.raw[33] = 1;
        put(&mut self.raw, 40, &len.to_le_bytes());
        words(
            &mut self.raw,
            52,
            &[self.chain.first().copied().unwrap_or(0)],
        );
        put(&mut self.raw, 56, &len.to_le_bytes());
        words(&mut self.raw, 12, &[now()]);
        self.raw[21] = 0;
        self.raw[23] = 0x80;
        self.finish();
    }
}

impl Directory {
    pub fn lookup(&self, key: &[u16]) -> Option<usize> {
        self.items.iter().position(|i| i.key == key)
    }

    pub fn used(&self) -> usize {
        self.system.len() + self.items.iter().map(|i| i.raw.len()).sum::<usize>()
    }

    pub fn encode(&self, cluster: usize) -> Vec<u8> {
        let mut buf = Vec::with_capacity(self.chain.len() * cluster);
        buf.extend_from_slice(&self.system);
        for item in &self.items {
            buf.extend_from_slice(&item.raw);
        }
        buf.resize(self.chain.len() * cluster, 0);
        buf
    }
}

impl Volume {
    pub(super) fn key(&self, name: &str) -> Result<Vec<u16>> {
        ensure!(
            !name.is_empty()
                && !name.ends_with([' ', '.'])
                && !name
                    .chars()
                    .any(|c| c.is_control() || r#""*/:<>?\|"#.contains(c)),
            "无效的 exFAT 文件名"
        );
        let key: Vec<_> = name
            .encode_utf16()
            .map(|u| self.upper[u as usize])
            .collect();
        ensure!(key.len() <= 255, "exFAT 文件名超过 255 个 UTF-16 单元");
        Ok(key)
    }

    fn item(&self, raw: &[u8]) -> Result<Item> {
        ensure!(
            half(raw, 2) == checksum(raw) && raw[32] == 0xc0 && matches!(raw[33], 1 | 3),
            "exFAT 目录校验值或流属性错误"
        );
        let len = raw[35] as usize;
        ensure!(
            len > 0 && raw.len() == 64 + len.div_ceil(15) * 32,
            "不支持的 exFAT 名称或附加记录"
        );
        let mut name = Vec::new();
        for r in raw[64..].chunks_exact(32) {
            ensure!(r[0] == 0xc1, "exFAT 名称记录错误");
            name.extend(r[2..].chunks_exact(2).map(|p| half(p, 0)));
        }
        let name = String::from_utf16(&name[..len])?;
        let key = self.key(&name)?;
        ensure!(name_hash(&key) == half(raw, 36), "exFAT 名称散列错误");
        let valid = wide(raw, 40);
        let first = word(raw, 52);
        let size = wide(raw, 56);
        ensure!(valid <= size, "exFAT 有效长度超过文件大小");
        let kind = if raw[4] & 0x10 != 0 {
            ensure!(
                valid == size && size > 0 && size.is_multiple_of(self.cluster as u64),
                "exFAT 目录长度无效"
            );
            Kind::Directory
        } else {
            Kind::File
        };
        let chain = self.chain(first, Some(size), raw[33] & 2 != 0)?;
        Ok(Item {
            entry: Entry { name, kind, size },
            key,
            valid,
            chain,
            raw: raw.into(),
        })
    }

    pub(super) fn directory_records(
        &self,
        parent: u32,
        chain: Vec<u32>,
        raw: &[u8],
        mut claim: impl FnMut(&[u32]) -> Result<()>,
    ) -> Result<Directory> {
        let mut dir = Directory {
            parent,
            chain,
            system: Vec::new(),
            items: Vec::new(),
            dirty: false,
        };
        let mut keys = BTreeSet::new();
        let mut pos = 0;
        while pos < raw.len() {
            let record = &raw[pos..pos + 32];
            match record[0] {
                0 => break,
                1..=0x7f => (),
                0x81..=0x83 if dir.chain[0] == self.root => dir.system.extend_from_slice(record),
                0x85 => {
                    let n = usize::from(record[1]);
                    ensure!((2..=18).contains(&n), "exFAT 目录记录数量错误");
                    let end = pos + (n + 1) * 32;
                    let item = self.item(raw.get(pos..end).context("exFAT 目录记录不完整")?)?;
                    claim(&item.chain)?;
                    ensure!(keys.insert(item.key.clone()), "exFAT 目录含重名文件");
                    dir.items.push(item);
                    pos = end;
                    continue;
                }
                ty => anyhow::bail!("不支持的 exFAT 目录记录 {ty:#x}"),
            }
            pos += 32;
        }
        Ok(dir)
    }
}
