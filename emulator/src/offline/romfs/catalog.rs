//! genromfs may pad between entries to align individual payloads. Follow
//! checked directory offsets rather than treating padding as another inode.
use super::{Entry, Kind, components, missing};
use crate::provision::manifest;
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, VecDeque},
    ops::Range,
};

pub(super) struct Catalog {
    pub label: String,
    pub root: usize,
    nodes: BTreeMap<String, (Entry, Range<usize>)>,
}

pub(super) const STORE_IMAGE_LEN: usize = 1024;

pub(super) fn word(b: &[u8], offset: usize) -> usize {
    u32::from_be_bytes(b[offset..offset + 4].try_into().unwrap()) as usize
}

pub(super) fn sum(bytes: &[u8]) -> u32 {
    bytes.chunks_exact(4).fold(0u32, |v, w| {
        v.wrapping_add(u32::from_be_bytes(w.try_into().unwrap()))
    })
}

fn name(bytes: &[u8], position: usize) -> Result<(&str, usize)> {
    let field = bytes.get(position + 16..).context("ROMFS 名称越界")?;
    let n = memchr::memchr(0, &field[..field.len().min(256)]).context("ROMFS 名称过长或未结束")?;
    let data = position + 16 + (n + 1).next_multiple_of(16);
    ensure!(data <= bytes.len(), "ROMFS 名称对齐越界");
    Ok((std::str::from_utf8(&field[..n])?, data))
}

impl Catalog {
    /// S5 ships a header-only store volume. Accept the exact logical export
    /// or its zero-padded OTA representation, without synthesizing an inode.
    pub fn store(image: &[u8]) -> Result<Self> {
        if image.get(8..12) != Some(&32u32.to_be_bytes()) {
            return Self::parse(image);
        }
        manifest::romfs("store", image.len() as u64, image)?;
        ensure!(
            matches!(image.len(), 32 | STORE_IMAGE_LEN)
                && &image[16..21] == b"store"
                && image[21..].iter().all(|&b| b == 0),
            "store 空卷格式错误"
        );
        Ok(Self {
            label: "store".into(),
            root: 32,
            nodes: BTreeMap::new(),
        })
    }

    pub fn parse(image: &[u8]) -> Result<Self> {
        manifest::romfs("ROMFS", image.len() as u64, image)?;
        let size = word(image, 8);
        ensure!(
            image[size..].iter().all(|b| matches!(b, 0 | 0xff)),
            "ROMFS 尾部不是擦除填充"
        );
        let bytes = &image[..size];
        let (label, root) = name(bytes, 0)?;
        let mut pending = VecDeque::from([(root, String::from("/"))]);
        let mut nodes = BTreeMap::new();
        let mut ranges = BTreeMap::new();
        let mut links = Vec::new();
        let mut budget = 32usize << 20;
        while let Some((mut pos, dir)) = pending.pop_front() {
            while pos != 0 {
                ensure!(
                    pos >= root && pos.is_multiple_of(16) && pos + 32 <= size,
                    "ROMFS 文件头越界 {pos:#x}"
                );
                let packed = word(bytes, pos);
                let next = packed & !15;
                let spec = word(bytes, pos + 4);
                let size_bytes = word(bytes, pos + 8);
                let (key, payload) = name(bytes, pos)?;
                let end = payload
                    .checked_add(size_bytes)
                    .context("ROMFS 数据偏移溢出")?;
                ensure!(
                    end <= size && sum(&bytes[pos..payload]) == 0,
                    "ROMFS 文件头校验或大小错误 {pos:#x}"
                );
                ensure!(
                    !key.is_empty()
                        && !key.contains(['/', '\\'])
                        && !key.chars().any(char::is_control),
                    "ROMFS 文件名无效"
                );
                ensure!(next == 0 || next >= end, "ROMFS 目录指针回绕或重叠");
                ensure!(
                    ranges.len() < 131072 && ranges.insert(pos, end).is_none(),
                    "ROMFS 目录循环或条目过多"
                );
                let kind = match packed & 7 {
                    0 => {
                        links.push(spec);
                        Kind::Link
                    }
                    1 => Kind::Directory,
                    2 => Kind::File,
                    3 => Kind::Link,
                    _ => Kind::Special,
                };
                if pos == root {
                    ensure!(
                        key == "." && kind == Kind::Directory && spec == root,
                        "ROMFS 根节点错误"
                    );
                } else if matches!(key, "." | "..") {
                    ensure!(packed & 7 == 0, "ROMFS 目录自身链接类型错误");
                } else {
                    let path = format!("{dir}{key}");
                    ensure!(path.len() <= 4096, "ROMFS 路径过长");
                    budget = budget
                        .checked_sub(path.len())
                        .context("ROMFS 目录总量超限")?;
                    if kind == Kind::Directory {
                        ensure!(spec != 0 && size_bytes == 0, "ROMFS 子目录偏移或长度错误");
                        pending.push_back((spec, format!("{path}/")));
                    }
                    let node = Entry {
                        name: key.into(),
                        kind,
                        size: size_bytes as u64,
                    };
                    ensure!(
                        nodes.insert(path, (node, payload..end)).is_none(),
                        "ROMFS 条目重名"
                    );
                }
                pos = next;
            }
        }
        ensure!(!ranges.is_empty(), "ROMFS 根目录缺失");
        let mut before = root;
        for (&at, &end) in &ranges {
            ensure!(at >= before, "ROMFS 节点相互重叠");
            before = end;
        }
        ensure!(
            links
                .iter()
                .all(|p| ranges.contains_key(p) && word(bytes, *p) & 7 != 0),
            "ROMFS 硬链接目标错误"
        );
        Ok(Self {
            label: label.into(),
            root,
            nodes,
        })
    }

    pub fn list(&self, path: &str) -> Result<Vec<Entry>> {
        let _ = components(path)?;
        let prefix = if path == "/" {
            path.to_owned()
        } else {
            let (entry, _) = self.nodes.get(path).with_context(|| missing(path))?;
            ensure!(entry.kind == Kind::Directory, "ROMFS 目标不是目录");
            format!("{path}/")
        };
        Ok(self
            .nodes
            .iter()
            .filter_map(|(key, (entry, _))| {
                key.strip_prefix(&prefix)
                    .filter(|rest| !rest.contains('/'))
                    .map(|_| entry.clone())
            })
            .collect())
    }

    pub fn file(&self, path: &str, limit: usize) -> Result<Range<usize>> {
        let _ = components(path)?;
        let (entry, range) = self.nodes.get(path).with_context(|| missing(path))?;
        ensure!(
            entry.kind == Kind::File && range.len() <= limit,
            "ROMFS 需要限制长度内的普通文件"
        );
        Ok(range.clone())
    }
}
