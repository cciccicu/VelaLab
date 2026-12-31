use super::*;
use crate::{offline::live, provision::put};

fn set(raw: &mut [u8], pos: usize, val: usize) {
    put(raw, pos, &(val as u32).to_be_bytes());
}

fn checksum(block: &mut [u8]) {
    set(block, 12, 0);
    let sum = catalog::sum(block);
    set(block, 12, sum.wrapping_neg() as usize);
}

fn fixture() -> Vec<u8> {
    let mut data = vec![0; 96];
    put(&mut data, 0, b"-rom1fs-");
    set(&mut data, 8, 96);
    put(&mut data, 16, b"test");
    set(&mut data, 32, 64 | 1);
    set(&mut data, 36, 32);
    put(&mut data, 48, b".");
    checksum(&mut data[32..64]);
    set(&mut data, 68, 32);
    put(&mut data, 80, b"..");
    checksum(&mut data[64..]);
    checksum(&mut data);
    data
}

// Construct a complete alternative ROMFS containing one inert text file.
// No executable or signed bundle is edited.
fn with_marker(raw: &[u8]) -> Result<Vec<u8>> {
    let mut out = raw.to_vec();
    let mut pos = Catalog::parse(&out)?.root;
    while word(&out, pos) & !15 != 0 {
        pos = word(&out, pos) & !15;
    }
    let name = memchr::memchr(0, &out[pos + 16..]).unwrap();
    let end = pos + 16 + (name + 1).next_multiple_of(16);
    let flags = word(&out, pos) & 15;
    let tail = out.len().next_multiple_of(512) + 480;
    set(&mut out, pos, tail | flags);
    checksum(&mut out[pos..end]);
    out.resize(tail + 48, 0);
    set(&mut out, tail, 2);
    set(&mut out, tail + 8, 7);
    put(&mut out, tail + 16, b"velalab.txt");
    put(&mut out, tail + 32, b"offline");
    checksum(&mut out[tail..tail + 32]);
    let size = out.len();
    set(&mut out, 8, size);
    checksum(&mut out[..size.min(512)]);
    Ok(out)
}

#[test]
fn header_only_store_is_scoped_to_the_s5_partition() -> Result<()> {
    let s5 = crate::Model::select("p62", None)?.model.storage;
    let mut raw = vec![0; 1024];
    put(&mut raw, 0, b"-rom1fs-");
    set(&mut raw, 8, 32);
    put(&mut raw, 16, b"store");
    checksum(&mut raw[..32]);
    assert_eq!(load(std::io::Cursor::new(&raw), 0, 1024)?, raw);
    assert!(load(std::io::Cursor::new(&raw), 0, 1023).is_err());
    for bytes in [&raw[..32], &raw] {
        let archive = catalog(s5, "store", bytes)?;
        assert_eq!(archive.label, "store");
        assert!(archive.list("/")?.is_empty());
        assert!(archive.file("/missing", 0).is_err());
        assert!(catalog(s5, "system", bytes).is_err());
        for other in ["o62", "o65m", "n66"] {
            let storage = crate::Model::select(other, None)?.model.storage;
            assert!(catalog(storage, "store", bytes).is_err());
        }
        assert!(Catalog::parse(bytes).is_err());
    }
    for len in [8, 31, 33, 1023] {
        assert!(catalog(s5, "store", &raw[..len]).is_err());
    }
    for offset in [0, 12, 18, 31, 32, 1023] {
        let mut bad = raw.clone();
        bad[offset] ^= 1;
        if offset != 12 {
            checksum(&mut bad[..32]);
        }
        assert!(catalog(s5, "store", &bad).is_err());
    }
    let mut full = fixture();
    put(&mut full, 16, b"store");
    checksum(&mut full);
    assert_eq!(catalog(s5, "store", &full)?.label, "store");
    Ok(())
}

#[test]
fn aligned_inode_graph_and_checksum_boundaries() -> Result<()> {
    let bytes = with_marker(&fixture())?;
    let catalog = Catalog::parse(&bytes)?;
    assert_eq!(catalog.label, "test");
    assert_eq!(catalog.list("/")?.len(), 1);
    assert_eq!(&bytes[catalog.file("/velalab.txt", 7)?], b"offline");
    for invalid in ["velalab.txt", "/../velalab.txt", "/missing"] {
        assert!(catalog.file(invalid, 10).is_err());
    }
    assert!(catalog.file("/velalab.txt", 6).is_err());
    let mut bad = bytes.clone();
    let tail = bad.len() - 48;
    bad[tail + 12] ^= 1;
    assert!(Catalog::parse(&bad).is_err());
    for next in [32, 65, 0x10000] {
        bad.clone_from(&bytes);
        set(&mut bad, 64, next);
        checksum(&mut bad[64..96]);
        checksum(&mut bad[..512]);
        assert!(Catalog::parse(&bad).is_err());
    }
    bad.clone_from(&bytes);
    bad.push(0x17);
    assert!(Catalog::parse(&bad).is_err());
    Ok(())
}

#[test]
fn nand_replacement_respects_partition_spares_and_tail() -> Result<()> {
    let mut file = tempfile::tempfile()?;
    let pages = 64..192;
    let before = vec![0xff; 256 * STRIDE];
    write_at(&mut file, 0, &before)?;
    write_at(&mut file, (64 * STRIDE - 1) as u64, &[17])?;
    write_at(&mut file, (192 * STRIDE) as u64, &[37])?;
    let image = vec![0x41; 75 * PAGE + 13];
    write_nand(&mut file, pages.clone(), &image)?;
    let mut after = vec![0; before.len()];
    read_at(&mut file, 0, &mut after)?;
    assert_eq!(after[64 * STRIDE - 1], 17);
    assert_eq!(after[192 * STRIDE], 37);
    let mut expected = image.chunks(PAGE);
    for page in after[64 * STRIDE..192 * STRIDE].chunks_exact(STRIDE) {
        let payload = expected.next().unwrap_or_default();
        assert_eq!(&page[..payload.len()], payload);
        assert!(page[payload.len()..].iter().all(|&b| b == 0xff));
    }
    write_at(&mut file, (64 * STRIDE + PAGE) as u64, &[1])?;
    assert!(write_nand(&mut file, pages, &image).is_err());
    Ok(())
}

#[test]
#[ignore = "requires genromfs in PATH"]
fn independent_sector_aligned_romfs_with_links() -> Result<()> {
    use std::{fs, process::Command};

    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    let folder = source.join("资源");
    fs::create_dir_all(&folder)?;
    let data = vec![0x44; 3139];
    let original = folder.join("program.bin");
    fs::write(&original, &data)?;
    fs::hard_link(&original, folder.join("alias"))?;
    fs::write(source.join("note.txt"), b"hello")?;
    let image = root.path().join("rom.bin");
    ensure!(
        Command::new("genromfs")
            .args(["-V", "lab", "-a", "512", "-d"])
            .arg(&source)
            .arg("-f")
            .arg(&image)
            .status()?
            .success()
    );
    let raw = fs::read(image)?;
    let catalog = Catalog::parse(&raw)?;
    assert_eq!(catalog.label, "lab");
    assert_eq!(&raw[catalog.file("/note.txt", 5)?], b"hello");
    let entries = catalog.list("/资源")?;
    assert_eq!(entries.len(), 2);
    let mut regular = 0;
    for entry in entries {
        let path = format!("/资源/{}", entry.name);
        match entry.kind {
            Kind::File => {
                let payload = catalog.file(&path, data.len())?;
                assert!(payload.start.is_multiple_of(512));
                assert_eq!(&raw[payload], &data);
                regular += 1;
            }
            Kind::Link => assert!(catalog.file(&path, data.len()).is_err()),
            _ => anyhow::bail!("genromfs 输出了未预期的条目类型"),
        }
    }
    assert_eq!(regular, 1);
    Ok(())
}

#[test]
#[ignore = "needs the cached q65@4.100.121 full OTA"]
fn cached_audio_round_trip_respects_the_real_partition() -> Result<()> {
    use crate::provision::read_entry;

    let ota =
        velalab_paths::firmware_cache()?.join("miwear.watch.q65_v4.100.121_full_bb1b593b.bin");
    let mut zip = zip::ZipArchive::new(File::open(ota)?)?;
    let ap = read_entry(&mut zip, "vela_ap.bin", 64 << 20)?;
    let layout = nand::layout(&ap, Storage::Resource { pages: 120320 })?;
    let pages = layout.audio.context("q65 缺少 audio_img")?;
    let capacity = (pages.len() * PAGE) as u64;
    let raw = read_entry(&mut zip, "vela_audio_img.bin", capacity)?;
    let original = Catalog::parse(&raw)?;
    ensure!(original.label == "audio_img");
    let program = original.file("/vela_audio.bin", LIMIT)?;
    ensure!(program.start == 512 && program.len() == 2_254_420);
    // Exercise only the audio partition of a disposable sparse NAND.
    let changed = with_marker(&raw[..word(&raw, 8)])?;
    let mut flash = tempfile::tempfile()?;
    let before = u64::from(pages.start) * STRIDE as u64;
    let end = u64::from(pages.end) * STRIDE as u64;
    write_at(&mut flash, before - 1, &[23])?;
    write_at(&mut flash, before, &vec![0xff; pages.len() * STRIDE])?;
    write_at(&mut flash, end, &[41])?;
    write_nand(&mut flash, pages.clone(), &changed)?;
    let mut buf = [0];
    for (offset, expected) in [(before - 1, 23), (end, 41)] {
        read_at(&mut flash, offset, &mut buf)?;
        assert_eq!(buf[0], expected);
    }
    let data = load(
        NandData::new(flash, pages.end)?,
        u64::from(pages.start) * PAGE as u64,
        capacity,
    )?;
    let catalog = Catalog::parse(&data)?;
    let archive = Archive { data, catalog };
    assert_eq!(archive.read("/velalab.txt", 7)?, b"offline");
    ensure!(archive.read("/vela_audio.bin", LIMIT)? == &raw[program]);
    Ok(())
}

async fn round_trip(board: &str, version: &str, volume: &str, mount: &str) -> Result<()> {
    let lab = live::Lab::guest_only(board, version).await?;
    let original = {
        let mut gate = lab.device.offline()?;
        let original = gate.romfs(volume)?;
        let before = original.list("/")?.len();
        let changed = with_marker(original.image())?;
        ensure!(gate.replace_romfs(volume, &fixture()).is_err());
        gate.replace_romfs(volume, &changed)?;
        let written = gate.romfs(volume)?;
        ensure!(
            written.list("/")?.len() == before + 1
                && written.read("/velalab.txt", 7)? == b"offline"
        );
        original
    };
    let path = format!("{mount}/velalab.txt");
    live::online(&lab.device, async |s| {
        live::check(&s, &path, b"offline").await
    })
    .await?;
    {
        let mut gate = lab.device.offline()?;
        gate.replace_romfs(volume, original.image())?;
        ensure!(gate.romfs(volume)?.image() == original.image());
    }
    live::online(&lab.device, async |s| live::absent(&s, &path).await).await?;
    lab.finish()
}

#[tokio::test]
#[ignore = "needs q66@4.100.179, worker, QEMU and Guest Tools"]
async fn q66_nand_romfs_round_trip() -> Result<()> {
    round_trip("q66", "4.100.179", "resource", "/resource").await
}

#[tokio::test]
#[ignore = "needs n66@3.1.32, worker, QEMU and Guest Tools"]
async fn n66_nested_romfs_round_trip() -> Result<()> {
    round_trip("n66", "3.1.32", "misc", "/resource/misc").await
}

#[tokio::test]
#[ignore = "needs q63@4.101.020, worker, QEMU and Guest Tools"]
async fn q63_gpt_romfs_round_trip() -> Result<()> {
    round_trip("q63", "4.101.020", "quickapp", "/quickapp").await
}

#[tokio::test]
#[ignore = "needs o65m@3.110.078, worker, QEMU and Guest Tools"]
async fn o65m_vendor_romfs_round_trip() -> Result<()> {
    round_trip("o65m", "3.110.078", "vendor", "/vendor").await
}

// Keep the verified source handle locked until its ZIP entry has been read.
fn verified_volume(fw: &crate::Firmware, name: &str, limit: u64) -> Result<Vec<u8>> {
    let ota = velalab_paths::firmware_cache()?.join(fw.filename());
    let source = crate::firmware::cache::managed::verified_file(&ota, fw)?;
    crate::provision::read_entry(&mut zip::ZipArchive::new(source)?, name, limit)
}

mod nand_volumes;
mod xring;

#[test]
#[ignore = "needs the p62 3.102.035 and 4.103.055 full OTAs"]
fn cached_s5_store_formats_round_trip() -> Result<()> {
    use crate::{Model, offline::tests::fixture as device, provision::emmc::write_gpt};
    let volume = |version: &str| {
        let fw = Model::select("p62", Some(version))?.firmware;
        verified_volume(fw, "vela_store.bin", 1024)
    };
    let short = volume("3.102.035")?;
    let full = volume("4.103.055")?;
    ensure!(
        short.len() == 1024 && full.len() == 1024 && word(&short, 8) == 32 && word(&full, 8) == 96
    );
    let root = tempfile::tempdir_in(velalab_paths::home()?)?;
    let d = device(root.path(), "p62")?;
    let Storage::Emmc { gib, .. } = d.model.storage else {
        anyhow::bail!("expected eMMC")
    };
    write_gpt(&d.path, gib, 0, |disk, add| {
        write_at(disk, add("store", 1024)?, &short)?;
        write_at(disk, add("next", 1024)?, b"sentinel")
    })?;
    let mut gate = d.offline()?;
    ensure!(gate.romfs("store")?.image() == &short[..32]);
    let mut malformed = short.clone();
    malformed[1023] = 1;
    assert!(gate.replace_romfs("store", &malformed).is_err());
    for (bytes, n) in [(&full[..], 96), (&short[..32], 32), (&short[..], 32)] {
        gate.replace_romfs("store", bytes)?;
        let saved = gate.romfs("store")?;
        ensure!(saved.image() == &bytes[..n]);
        ensure!(saved.list("/")?.is_empty());
        let mut disk = regular(&d.path.join("emmc.img"))?;
        let mut after = [0; 8];
        read_at(&mut disk, gate.partition("next")?.start, &mut after)?;
        ensure!(&after == b"sentinel");
        eprintln!(
            "store: {} -> {} logical bytes, adjacent GPT intact",
            bytes.len(),
            n
        );
    }
    Ok(())
}
