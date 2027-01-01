//! Exclusive access to a stopped instance's storage. Hold both of the
//! lifecycle locks through publication, including during long disk copies.

mod duplicate;

use crate::Device;
use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};
use tempfile::NamedTempFile;

mod exfat;
mod files;
mod gpt;
mod littlefs;
#[cfg(test)]
mod live;
mod reset;
pub(crate) mod volume;
mod yaffs;

// A ROMFS image may live inside YAFFS2 or in its own NAND or GPT partition.
mod romfs;

pub use files::View;
pub use littlefs::FactoryInfo;
pub use reset::Reset;
pub use romfs::Archive;
pub use volume::{Edit, Entry, Kind};

/// Exclusive access to one stopped instance. Drop the guard before starting it.
pub struct Offline {
    device: Device,
    _startup: File,
    _lifecycle: File,
}

impl Device {
    pub fn offline(&self) -> Result<Offline> {
        ensure!(
            fs::symlink_metadata(&self.path)?.is_dir(),
            "实例存储必须是实际目录"
        );
        let lifecycle = self.lifecycle_lock()?;
        let startup = self.startup_lock()?;
        // Refresh the display name and other persisted metadata after locking.
        Ok(Offline {
            device: self.check_identity()?,
            _startup: startup,
            _lifecycle: lifecycle,
        })
    }
}

// Every complete provision has these files. Guest Tools state and optional
// link keys have different clone and reset semantics and stay with each caller.
fn provisioned_files(model: &crate::Model) -> impl Iterator<Item = &'static str> {
    model
        .firmware_files
        .iter()
        .copied()
        .chain(model.images())
        .chain(model.is_xring().then_some("xring.json"))
        .chain(["companion/companion.json"])
}

fn check_companion(dir: &Path) -> Result<()> {
    ensure!(
        fs::symlink_metadata(dir.join("companion"))?.is_dir(),
        "伴侣存档必须是实际目录"
    );
    Ok(())
}

fn regular(path: &Path) -> Result<File> {
    ensure!(
        fs::symlink_metadata(path)?.is_file(),
        "实例文件不能是链接或特殊文件 {}",
        path.display()
    );
    Ok(File::open(path)?)
}

// eMMC can have gigabytes of unwritten sectors. Leave such ranges sparse
// where supported. Never hardlink a writable image, even as an optimization.
fn copy_image(mut source: File, dest: &mut File) -> Result<u64> {
    let size = source.metadata()?.len();
    let mut buf = vec![0; size.min(1 << 20) as usize];
    let zero = vec![0; buf.len()];
    let mut pos = 0;
    #[cfg(windows)]
    let mut requested_sparse = false;
    while pos < size {
        let n = (size - pos).min(buf.len() as u64) as usize;
        source.read_exact(&mut buf[..n])?;
        pos += n as u64;
        if buf[..n] == zero[..n] {
            #[cfg(windows)]
            if !requested_sparse {
                crate::sparse::enable_if_supported(dest);
                requested_sparse = true;
            }
            // On hosts that expose holes skip the rest of the extent.
            // Filesystems without SEEK_DATA retain the zero-buffer path.
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            if pos < size {
                use rustix::{
                    fs::{SeekFrom::Data, seek},
                    io::Errno,
                };
                match seek(&source, Data(pos)) {
                    Ok(next) => {
                        ensure!((pos..=size).contains(&next), "镜像数据偏移超出原始大小");
                        pos = next;
                    }
                    Err(Errno::NXIO) => pos = size,
                    Err(Errno::INVAL | Errno::OPNOTSUPP | Errno::NOSYS) => (),
                    Err(e) => return Err(e.into()),
                }
            }
            dest.seek(SeekFrom::Start(pos))?;
        } else {
            dest.write_all(&buf[..n])?;
        }
    }
    ensure!(
        source.metadata()?.len() == size,
        "复制过程中镜像长度发生变化"
    );
    dest.set_len(size)?;
    dest.rewind()?;
    Ok(size)
}

impl Offline {
    /// The only write handle is a fresh file on the same filesystem.
    /// Nothing is published if validation or any write fails.
    /// The mutable borrow also excludes a second writer through this
    /// same guard, even when multiple callers share the device handle.
    fn edit_image<T>(
        &mut self,
        name: &str,
        edit: impl FnOnce(&mut File) -> Result<T>,
    ) -> Result<T> {
        ensure!(
            self.device.model.images().any(|i| i == name),
            "不是此机型的镜像 {name}"
        );
        let path = self.device.path.join(name);
        let mut tmp = NamedTempFile::new_in(&self.device.path)?;
        let file = tmp.as_file_mut();
        let size = copy_image(regular(&path)?, file)?;
        let result = edit(file)?;
        ensure!(file.metadata()?.len() == size, "镜像容量发生变化");
        file.sync_all()?;
        tmp.persist(&path)
            .with_context(|| format!("保存镜像 {}", path.display()))?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ErrorCode, Host, Model, OperationError, StoredInstance, write_json};

    pub(super) fn fixture(root: &Path, board: &str) -> Result<Device> {
        let host = Host::new("unused-worker", "unused-qemu", root);
        let path = host.path("source")?;
        fs::create_dir(&path)?;
        let identity =
            Model::select(board, None)?.config("test".into(), "02:00:00:00:00:01".into());
        write_json(&path.join("device.json"), &StoredInstance::new(identity))?;
        host.device("source")
    }

    #[test]
    fn cannot_open_a_busy_running_or_replaced_instance() -> Result<()> {
        let root = tempfile::tempdir()?;
        let d = fixture(root.path(), "n66")?;
        let code = || OperationError::classify(&d.offline().err().unwrap()).code;
        {
            let _worker = d.startup_lock()?;
            assert_eq!(code(), ErrorCode::Busy);
        }
        {
            let _guard = d.offline()?;
            assert_eq!(code(), ErrorCode::Busy);
            assert!(d.update_config(Default::default()).is_err());
            assert!(d.startup_lock().is_err());
            assert!(d.delete().is_err());
        }
        let pid = std::process::id();
        write_json(
            &d.path.join("current.json"),
            &serde_json::json!({
                "instance_id": d.config.instance_id, "session": "1", "pid": pid,
                "created": crate::lifecycle::process_time(pid)?.unwrap(),
                "endpoints": {"control": 0, "service": 0, "vnc": 0}
            }),
        )?;
        assert_eq!(code(), ErrorCode::InstanceRunning);
        write_json(
            &d.path.join("device.json"),
            &StoredInstance::new(d.identity().clone()),
        )?;
        assert_eq!(code(), ErrorCode::InstanceReplaced);
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "requires a temporary directory on a sparse-capable NTFS volume"]
    fn ntfs_copy_marks_zero_extents_sparse() -> Result<()> {
        use std::{
            os::windows::{fs::MetadataExt, io::AsRawHandle},
            ptr,
        };
        use windows_sys::Win32::{
            Storage::FileSystem::FILE_ATTRIBUTE_SPARSE_FILE,
            System::{
                IO::DeviceIoControl,
                Ioctl::{FILE_ALLOCATED_RANGE_BUFFER as Range, FSCTL_QUERY_ALLOCATED_RANGES},
            },
        };

        const SIZE: u64 = (8 << 20) + 31;
        let mut source = tempfile::tempfile()?;
        source.write_all(&[1])?;
        source.seek(SeekFrom::Start(SIZE - 1))?;
        source.write_all(&[2])?;
        source.rewind()?;
        let mut copy = tempfile::tempfile()?;
        assert_eq!(copy_image(source, &mut copy)?, SIZE);
        copy.sync_all()?;
        let metadata = copy.metadata()?;
        assert_eq!(metadata.len(), SIZE);
        assert_ne!(metadata.file_attributes() & FILE_ATTRIBUTE_SPARSE_FILE, 0);
        for (pos, expected) in [(0, 1), (4 << 20, 0), (SIZE - 1, 2)] {
            let mut byte = [0];
            copy.seek(SeekFrom::Start(pos))?;
            copy.read_exact(&mut byte)?;
            assert_eq!(byte, [expected]);
        }

        // Query a 64 KiB-aligned span well inside the gap. The flag alone
        // does not show whether the hole consumed any physical clusters.
        let middle = Range {
            FileOffset: 4 << 20,
            Length: 64 << 10,
        };
        let mut extent = Range::default();
        let mut written = 0;
        // SAFETY: both buffers and the synchronous file outlive the call.
        let ok = unsafe {
            DeviceIoControl(
                copy.as_raw_handle(),
                FSCTL_QUERY_ALLOCATED_RANGES,
                ptr::from_ref(&middle).cast(),
                size_of::<Range>() as u32,
                ptr::from_mut(&mut extent).cast(),
                size_of::<Range>() as u32,
                &mut written,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        assert_eq!(written, 0, "复制后的零区间仍有物理分配");
        Ok(())
    }

    #[test]
    fn copy_sparse_extents_between_unaligned_offsets_and_through_the_tail() -> Result<()> {
        const SIZE: usize = (11 << 20) + 31;
        let mut expected = vec![0u8; SIZE];
        let mut source = tempfile::tempfile()?;
        source.set_len(SIZE as u64)?;
        for offset in [112, (4 << 20) + 13, (8 << 20) - 2] {
            source.seek(SeekFrom::Start(offset as u64))?;
            source.write_all(b"content")?;
            expected[offset..offset + 7].copy_from_slice(b"content");
        }
        source.rewind()?;
        let mut target = tempfile::tempfile()?;
        assert_eq!(copy_image(source, &mut target)?, SIZE as u64);
        assert_eq!(target.stream_position()?, 0);
        let mut contents = Vec::new();
        target.read_to_end(&mut contents)?;
        ensure!(contents == expected);
        Ok(())
    }

    #[test]
    fn writes_only_publish_successful_edits_of_fixed_size() -> Result<()> {
        let root = tempfile::tempdir()?;
        let d = fixture(root.path(), "n66")?;
        let file = d.path.join("nand.img");
        let mut before = vec![0; (3 << 20) + 27];
        before[1 << 20] = 13;
        fs::write(&file, &before)?;
        let mut guard = d.offline()?;
        assert!(guard.edit_image("../device.json", |_| Ok(())).is_err());
        assert!(
            guard
                .edit_image("nand.img", |tmp| -> Result<()> {
                    tmp.write_all(b"X")?;
                    anyhow::bail!("test failure")
                })
                .is_err()
        );
        assert!(
            guard
                .edit_image("nand.img", |tmp| Ok(tmp.set_len(1)?))
                .is_err()
        );
        assert_eq!(fs::read(&file)?, before);
        guard.edit_image("nand.img", |tmp| {
            tmp.write_all(b"A")?;
            Ok(())
        })?;
        before[0] = b'A';
        assert_eq!(fs::read(file)?, before);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn image_symlinks_are_rejected() -> Result<()> {
        let root = tempfile::tempdir()?;
        let d = fixture(root.path(), "n66")?;
        let outside = root.path().join("outside.bin");
        fs::write(&outside, b"data")?;
        std::os::unix::fs::symlink(&outside, d.path.join("nand.img"))?;
        assert!(d.offline()?.edit_image("nand.img", |_| Ok(())).is_err());
        assert_eq!(fs::read(outside)?, b"data");
        Ok(())
    }
}
