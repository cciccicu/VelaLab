//! All writes go to the unpublished image. Only changed directories are
//! packed, preserving the order and raw records of untouched entries.
use super::{
    BOOT, Directory, Edit, File, Kind, Volume, conflict, directory::Item, missing, split, write_at,
};
use crate::ErrorCode;
use anyhow::{Context, Result, ensure};

impl Volume {
    fn mark(&mut self, id: u32, occupied: bool) {
        let bit = (id - 2) as usize;
        let mask = 1 << (bit % 8);
        if occupied {
            self.bitmap[bit / 8] |= mask;
        } else {
            self.bitmap[bit / 8] &= !mask;
        }
    }

    fn link(&mut self, chain: &[u32]) {
        for (i, &id) in chain.iter().enumerate() {
            self.fat[id as usize] = chain.get(i + 1).copied().unwrap_or(u32::MAX);
        }
    }

    fn allocate(&mut self, n: usize) -> Result<Vec<u32>> {
        let chain: Vec<_> = (2..self.fat.len() as u32)
            .filter(|&id| !self.allocated(id))
            .take(n)
            .collect();
        ensure!(
            chain.len() == n,
            ErrorCode::NoSpace.with_message("exFAT 空闲簇不足")
        );
        for &id in &chain {
            self.mark(id, true);
        }
        self.link(&chain);
        Ok(chain)
    }

    fn release(&mut self, chain: &[u32]) {
        for &id in chain {
            self.mark(id, false);
            self.fat[id as usize] = 0;
        }
    }

    fn store(&self, file: &mut File, chain: &[u32], data: &[u8]) -> Result<()> {
        ensure!(
            data.len().div_ceil(self.cluster) == chain.len(),
            "exFAT 写入长度错误"
        );
        for (&id, chunk) in chain.iter().zip(data.chunks(self.cluster)) {
            write_at(file, self.offset(id), chunk)?;
            if chunk.len() < self.cluster {
                write_at(
                    file,
                    self.offset(id) + chunk.len() as u64,
                    &vec![0; self.cluster - chunk.len()],
                )?;
            }
        }
        Ok(())
    }

    fn change(&mut self, id: u32) -> Result<&mut Directory> {
        let dir = self.dirs.get_mut(&id).context("exFAT 父目录缺失")?;
        dir.dirty = true;
        Ok(dir)
    }

    pub(super) fn apply(&mut self, file: &mut File, edit: Edit<'_>) -> Result<()> {
        let path = match edit {
            Edit::Put { path, .. }
            | Edit::Mkdir(path)
            | Edit::Rename { from: path, .. }
            | Edit::Remove(path) => path,
        };
        let (directory, name) = split(path)?;
        let parent = self.directory(directory)?;
        let key = self.key(name)?;
        let found = self.dirs[&parent].lookup(&key);
        if let Some(i) = found {
            ensure!(
                !matches!(edit, Edit::Put { replace: false, .. } | Edit::Mkdir(_)),
                conflict(path)
            );
            self.dirs[&parent].items[i].writable()?;
        }
        match edit {
            Edit::Mkdir(_) => {
                let chain = self.allocate(1)?;
                let first = chain[0];
                let mut item = Item::new(name, key, Kind::Directory);
                item.set_stream(chain.clone(), self.cluster as u64);
                self.dirs.insert(
                    first,
                    Directory {
                        parent,
                        chain,
                        system: Vec::new(),
                        items: Vec::new(),
                        dirty: true,
                    },
                );
                self.change(parent)?.items.push(item);
            }
            Edit::Put { data, .. } => {
                let mut item = if let Some(i) = found {
                    ensure!(
                        self.dirs[&parent].items[i].entry.kind == Kind::File,
                        "禁止用文件覆盖目录"
                    );
                    let old = self.change(parent)?.items.remove(i);
                    self.release(&old.chain);
                    old
                } else {
                    Item::new(name, key, Kind::File)
                };
                let chain = self.allocate(data.len().div_ceil(self.cluster))?;
                self.store(file, &chain, data)?;
                item.set_stream(chain, data.len() as u64);
                let items = &mut self.change(parent)?.items;
                items.insert(found.unwrap_or(items.len()), item);
            }
            Edit::Remove(_) => {
                let i = found.with_context(|| missing(path))?;
                let item = self.change(parent)?.items.remove(i);
                if item.entry.kind == Kind::Directory {
                    let id = item.chain[0];
                    ensure!(self.dirs[&id].items.is_empty(), "exFAT 目录非空");
                    self.dirs.remove(&id);
                }
                self.release(&item.chain);
            }
            Edit::Rename { to, .. } => {
                let i = found.with_context(|| missing(path))?;
                let (new_dir, new_name) = split(to)?;
                let new_parent = self.directory(new_dir)?;
                let new_key = self.key(new_name)?;
                let target = self.dirs[&new_parent].lookup(&new_key);
                ensure!(
                    target.is_none() || (parent == new_parent && target == found),
                    conflict(to)
                );
                let mut item = self.change(parent)?.items.remove(i);
                if item.entry.kind == Kind::Directory {
                    let id = item.chain[0];
                    let mut ancestor = new_parent;
                    while ancestor != self.root {
                        ensure!(ancestor != id, "禁止将目录移动到自身下级");
                        ancestor = self.dirs[&ancestor].parent;
                    }
                    self.dirs.get_mut(&id).context("exFAT 目录缺失")?.parent = new_parent;
                }
                item.set_name(new_name, new_key);
                let items = &mut self.change(new_parent)?.items;
                items.insert(if parent == new_parent { i } else { items.len() }, item);
            }
        }
        Ok(())
    }

    fn grow_directories(&mut self) -> Result<()> {
        // Updating a parent's stream length never changes its record count.
        let mut growth = Vec::new();
        for (&id, dir) in &self.dirs {
            let need = dir.used().div_ceil(self.cluster);
            if need > dir.chain.len() {
                growth.push((id, need - dir.chain.len()));
            }
        }
        for (id, n) in growth {
            let extra = self.allocate(n)?;
            let dir = self.change(id)?;
            dir.chain.extend(extra);
            let chain = dir.chain.clone();
            let parent = dir.parent;
            self.link(&chain);
            if id != self.root {
                let bytes = (chain.len() * self.cluster) as u64;
                let item = self
                    .change(parent)?
                    .items
                    .iter_mut()
                    .find(|i| i.chain.first() == Some(&id))
                    .context("exFAT 缺少上级目录记录")?;
                item.set_stream(chain, bytes);
            }
        }
        Ok(())
    }

    pub(super) fn save(&mut self, file: &mut File) -> Result<()> {
        self.grow_directories()?;
        for dir in self.dirs.values().filter(|d| d.dirty) {
            self.store(file, &dir.chain, &dir.encode(self.cluster))?;
        }
        self.store(file, &self.bitmap_chain, &self.bitmap)?;
        let bytes: Vec<_> = self.fat.iter().flat_map(|v| v.to_le_bytes()).collect();
        write_at(file, self.fat_offset, &bytes)?;
        let count = self.fat.len() - 2;
        let used = (2..self.fat.len() as u32)
            .filter(|&id| self.allocated(id))
            .count();
        let percent = (100 * used / count) as u8;
        // PercentInUse is excluded from both boot checksums.
        for base in [self.start, self.start + BOOT as u64] {
            write_at(file, base + 112, &[percent])?;
        }
        Ok(())
    }
}
