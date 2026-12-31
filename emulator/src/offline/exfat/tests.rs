use super::*;
use crate::{offline::live, provision::emmc::format};
use tempfile::NamedTempFile;

fn fixture() -> Result<(NamedTempFile, Partition)> {
    let mut file = tempfile::NamedTempFile::new()?;
    let part = Partition {
        start: 0,
        bytes: 16 << 20,
    };
    file.as_file_mut().set_len(part.bytes)?;
    let files = BTreeMap::from([
        ("app/config", b"factory".to_vec()),
        ("other", b"keep".to_vec()),
    ]);
    format(file.as_file_mut(), part.start, part.bytes, &files)?;
    Ok((file, part))
}

fn exercise(file: &mut File, part: &Partition) -> Result<()> {
    let open = |f: &mut File| Volume::open(f, part);
    let mut fs = open(file)?;
    assert_eq!(fs.read(file, "/APP/config", 7)?, b"factory");
    assert!(fs.read(file, "/app/config", 6).is_err());
    let large: Vec<_> = (0..fs.cluster * 3 + 19).map(|i| i as u8).collect();
    for edit in [
        Edit::Mkdir("/目录"),
        Edit::Put {
            path: "/目录/abc",
            data: b"x",
            replace: false,
        },
        Edit::Put {
            path: "/目录/keep",
            data: b"keep",
            replace: false,
        },
        Edit::Remove("/目录/abc"),
        Edit::Put {
            path: "/目录/ABCDEFGHIJKLMNO长名称-🌍",
            data: &large,
            replace: false,
        },
        Edit::Put {
            path: "/目录/empty",
            data: &[],
            replace: false,
        },
        Edit::Rename {
            from: "/app/config",
            to: "/目录/config",
        },
        Edit::Remove("/App"),
    ] {
        fs.apply(file, edit)?;
    }
    fs.save(file)?;
    let mut fs = open(file)?;
    let id = fs.directory("/目录")?;
    let chain = &fs.dirs[&id].items[1].chain;
    assert!(chain.windows(2).any(|pair| pair[1] != pair[0] + 1));
    assert_eq!(fs.list("/")?.len(), 2);
    assert_eq!(fs.list("/目录")?.len(), 4);
    assert_eq!(
        fs.read(file, "/目录/abcdefghijklmno长名称-🌍", large.len())?,
        large
    );
    assert_eq!(fs.read(file, "/目录/config", 7)?, b"factory");
    assert!(fs.read(file, "/目录/empty", 0)?.is_empty());
    for edit in [
        Edit::Mkdir("/目录"),
        Edit::Mkdir("/bad:name"),
        Edit::Mkdir("/../escape"),
        Edit::Rename {
            from: "/目录",
            to: "/目录/moved",
        },
        Edit::Rename {
            from: "/other",
            to: "/目录/CONFIG",
        },
        Edit::Put {
            path: "/OTHER",
            data: b"x",
            replace: false,
        },
        Edit::Remove("/目录"),
    ] {
        assert!(open(file)?.apply(file, edit).is_err());
    }
    for edit in [
        Edit::Put {
            path: "/目录/CONFIG",
            data: b"now",
            replace: true,
        },
        Edit::Rename {
            from: "/目录/config",
            to: "/目录/Config",
        },
        Edit::Rename {
            from: "/目录",
            to: "/Moved",
        },
        Edit::Remove("/moved/keep"),
    ] {
        fs.apply(file, edit)?;
    }
    for n in 0..400 {
        fs.apply(
            file,
            Edit::Put {
                path: &format!("/moved/test{n}"),
                data: b"",
                replace: false,
            },
        )?;
        fs.apply(
            file,
            Edit::Put {
                path: &format!("/test{n}"),
                data: b"",
                replace: false,
            },
        )?;
    }
    fs.save(file)?;
    let fs = open(file)?;
    assert!(fs.dirs[&fs.root].chain.len() > 1);
    assert!(fs.dirs[&fs.directory("/moved")?].chain.len() > 1);
    assert_eq!(fs.read(file, "/moved/config", 7)?, b"now");
    assert_eq!(fs.read(file, "/other", 4)?, b"keep");
    assert!(fs.list("/moved")?.iter().any(|e| e.name == "Config"));
    Ok(())
}

#[test]
fn contiguous_fragmented_unicode_replacement_and_directory_growth() -> Result<()> {
    let (mut tmp, part) = fixture()?;
    exercise(tmp.as_file_mut(), &part)
}

#[test]
#[ignore = "requires exfatprogs in PATH"]
fn independent_fsck_on_edited_volume() -> Result<()> {
    let (mut tmp, part) = fixture()?;
    exercise(tmp.as_file_mut(), &part)?;
    tmp.as_file_mut().sync_all()?;
    let status = std::process::Command::new("fsck.exfat")
        .arg("-n")
        .arg(tmp.path())
        .status()?;
    ensure!(status.success(), "fsck.exfat 检查失败 {status}");
    Ok(())
}

#[test]
fn reject_corrupt_boot_fat_bitmap_and_directory_before_edit() -> Result<()> {
    let (mut tmp, part) = fixture()?;
    let file = tmp.as_file_mut();
    let fs = Volume::open(file, &part)?;
    for (offset, bad) in [
        (106, 2),
        (BOOT as u64 + 120, 1),
        (fs.fat_offset + 4 * u64::from(fs.root), fs.root as u8),
        (fs.heap, 0),
        (fs.heap + fs.cluster as u64, 0),
        (fs.offset(fs.root) + 66, 0),
    ] {
        let mut previous = [0];
        read_at(file, offset, &mut previous)?;
        let bad = if bad == previous[0] { bad ^ 0xa5 } else { bad };
        write_at(file, offset, &[bad])?;
        ensure!(Volume::open(file, &part).is_err(), "未检测出损坏 {offset}");
        write_at(file, offset, &previous)?;
    }
    ensure!(Volume::open(file, &part).is_ok());
    Ok(())
}

#[tokio::test]
#[ignore = "needs q63@4.101.020, worker, QEMU and Guest Tools"]
async fn q63_guest_and_offline_exfat_round_trip() -> Result<()> {
    live::file_round_trip("q63", "4.101.020").await
}

#[tokio::test]
#[ignore = "needs o65m@3.110.078, worker, QEMU and Guest Tools"]
async fn o65m_guest_and_offline_exfat_round_trip() -> Result<()> {
    live::file_round_trip("o65m", "3.110.078").await
}

#[tokio::test]
#[ignore = "needs o62m@3.1.115, worker, QEMU and Guest Tools"]
async fn o62m_guest_and_offline_exfat_round_trip() -> Result<()> {
    live::file_round_trip("o62m", "3.1.115").await
}

#[test]
fn refuse_cross_links_even_with_consistent_record_checksums() -> Result<()> {
    let (mut tmp, part) = fixture()?;
    let file = tmp.as_file_mut();
    let fs = Volume::open(file, &part)?;
    // Root contains bitmap, upper-case table, app (directory), other (file).
    let offset = fs.offset(fs.root) + 64;
    let mut sets = [0; 192];
    read_at(file, offset, &mut sets)?;
    let (dir, file_set) = sets.split_at_mut(96);
    file_set[52..56].copy_from_slice(&dir[52..56]);
    let checksum = file_set[..2]
        .iter()
        .chain(&file_set[4..])
        .fold(0u16, |v, &b| v.rotate_right(1).wrapping_add(u16::from(b)));
    file_set[2..4].copy_from_slice(&checksum.to_le_bytes());
    write_at(file, offset, &sets)?;
    let error = Volume::open(file, &part)
        .err()
        .context("交叉簇错误未识别")?;
    ensure!(error.to_string().contains("交叉引用"));
    Ok(())
}

#[test]
#[ignore = "requires mkfs.exfat and fsck.exfat in PATH"]
fn independent_exfatprogs_format_and_check() -> Result<()> {
    use std::process::Command;

    for cluster in [4096, 32768] {
        let mut tmp = NamedTempFile::new()?;
        let part = Partition {
            start: 0,
            bytes: 64 << 20,
        };
        tmp.as_file_mut().set_len(part.bytes)?;
        let status = Command::new("mkfs.exfat")
            .arg("-c")
            .arg(cluster.to_string())
            .args(["-L", "OFFLINE"])
            .arg(tmp.path())
            .status()?;
        ensure!(status.success(), "mkfs.exfat 失败 {status}");
        let file = tmp.as_file_mut();
        let mut volume = Volume::open(file, &part)?;
        assert_eq!(volume.cluster, cluster);
        for edit in [
            Edit::Mkdir("/app"),
            Edit::Put {
                path: "/app/config",
                data: b"factory",
                replace: false,
            },
            Edit::Put {
                path: "/other",
                data: b"keep",
                replace: false,
            },
        ] {
            volume.apply(file, edit)?;
        }
        volume.save(file)?;
        exercise(file, &part)?;
        file.sync_all()?;
        let status = Command::new("fsck.exfat")
            .arg("-n")
            .arg(tmp.path())
            .status()?;
        ensure!(status.success(), "fsck.exfat 检查失败 {status}");
    }
    Ok(())
}
