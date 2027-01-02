use super::*;
use crate::Model;
use tempfile::tempdir;

#[test]
fn inventory_is_read_only_and_counts_shared_downloads_once() -> Result<()> {
    let home = tempdir()?;
    let directory = home.path().join("absent");
    let empty = inventory(&directory)?;
    assert_eq!(empty.cached_bytes, 0);
    assert!(
        empty
            .files
            .values()
            .all(|file| file.state == State::Missing)
    );
    assert!(!directory.exists());

    let (&name, entry) = empty
        .files
        .iter()
        .find(|(_, e)| e.versions.len() > 1)
        .unwrap();
    let expected = entry.download_bytes;
    fs::create_dir(&directory)?;
    fs::File::create(directory.join(name))?.set_len(expected)?;
    let another = empty.files.keys().find(|&&n| n != name).unwrap();
    fs::write(directory.join(another), b"bad")?;
    fs::write(directory.join("unrelated.bin"), b"not in the catalog")?;
    let items = inventory(&directory)?;
    let item = &items.files[name];
    assert_eq!(items.cached_bytes, expected + 3);
    assert_eq!(item.state, State::Present);
    assert!(!item.managed);
    assert_eq!(item.cached_bytes, expected);
    assert_eq!(item.download_bytes, expected);
    assert_eq!(items.files[another].state, State::WrongSize);
    assert_eq!(items.files[another].cached_bytes, 3);
    assert!(!items.files.contains_key("unrelated.bin"));
    assert_eq!(
        items
            .files
            .values()
            .map(|e| e.versions.len())
            .sum::<usize>(),
        crate::model::registered()
            .flat_map(|m| m.versions)
            .filter(|fw| !fw.local_only)
            .count()
    );
    for selection in &item.versions {
        let s = Model::select(selection.board, Some(selection.version))?;
        assert_eq!(s.firmware.filename(), name);
    }
    Ok(())
}

#[test]
fn non_files_are_not_downloads() -> Result<()> {
    let home = tempdir()?;
    assert_eq!(inspect(home.path(), 0)?, (State::NotRegular, 0));
    #[cfg(unix)]
    {
        let link = home.path().join("link");
        let source = home.path().join("source");
        fs::write(&source, b"1234")?;
        std::os::unix::fs::symlink(&source, &link)?;
        assert_eq!(inspect(&link, 4)?, (State::NotRegular, 0));
    }
    Ok(())
}

#[test]
#[ignore = "read-only inventory of the selected VELALAB_HOME"]
fn inspect_firmware_cache() -> Result<()> {
    let cache = inventory(&velalab_paths::firmware_cache()?)?;
    let mut present = 0;
    for (name, entry) in &cache.files {
        present += usize::from(entry.state == State::Present);
        let versions = entry
            .versions
            .iter()
            .map(|v| format!("{}@{}", v.board, v.version))
            .collect::<Vec<_>>();
        println!(
            "{name} {:?} {}/{} managed={} {versions:?}",
            entry.state, entry.cached_bytes, entry.download_bytes, entry.managed
        );
    }
    println!(
        "{present}/{} files, {} bytes",
        cache.files.len(),
        cache.cached_bytes
    );
    Ok(())
}

/// The test leaves its own instances for an optional cold boot. It must
/// never exercise cleanup against an existing workspace or a shared cache.
#[tokio::test]
#[ignore = "downloads a stock OTA, requires an explicitly empty VELALAB_HOME"]
async fn cold_cache_and_local_source() -> Result<()> {
    use super::managed::{Cleanup, remove};
    use crate::{ConfigUpdate, Host};
    use anyhow::ensure;
    let home = velalab_paths::home()?;
    ensure!(
        std::env::var_os("VELALAB_HOME").is_some() && fs::read_dir(&home)?.next().is_none(),
        "请显式设置全新的空 VELALAB_HOME"
    );
    let host = Host::at_root(&std::env::current_dir()?)?;
    let cache = velalab_paths::firmware_cache()?;
    let fw = Model::select("n66", Some("3.1.32"))?.firmware;
    let path = cache.join(fw.filename());
    let local = home.join("my-firmware.bin");
    let first = host
        .create(
            "n66",
            Some(fw.version),
            "cache-auto",
            None,
            ConfigUpdate::default(),
        )
        .await?;
    let items = inventory(&cache)?;
    assert_eq!(items.cached_bytes, fw.bytes);
    assert!(items.files[fw.filename()].managed);
    fs::copy(&path, &local)?;
    let second = host
        .create(
            "n66",
            Some(fw.version),
            "cache-local",
            Some(&local),
            ConfigUpdate::default(),
        )
        .await?;
    assert_eq!(
        remove(&cache, fw)?,
        Cleanup::Removed {
            bytes: fw.bytes,
            marker_error: None
        }
    );
    assert_eq!(inventory(&cache)?.cached_bytes, 0);
    assert!(local.is_file());
    for (name, original) in [("cache-auto", first), ("cache-local", second)] {
        let device = host.device(name)?;
        assert_eq!(device.identity().mac, original.mac);
        assert!(device.path.join("nand.img").is_file());
    }
    eprintln!(
        "{} bytes removed, both instances and {} retained",
        fw.bytes,
        local.display()
    );
    Ok(())
}
