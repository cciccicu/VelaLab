//! In-band YAFFS2 on the stock BES NAND. Resolve object headers and
//! chunks newest-first, including shrinking, unlinking and rename shadows.
//! Append to erased blocks only. Garbage collection remains guest-owned.
use super::volume::*;
use crate::{
    Device, ErrorCode, Storage,
    provision::{
        nand::{CHUNK, NAND_PAGES, STRIDE, installed, object_header},
        put, words,
    },
};
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    fs::File,
    ops::Range,
};

const BLOCK: u32 = 64;
const ROOT: u32 = 1;
const DELETED: u32 = 4;
const MAX_ID: u32 = 0x3ffff;
const HEADER: u32 = 1 << 31;
const SHRINK: u32 = 1 << 30;
const SHADOW: u32 = 1 << 29;
const ID_MASK: u32 = 0x0fff_ffff;
const FINAL_SEQ: u32 = 0xefff_ff00;

pub(super) fn pages(device: &Device, partition: &str) -> Result<Range<u32>> {
    let storage = device.model.storage;
    let layout = installed(&device.path, storage)?;
    match partition {
        "system"
            if matches!(
                storage,
                Storage::Yaffs { .. } | Storage::IndexedYaffs { .. }
            ) =>
        {
            Ok(layout.system)
        }
        "data" => Ok(layout.data),
        _ => anyhow::bail!("没有 YAFFS2 分区 {partition}"),
    }
}

#[derive(Debug, Clone)]
struct Object {
    parent: u32,
    name: String,
    kind: Kind,
    size: usize,
    page: u32,
    hardlink: Option<u32>,
}

#[derive(Default)]
pub(super) struct Index {
    objects: BTreeMap<u32, Object>,
    data: HashMap<(u32, u32), (u32, usize)>,
    used: HashSet<u32>,
    free: VecDeque<u32>,
    next_page: Option<u32>,
    sequence: u32,
}

fn offset(page: u32) -> u64 {
    u64::from(page) * STRIDE as u64
}

impl Index {
    pub(super) fn open(file: &mut File, pages: Range<u32>) -> Result<Self> {
        ensure!(
            file.metadata()?.len() == (NAND_PAGES * STRIDE) as u64,
            "NAND 容量不符"
        );
        Self::scan(file, pages)
    }
    pub(super) fn edit(mut self, file: &mut File, edits: &[Edit<'_>]) -> Result<()> {
        for &edit in edits {
            self.apply(file, edit)?;
        }
        Ok(())
    }

    fn scan(file: &mut File, pages: Range<u32>) -> Result<Self> {
        ensure!(
            pages.start < pages.end
                && pages.start.is_multiple_of(BLOCK)
                && pages.end.is_multiple_of(BLOCK)
                && offset(pages.end) <= file.metadata()?.len(),
            "YAFFS2 分区边界错误"
        );
        let max = pages.len() * CHUNK;
        let mut index = Self {
            sequence: 0x1000,
            ..Default::default()
        };
        let mut order = Vec::new();
        let mut buf = vec![0; BLOCK as usize * STRIDE];
        for page in pages.step_by(BLOCK as usize) {
            read_at(file, offset(page), &mut buf[..STRIDE])?;
            match word(&buf, CHUNK) {
                u32::MAX if buf[..STRIDE].iter().all(|&v| v == 0xff) => index.free.push_back(page),
                0xffff_0000 => continue, // retired block
                0x21 => anyhow::bail!("YAFFS2 含检查点，暂不支持离线访问"),
                seq @ 0x1000..FINAL_SEQ => order.push((seq, page)),
                _ => anyhow::bail!("无法识别 YAFFS2 擦除块 {page}"),
            }
        }
        order.sort_unstable();
        let mut limits = HashMap::<u32, usize>::new();
        let mut ends = HashMap::<u32, usize>::new();
        for (seq, start) in order.into_iter().rev() {
            index.sequence = index.sequence.max(seq);
            read_at(file, offset(start), &mut buf)?;
            for (i, raw) in buf.chunks_exact(STRIDE).enumerate().rev() {
                let page = start + i as u32;
                let stamp = word(raw, CHUNK);
                if stamp == u32::MAX {
                    continue;
                }
                ensure!(stamp == seq, "YAFFS2 擦除块序号不一致，页 {page}");
                let packed = word(raw, CHUNK + 4);
                let id = packed & ID_MASK;
                let key = word(raw, CHUNK + 8);
                let n = word(raw, CHUNK + 12) as usize;
                if id == 0x10 {
                    continue;
                } // optional summary
                ensure!((1..=MAX_ID).contains(&id), "YAFFS2 对象号越界，页 {page}");
                index.used.insert(id);
                if key != 0 && key & HEADER == 0 {
                    let pos = (key as usize - 1) * CHUNK;
                    ensure!(
                        packed == id && n <= CHUNK && pos + n <= max,
                        "YAFFS2 数据页标签错误，页 {page}"
                    );
                    let n = if let Some(&limit) = limits.get(&id) {
                        if pos >= limit {
                            continue;
                        }
                        n.min(limit - pos)
                    } else {
                        // Data newer than the last header may extend a file.
                        let end = ends.entry(id).or_default();
                        *end = (*end).max(pos + n);
                        n
                    };
                    index.data.entry((id, key)).or_insert((page, n));
                    continue;
                }
                let kind = word(raw, 0);
                let parent = word(raw, 4);
                let removed = matches!(parent, 3 | DELETED);
                let size = if kind == 1 && !removed {
                    ensure!(
                        matches!(word(raw, 496), 0 | u32::MAX),
                        "YAFFS2 不支持大于 4 GiB 的文件"
                    );
                    word(raw, 292) as usize
                } else {
                    0
                };
                if key & HEADER != 0 {
                    ensure!(
                        packed >> 28 == kind && parent == key & ID_MASK,
                        "YAFFS2 头部与标签不一致，页 {page}"
                    );
                }
                if let Some(limit) = limits.get_mut(&id) {
                    if removed || key & SHRINK != 0 || (key == 0 && word(raw, 492) == 1) {
                        *limit = (*limit).min(size);
                    }
                    continue;
                }
                limits.insert(id, size);
                if removed || id <= DELETED {
                    continue;
                }
                if key & SHADOW != 0 || key == 0 {
                    let shadow = word(raw, 488);
                    if (1..=MAX_ID).contains(&shadow) {
                        limits.entry(shadow).or_insert(0);
                    }
                }
                let end = memchr::memchr(0, &raw[10..266]).context("YAFFS2 文件名未结束")?;
                let name = std::str::from_utf8(&raw[10..10 + end])?;
                ensure!(!name.is_empty() && !name.contains('/'), "YAFFS2 文件名无效");
                let len = size.max(ends.get(&id).copied().unwrap_or(0));
                ensure!(len <= max, "YAFFS2 文件长度越界");
                let filetype = match kind {
                    1 => Kind::File,
                    3 => Kind::Directory,
                    2 | 4 => Kind::Link,
                    5 => Kind::Special,
                    _ => anyhow::bail!("YAFFS2 对象类型错误，页 {page}"),
                };
                index.objects.insert(
                    id,
                    Object {
                        parent,
                        name: name.into(),
                        kind: filetype,
                        size: len,
                        page,
                        hardlink: (kind == 4).then(|| word(raw, 296)),
                    },
                );
            }
        }
        let mut names = BTreeSet::new();
        for obj in index.objects.values() {
            ensure!(
                names.insert((obj.parent, &obj.name)),
                "YAFFS2 存在重名记录 {}",
                obj.name
            );
        }
        Ok(index)
    }

    fn lookup(&self, parent: u32, name: &str) -> Option<u32> {
        self.objects
            .iter()
            .find(|(_, o)| o.parent == parent && o.name == name)
            .map(|(&id, _)| id)
    }

    fn directory(&self, path: &str) -> Result<u32> {
        let mut parent = ROOT;
        for name in components(path)? {
            let id = self.lookup(parent, name).with_context(|| missing(path))?;
            ensure!(self.objects[&id].kind == Kind::Directory, "不是目录 {name}");
            parent = id;
        }
        Ok(parent)
    }

    fn location<'a>(&self, path: &'a str) -> Result<(u32, &'a str)> {
        let (dir, name) = split(path)?;
        ensure!(name.len() <= 255, "YAFFS2 文件名过长");
        let parent = self.directory(dir)?;
        ensure!(parent != ROOT || name != "lost+found", "保留的 YAFFS2 目录");
        Ok((parent, name))
    }

    pub(super) fn list(&self, path: &str) -> Result<Vec<Entry>> {
        let parent = self.directory(path)?;
        let mut entries: Vec<_> = self
            .objects
            .values()
            .filter(|o| o.parent == parent)
            .map(|o| Entry {
                name: o.name.clone(),
                kind: o.kind,
                size: o.size as u64,
            })
            .collect();
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    }

    pub(super) fn read(&self, file: &mut File, path: &str, limit: usize) -> Result<Vec<u8>> {
        let (parent, name) = self.location(path)?;
        let id = self.lookup(parent, name).with_context(|| missing(path))?;
        let obj = &self.objects[&id];
        ensure!(
            obj.kind == Kind::File && obj.size <= limit,
            "YAFFS2 需要限制长度内的普通文件"
        );
        let mut out = vec![0; obj.size];
        for (i, chunk) in out.chunks_mut(CHUNK).enumerate() {
            if let Some(&(page, len)) = self.data.get(&(id, i as u32 + 1)) {
                let end = len.min(chunk.len());
                read_at(file, offset(page), &mut chunk[..end])?;
            }
        }
        Ok(out)
    }

    fn append(&mut self, file: &mut File, bytes: &[u8], id: u32, key: u32, n: u32) -> Result<u32> {
        let page = if let Some(page) = self.next_page {
            page
        } else {
            // Leave room for the guest's allocator and garbage collector.
            ensure!(
                self.free.len() > 5 && self.sequence + 1 < FINAL_SEQ,
                ErrorCode::NoSpace.with_message("YAFFS2 剩余擦除块不足")
            );
            let start = self.free.pop_front().context("YAFFS2 无空块")?;
            let mut block = vec![0; BLOCK as usize * STRIDE];
            read_at(file, offset(start), &mut block)?;
            ensure!(
                block.iter().all(|&v| v == 0xff),
                "YAFFS2 空块内有未识别内容"
            );
            self.sequence += 1;
            start
        };
        let mut record = [0xff; STRIDE];
        put(&mut record, 0, bytes);
        words(&mut record, CHUNK, &[self.sequence, id, key, n]);
        write_at(file, offset(page), &record)?;
        self.next_page = (!(page + 1).is_multiple_of(BLOCK)).then_some(page + 1);
        Ok(page)
    }

    fn apply(&mut self, file: &mut File, edit: Edit<'_>) -> Result<()> {
        let path = match edit {
            Edit::Mkdir(path)
            | Edit::Remove(path)
            | Edit::Put { path, .. }
            | Edit::Rename { from: path, .. } => path,
        };
        let (mut parent, mut name) = self.location(path)?;
        let found = self.lookup(parent, name);
        let is_put = matches!(edit, Edit::Put { .. });
        let date = u32::try_from(chrono::Utc::now().timestamp())?;
        let (id, mut header, dir, mut size) = if let Some(id) = found {
            ensure!(
                !matches!(edit, Edit::Mkdir(_) | Edit::Put { replace: false, .. }),
                conflict(path)
            );
            let old = &self.objects[&id];
            ensure!(
                matches!(old.kind, Kind::File | Kind::Directory)
                    && !self.objects.values().any(|e| e.hardlink == Some(id)),
                "不能修改链接目标或特殊对象"
            );
            ensure!(!is_put || old.kind == Kind::File, "不能用文件覆盖目录");
            let mut h = [0; CHUNK];
            read_at(file, offset(old.page), &mut h)?;
            (id, h, old.kind == Kind::Directory, old.size)
        } else {
            ensure!(
                matches!(edit, Edit::Mkdir(_) | Edit::Put { .. }),
                missing(path)
            );
            let id = (257..=MAX_ID)
                .find(|i| !self.used.contains(i))
                .context("YAFFS2 对象号耗尽")?;
            self.used.insert(id);
            (
                id,
                object_header(parent, name, !is_put, 0, date),
                !is_put,
                0,
            )
        };
        let mut shrink = false;
        match edit {
            Edit::Mkdir(_) => (),
            Edit::Put { data, .. } => {
                ensure!(data.len() < 1 << 31, "YAFFS2 文件过大");
                shrink = data.len() < size;
                size = data.len();
                for (i, chunk) in data.chunks(CHUNK).enumerate() {
                    self.append(file, chunk, id, i as u32 + 1, chunk.len() as u32)?;
                }
            }
            Edit::Rename { from, to } => {
                (parent, name) = self.location(to)?;
                ensure!(self.lookup(parent, name).is_none(), conflict(to));
                ensure!(
                    !dir || !to.strip_prefix(from).is_some_and(|s| s.starts_with('/')),
                    "不能移动到自身目录下"
                );
            }
            Edit::Remove(_) => {
                ensure!(
                    !self.objects.values().any(|o| o.parent == id),
                    "YAFFS2 目录非空"
                );
                parent = DELETED;
                name = "deleted";
                size = 0;
                shrink = !dir;
            }
        }
        let kind = if dir { 3 } else { 1 };
        words(&mut header, 4, &[parent]);
        header[10..266].fill(0);
        put(&mut header, 10, name.as_bytes());
        words(
            &mut header,
            288,
            &[date, if dir { u32::MAX } else { size as u32 }],
        );
        words(&mut header, 464, &[date, 0]);
        if is_put {
            words(&mut header, 284, &[date]);
            words(&mut header, 480, &[date, 0]);
        }
        words(&mut header, 488, &[0, u32::from(shrink), 0]);
        words(&mut header, 504, &[0, u32::from(shrink)]);
        let key = HEADER | parent | if shrink { SHRINK } else { 0 };
        let page = self.append(file, &header, id | (kind << 28), key, size as u32)?;
        if parent == DELETED {
            self.objects.remove(&id);
        } else {
            self.objects.insert(
                id,
                Object {
                    parent,
                    name: name.into(),
                    kind: if dir { Kind::Directory } else { Kind::File },
                    size,
                    page,
                    hardlink: None,
                },
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{offline::live, provision::nand};
    use std::fs;

    fn image() -> Result<(tempfile::TempDir, File, Range<u32>)> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("nand.img");
        let pages = 64..16 * 64;
        fs::write(&path, vec![0xff; offset(pages.end + 64) as usize])?;
        let initial = BTreeMap::from([("app/config", vec![0x44; CHUNK + 5])]);
        nand::data(dir.path(), &initial, pages.clone())?;
        let file = File::options().read(true).write(true).open(&path)?;
        Ok((dir, file, pages))
    }

    #[test]
    fn write_reopen_shrink_move_and_unlink() -> Result<()> {
        let (_root, mut file, pages) = image()?;
        let mut fs = Index::scan(&mut file, pages.clone())?;
        assert_eq!(
            fs.read(&mut file, "/app/config", 4096)?,
            vec![0x44; CHUNK + 5]
        );
        assert!(fs.read(&mut file, "/app/config", 2048 / 2).is_err());
        let large = vec![0xa7; CHUNK * 70 + 73];
        for edit in [
            Edit::Mkdir("/目录"),
            Edit::Put {
                path: "/目录/test",
                data: &large,
                replace: false,
            },
            Edit::Rename {
                from: "/app/config",
                to: "/目录/config",
            },
            Edit::Remove("/app"),
        ] {
            fs.apply(&mut file, edit)?;
        }
        let mut fs = Index::scan(&mut file, pages.clone())?;
        assert_eq!(fs.list("/")?.len(), 1);
        assert_eq!(fs.list("/目录")?.len(), 2);
        assert_eq!(fs.read(&mut file, "/目录/test", large.len())?, large);
        assert_eq!(
            fs.read(&mut file, "/目录/config", 4096)?,
            vec![0x44; CHUNK + 5]
        );
        for edit in [
            Edit::Mkdir("/目录"),
            Edit::Mkdir("/目录/../escape"),
            Edit::Rename {
                from: "/目录",
                to: "/目录/self",
            },
            Edit::Rename {
                from: "/目录/config",
                to: "/目录/test",
            },
            Edit::Put {
                path: "/目录/config",
                data: b"exists",
                replace: false,
            },
            Edit::Put {
                path: "/目录",
                data: b"bad",
                replace: true,
            },
            Edit::Remove("/目录"),
        ] {
            assert!(fs.apply(&mut file, edit).is_err());
        }
        for edit in [
            Edit::Put {
                path: "/目录/test",
                data: b"replacement",
                replace: true,
            },
            Edit::Put {
                path: "/目录/config",
                data: &[],
                replace: true,
            },
            Edit::Rename {
                from: "/目录",
                to: "/renamed",
            },
        ] {
            fs.apply(&mut file, edit)?;
        }
        let mut fs = Index::scan(&mut file, pages.clone())?;
        assert_eq!(fs.read(&mut file, "/renamed/test", 11)?, b"replacement");
        assert!(fs.read(&mut file, "/renamed/config", 0)?.is_empty());
        for path in ["/renamed/config", "/renamed/test", "/renamed"] {
            fs.apply(&mut file, Edit::Remove(path))?;
        }
        let fs = Index::scan(&mut file, pages.clone())?;
        assert!(fs.list("/")?.is_empty());
        for start in [0, pages.end] {
            let mut bytes = vec![0; offset(64) as usize];
            read_at(&mut file, offset(start), &mut bytes)?;
            ensure!(bytes.iter().all(|&n| n == 0xff));
        }
        Ok(())
    }

    #[test]
    fn later_extension_does_not_restore_bytes_before_truncation() -> Result<()> {
        let (_dir, mut file, pages) = image()?;
        let mut index = Index::scan(&mut file, pages.clone())?;
        let parent = index.directory("/app")?;
        let id = index.lookup(parent, "config").unwrap();
        let mut shrink = object_header(parent, "config", false, 3, 5);
        words(&mut shrink, 492, &[1]);
        words(&mut shrink, 508, &[1]);
        index.append(
            &mut file,
            &shrink,
            id | (1 << 28),
            HEADER | SHRINK | parent,
            3,
        )?;
        let len = CHUNK as u32 + 13;
        let extend = object_header(parent, "config", false, len, 6);
        index.append(&mut file, &extend, id | (1 << 28), HEADER | parent, len)?;
        let mut after = Index::scan(&mut file, pages.clone())?;
        let bytes = after.read(&mut file, "/app/config", 4096)?;
        assert_eq!(&bytes[..3], &[0x44; 3]);
        assert!(bytes[3..].iter().all(|&b| b == 0));

        let mut replacement = object_header(parent, "config", false, 0, 7);
        words(&mut replacement, 488, &[id]);
        words(&mut replacement, 504, &[id]);
        after.append(
            &mut file,
            &replacement,
            1000 | (1 << 28),
            HEADER | SHADOW | parent,
            0,
        )?;
        let after = Index::scan(&mut file, pages)?;
        assert!(after.read(&mut file, "/app/config", 0)?.is_empty());
        Ok(())
    }

    #[test]
    fn refuse_unknown_checkpoint_and_nearly_full_volumes() -> Result<()> {
        let (_root, mut file, pages) = image()?;
        let mut fs = Index::scan(&mut file, 64..7 * 64)?;
        assert!(fs.apply(&mut file, Edit::Mkdir("/reserve")).is_err());
        for seq in [0, 0x21, FINAL_SEQ] {
            write_at(&mut file, offset(128) + CHUNK as u64, &seq.to_le_bytes())?;
            assert!(Index::scan(&mut file, pages.clone()).is_err());
        }
        Ok(())
    }

    #[test]
    fn linked_files_and_unrecognized_erased_blocks_are_not_writable() -> Result<()> {
        let (_root, mut file, pages) = image()?;
        let mut index = Index::scan(&mut file, pages.clone())?;
        let parent = index.directory("/app")?;
        let target = index.lookup(parent, "config").unwrap();
        let mut link = object_header(parent, "alias", false, 0, 7);
        words(&mut link, 0, &[4]);
        words(&mut link, 296, &[target]);
        index.append(&mut file, &link, 1000 | (4 << 28), HEADER | parent, target)?;
        let mut index = Index::scan(&mut file, pages.clone())?;
        assert_eq!(index.list("/app")?[0].kind, Kind::Link);
        assert!(index.read(&mut file, "/app/alias", 4096).is_err());
        for name in ["/app/alias", "/app/config"] {
            assert!(index.apply(&mut file, Edit::Remove(name)).is_err());
            assert!(
                index
                    .apply(
                        &mut file,
                        Edit::Put {
                            path: name,
                            data: b"no",
                            replace: true
                        }
                    )
                    .is_err()
            );
        }
        let start = index.free[0];
        write_at(&mut file, offset(start + 1) - 1, &[0xef])?;
        assert!(Index::scan(&mut file, pages.clone()).is_err());
        write_at(&mut file, offset(start + 1) - 1, &[0xff])?;
        write_at(&mut file, offset(start + 2) - 1, &[0xef])?;
        let mut index = Index::scan(&mut file, pages)?;
        assert!(index.apply(&mut file, Edit::Mkdir("/new")).is_err());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "needs n66@3.1.32, worker, QEMU and Guest Tools"]
    async fn n66_guest_and_offline_yaffs_round_trip() -> Result<()> {
        live::file_round_trip("n66", "3.1.32").await
    }

    #[tokio::test]
    #[ignore = "needs q66@4.100.179, worker, QEMU and Guest Tools"]
    async fn q66_guest_and_offline_yaffs_round_trip() -> Result<()> {
        live::file_round_trip("q66", "4.100.179").await
    }
}
