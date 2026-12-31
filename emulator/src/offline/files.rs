//! One disk handle per read view. Edits always rebuild the index on a
//! private copy, including revalidation after the last write.
use super::{
    Offline, exfat,
    gpt::Partition,
    regular,
    volume::{Edit, Entry},
    yaffs,
};
use crate::Storage;
use anyhow::Result;
use std::{fs::File, ops::Range};

enum Location {
    Nand(Range<u32>),
    Emmc(Partition),
}

enum Index {
    Yaffs(yaffs::Index),
    ExFat(exfat::Volume),
}

pub struct View<'a> {
    _storage: &'a Offline,
    file: File,
    index: Index,
}

impl Offline {
    /// Physical volume mounted at /data by this device.
    pub fn data_partition(&self) -> &'static str {
        match self.device.model.storage {
            Storage::XringEmmc { .. } => "user_data",
            _ => "data",
        }
    }

    pub fn files(&self, partition: &str) -> Result<View<'_>> {
        self.location(partition)?.open(self)
    }

    pub fn edit_files(&mut self, partition: &str, edits: &[Edit<'_>]) -> Result<()> {
        self.location(partition)?.edit(self, edits)
    }

    fn location(&self, partition: &str) -> Result<Location> {
        Ok(match self.device.model.storage {
            Storage::Yaffs { .. } | Storage::IndexedYaffs { .. } | Storage::Resource { .. } => {
                Location::Nand(yaffs::pages(&self.device, partition)?)
            }
            Storage::Emmc { .. } | Storage::DualNorEmmc { .. } | Storage::XringEmmc { .. } => {
                Location::Emmc(self.partition(partition)?)
            }
        })
    }
}

impl Location {
    fn disk(&self) -> &'static str {
        match self {
            Self::Nand(_) => "nand.img",
            Self::Emmc(_) => "emmc.img",
        }
    }

    fn index(&self, file: &mut File) -> Result<Index> {
        Ok(match self {
            Self::Nand(pages) => Index::Yaffs(yaffs::Index::open(file, pages.clone())?),
            Self::Emmc(part) => Index::ExFat(exfat::Volume::open(file, part)?),
        })
    }

    fn open<'a>(&self, storage: &'a Offline) -> Result<View<'a>> {
        let mut file = regular(&storage.device.path.join(self.disk()))?;
        let index = self.index(&mut file)?;
        Ok(View {
            _storage: storage,
            file,
            index,
        })
    }

    fn edit(&self, storage: &mut Offline, edits: &[Edit<'_>]) -> Result<()> {
        if edits.is_empty() {
            return Ok(());
        }
        storage.edit_image(self.disk(), |file| {
            match self.index(file)? {
                Index::Yaffs(index) => index.edit(file, edits)?,
                Index::ExFat(volume) => volume.edit(file, edits)?,
            }
            self.index(file)?;
            Ok(())
        })
    }
}

impl View<'_> {
    pub fn list(&self, path: &str) -> Result<Vec<Entry>> {
        match &self.index {
            Index::Yaffs(index) => index.list(path),
            Index::ExFat(volume) => volume.list(path),
        }
    }

    pub fn read(&mut self, path: &str, limit: usize) -> Result<Vec<u8>> {
        match &self.index {
            Index::Yaffs(index) => index.read(&mut self.file, path, limit),
            Index::ExFat(volume) => volume.read(&mut self.file, path, limit),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{offline::tests::fixture, provision::emmc::format};
    use std::collections::BTreeMap;

    #[test]
    fn reads_share_a_view_and_failed_batches_leave_the_original_intact() -> Result<()> {
        let root = tempfile::tempdir()?;
        let device = fixture(root.path(), "q63")?;
        let part = Partition {
            start: 0,
            bytes: 16 << 20,
        };
        let contents = BTreeMap::from([("dir/a", vec![1]), ("dir/b", vec![2])]);
        {
            let mut disk = File::create(device.path.join("emmc.img"))?;
            disk.set_len(part.bytes)?;
            format(&mut disk, part.start, part.bytes, &contents)?;
        }
        let mut gate = device.offline()?;
        let data = Location::Emmc(part);
        assert!(
            data.edit(
                &mut gate,
                &[Edit::Remove("/dir/a"), Edit::Remove("/missing")]
            )
            .is_err()
        );
        {
            let mut view = data.open(&gate)?;
            assert_eq!(view.list("/dir")?.len(), 2);
            let mut second = data.open(&gate)?;
            assert_eq!(view.read("/dir/a", 1)?, [1]);
            assert_eq!(second.read("/dir/b", 1)?, [2]);
            assert_eq!(view.read("/dir/b", 1)?, [2]);
        }
        data.edit(&mut gate, &[Edit::Remove("/dir/b")])?;
        let mut view = data.open(&gate)?;
        assert_eq!(view.list("/dir")?.len(), 1);
        assert_eq!(view.read("/dir/a", 1)?, [1]);
        assert!(view.read("/dir/b", 1).is_err());
        Ok(())
    }
}
