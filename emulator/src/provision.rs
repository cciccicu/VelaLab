//! Publish a fully provisioned instance by renaming its private staging directory.
pub(super) mod emmc;
#[cfg(test)]
pub(crate) mod fixtures;
mod index;
pub(super) mod manifest;
pub(crate) mod nand;
pub(crate) mod nor;

use crate::{
    CreateProgress, InstanceIdentity, Storage, StoredInstance, development::Binding,
    model::Selection,
};
use anyhow::{Context, Result, bail, ensure};
use memchr::memmem::{find, find_iter};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Seek},
    path::Path,
};
use zip::ZipArchive;

const AP: &str = "vela_ap.bin";
const MAX_IMAGE: u64 = 64 << 20;
// Indexed OTAs target 512 MiB NAND. Bound both the container and its
// expanded files before allocating, not just when writing YAFFS pages.
const MAX_NAND: u64 = 512 << 20;

pub(super) fn prepare(dest: &Path) -> Result<tempfile::TempDir> {
    if dest.try_exists()? {
        return Err(crate::InstanceError::AlreadyExists)
            .with_context(|| dest.display().to_string());
    }
    let root = dest.parent().context("缺少实例目录")?;
    crate::writing(root, "创建实例目录", fs::create_dir_all(root))?;
    let mut builder = tempfile::Builder::new();
    // Protect writable flash and future HCI state, even under a permissive umask.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    crate::writing(
        root,
        "在该目录创建实例",
        builder.prefix(".creating-").tempdir_in(root),
    )
}

pub(super) fn publish(tmp: tempfile::TempDir, dest: &Path) -> Result<()> {
    // Publishing must not replace another creator's directory, even if
    // that creator appeared while we were populating the image.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        crate::writing(
            dest,
            "保存实例",
            renameat_with(CWD, tmp.path(), CWD, dest, RenameFlags::NOREPLACE).map_err(Into::into),
        )?;
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    crate::writing(
        dest,
        &format!("保存实例（源 {}）", tmp.path().display()),
        fs::rename(tmp.path(), dest),
    )?;
    Ok(())
}

pub(crate) fn put(data: &mut [u8], pos: usize, bytes: &[u8]) {
    data[pos..pos + bytes.len()].copy_from_slice(bytes);
}

pub(crate) fn words(data: &mut [u8], pos: usize, values: &[u32]) {
    for (i, n) in values.iter().enumerate() {
        put(data, pos + i * 4, &n.to_le_bytes());
    }
}

fn initial_data(selected: Selection, binding: &Binding) -> Result<BTreeMap<&'static str, Vec<u8>>> {
    let mut files = match selected.model.storage {
        // BES eMMC watches keep pairing properties in factory NOR.
        Storage::Emmc { .. } | Storage::DualNorEmmc { .. } => BTreeMap::new(),
        // No cellular processor is emulated on XRING.
        Storage::XringEmmc { .. } => {
            binding.data_files_with(&[("persist.autorun.modemservice", "0")])?
        }
        Storage::Yaffs { .. } | Storage::IndexedYaffs { .. } | Storage::Resource { .. } => {
            binding.data_files()?
        }
    };
    // The stock scanner imports bundled RPKs on a firmware version change.
    // Seed only the version on a fresh volume. The guest owns the app database.
    files.insert(
        selected.firmware.layout.quick_app_config,
        serde_json::to_vec(&serde_json::json!({"fw.version": selected.firmware.version}))?,
    );
    Ok(files)
}

// Both import and offline checks must reject the same malformed containers.
enum Source {
    Indexed(Vec<u8>),
    Archive(ZipArchive<File>),
}

impl Source {
    fn read(mut file: File) -> Result<Self> {
        let mut magic = [0u8; 4];
        file.read_exact(&mut magic).context("OTA 文件不完整")?;
        file.rewind()?;
        match &magic {
            b"\x60ZZ~" => Ok(Self::Indexed(index::read(file)?)),
            b"PK\x03\x04" => Ok(Self::Archive(ZipArchive::new(file)?)),
            _ => bail!("不支持的 OTA 格式，请使用与预设匹配的原厂全量固件"),
        }
    }
}

pub(super) fn from_ota(
    dir: &Path,
    source: &Path,
    selected: Selection,
    report: &mut dyn FnMut(CreateProgress),
) -> Result<StoredInstance> {
    let binding = Binding::generate()?;
    let file = File::open(source).with_context(|| source.display().to_string())?;
    let firmware = source.to_string_lossy().into_owned();
    let config = match Source::read(file)? {
        Source::Indexed(raw) => indexed(dir, &raw, firmware, &binding, selected, report)?,
        Source::Archive(zip) => archive(dir, zip, firmware, &binding, selected, report)?,
    };
    report(CreateProgress::Configuring);
    binding.write_companion(dir).context("创建虚拟伴侣")?;
    Ok(StoredInstance::new(config))
}

// Some indexed BES releases leave ro.build.version empty in the startup
// volume. Their AP image has a fixed header before the product strings.
fn indexed_ap_version(ap: &[u8]) -> Result<&str> {
    let header = ap.get(0x800..0x850).context("AP 版本头不完整")?;
    ensure!(
        word(header, 0) == 0xdead_dead && word(header, 8) == ap.len(),
        "AP 版本头标记或镜像长度不符"
    );
    let field = &header[16..];
    let version = text(field)?;
    ensure!(
        !version.is_empty()
            && version.len() < field.len()
            && field[version.len()..].iter().all(|&b| b == 0),
        "AP 版本字段为空或填充无效"
    );
    Ok(version)
}

// The caller selects one board before import. A shared AP can contain several
// exact product tags, but it may never change the requested device or version.
fn validate_ap(ap: &[u8], index_version: Option<&str>, selected: Selection) -> Result<()> {
    let model = selected.model;
    let prefix = b"ro.build.version=";
    let version = if let Some(pos) = find(ap, prefix) {
        let value = ap[pos + prefix.len()..]
            .split(|b| matches!(b, 0 | b'\n' | b'\r'))
            .next()
            .unwrap();
        if value.is_empty() && index_version.is_some() {
            indexed_ap_version(ap)?
        } else {
            std::str::from_utf8(value)?
        }
    } else {
        index_version.context("AP 缺少版本信息")?
    };
    if let Some(value) = index_version {
        ensure!(value == version, "AP 与 OTA 索引版本不一致");
    }
    ensure!(
        version == selected.firmware.version,
        "{} 需要固件 {}，实际为 {version}",
        model.board,
        selected.firmware.version
    );
    let product = model.product.as_bytes();
    ensure!(
        find_iter(ap, product).any(|start| {
            let before = start.checked_sub(1).map(|i| ap[i]).unwrap_or(0);
            let after = ap.get(start + product.len()).copied();
            matches!((before, after), (0, Some(0)) | (b'"', Some(b'"')))
        }),
        "固件未声明支持 {} ({})",
        model.board,
        model.product
    );
    if model.is_xring() {
        crate::xring::validate_ap(model, ap)?;
    } else {
        let chip = format!("\nCHIP={}\n", model.chip);
        ensure!(
            find(ap, chip.as_bytes()).is_some(),
            "AP 与 {} 平台不匹配",
            model.chip
        );
    }
    ensure!(
        model.indexed() == index_version.is_some(),
        "{} 的全量包格式不匹配",
        model.name
    );
    Ok(())
}

pub(crate) fn read_entry<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
    limit: u64,
) -> Result<Vec<u8>> {
    let entry = archive
        .by_name(name)
        .with_context(|| format!("全量固件缺少 {name}"))?;
    let size = entry.size();
    ensure!(size <= limit, "固件文件 {name} 超出容量 {limit} 字节");
    let mut bytes = Vec::with_capacity(size as usize);
    entry
        .take(size + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("读取固件文件 {name}"))?;
    ensure!(bytes.len() as u64 == size, "固件文件 {name} 长度不符");
    Ok(bytes)
}

/// Check every required member, including those not needed after provisioning.
/// The OTA installer is never executed. The media CPU boots from its own NOR
/// partition on the watch layout, separate from the AP and factory record.
fn install_auxiliary(
    dir: &Path,
    zip: &mut ZipArchive<File>,
    images: &manifest::Images,
    selected: Selection,
) -> Result<()> {
    for &name in selected.firmware.layout.required_images {
        match (selected.model.factory, name) {
            // Verified while streaming the actual image after the NAND has
            // been created. This volume is independent of the media NOR.
            (_, nand::AUDIO) if matches!(selected.model.storage, Storage::Resource { .. }) => {}
            (crate::model::Factory::WatchRecord, "vela_audio.bin") => {
                let audio = images.open(zip, name, nor::WATCH_AUDIO_SIZE)?;
                nor::watch_audio(dir, audio)?;
            }
            _ => images
                .open(zip, name, MAX_IMAGE)?
                .copy_to(&mut std::io::sink(), false)?,
        }
    }
    Ok(())
}

/// Read only the AP. Check every selection sharing the input using the same
/// validation as import, without creating a staging directory or identity.
#[cfg(test)]
pub(crate) fn validated_ap(file: File, targets: &[Selection]) -> Result<Vec<u8>> {
    let source = Source::read(file)?;
    let (ap, version) = match source {
        Source::Indexed(ref raw) => {
            let ota = index::Index::parse(raw)?;
            (ota.ap()?, Some(ota.version))
        }
        Source::Archive(mut zip) => (archive_ap(&mut zip)?, None),
    };
    for &selected in targets {
        validate_ap(&ap, version, selected).with_context(|| selected.model.board)?;
    }
    Ok(ap)
}

fn archive_ap(zip: &mut ZipArchive<File>) -> Result<Vec<u8>> {
    // zip 0.6 looks entries up in a name map, which collapses duplicates.
    ensure!(
        zip.file_names().count() == zip.len(),
        "OTA 压缩包包含同名文件"
    );
    read_entry(zip, AP, MAX_IMAGE)
}

fn archive(
    dir: &Path,
    mut zip: ZipArchive<File>,
    firmware: String,
    binding: &Binding,
    selected: Selection,
    report: &mut dyn FnMut(CreateProgress),
) -> Result<InstanceIdentity> {
    let ap = archive_ap(&mut zip)?;
    validate_ap(&ap, None, selected)?;
    let model = selected.model;
    report(CreateProgress::Image);
    let data = initial_data(selected, binding)?;
    if model.is_xring() {
        return crate::xring::import(dir, &mut zip, &ap, firmware, selected, &data, report);
    }
    fs::write(dir.join(AP), &ap)?;
    if let Storage::Yaffs { magic, .. } = model.storage {
        let layout = nand::layout(&ap, model.storage)?;
        let mut config = selected.config(firmware, nor::create(dir, model, binding, selected.firmware.version)?);
        let (count, used) = manifest::yaffs(
            &mut zip,
            magic,
            selected.firmware.version,
            &ap,
            dir,
            layout.system.end,
        )?;
        report(CreateProgress::WritingData);
        nand::data(dir, &data, layout.data)?;
        config.system_files = Some(count);
        config.system_pages = Some(used);
        return Ok(config);
    }
    let images = manifest::Images::load(&mut zip, &ap)?;
    // Factory records may describe a peripheral preloaded from vendor.
    if let Storage::DualNorEmmc { gib, .. } | Storage::Emmc { gib, .. } = model.storage {
        emmc::build(dir, &mut zip, &images, gib, selected, &data, report)?;
    }
    let mut config = selected.config(firmware, nor::create(dir, model, binding, selected.firmware.version)?);
    install_auxiliary(dir, &mut zip, &images, selected)?;
    for &name in model.firmware_files {
        if name != AP {
            images
                .open(&mut zip, name, MAX_IMAGE)?
                .copy_to(&mut File::create(dir.join(name))?, false)?;
        }
    }
    match model.storage {
        Storage::Resource { .. } => {
            let layout = nand::layout(&ap, model.storage)?;
            ensure!(
                layout.audio.is_some()
                    == selected
                        .firmware
                        .layout
                        .required_images
                        .contains(&nand::AUDIO),
                "AP 的 NAND 音频分区与全量包清单不符"
            );
            let pages = layout.system.end;
            let entry = images.open(&mut zip, "vela_resource.bin", u64::from(pages) * 2048)?;
            let used = nand::resource(dir, entry, pages)?;
            if let Some(audio) = layout.audio {
                let size = u64::from(audio.end - audio.start) * nand::PAGE as u64;
                nand::audio(dir, images.open(&mut zip, nand::AUDIO, size)?, audio)?;
            }
            if let Some(program) = selected.firmware.layout.gnss_program {
                crate::peripheral::resource_gnss(dir, used, program)?;
            }
            config.system_pages = Some(used);
            report(CreateProgress::WritingData);
            nand::data(dir, &data, layout.data)?;
        }
        Storage::DualNorEmmc {
            sensor, recovery, ..
        } => {
            nor::coprocessors(dir, &mut zip, &images, &ap, sensor, recovery)?;
        }
        Storage::Emmc { modem_nor, .. } => {
            if modem_nor {
                // Empty loader partition. The AP performs the download
                // from /vendor/modem at boot via UART1.
                fs::write(dir.join("modem-nor.img"), vec![0xff; 128 << 10])
                    .context("创建通信模块引导区")?;
            }
        }
        Storage::Yaffs { .. } | Storage::IndexedYaffs { .. } | Storage::XringEmmc { .. } => {
            unreachable!()
        }
    }
    Ok(config)
}

fn text(field: &[u8]) -> Result<&str> {
    Ok(std::str::from_utf8(
        field.split(|&v| v == 0).next().unwrap(),
    )?)
}

fn word(data: &[u8], i: usize) -> usize {
    u32::from_le_bytes(data[i..i + 4].try_into().unwrap()) as usize
}

fn indexed(
    dir: &Path,
    raw: &[u8],
    firmware: String,
    binding: &Binding,
    selected: Selection,
    report: &mut dyn FnMut(CreateProgress),
) -> Result<InstanceIdentity> {
    const SENSOR_PATH: &str = "/data/ota/sensorhub/vela_sensor.bin";
    const SENSOR: &str = "vela_sensor.bin";
    let ota = index::Index::parse(raw)?;
    let ap = ota.ap()?;
    validate_ap(&ap, Some(ota.version), selected)?;
    let model = selected.model;
    let Storage::IndexedYaffs { required, .. } = model.storage else {
        bail!("{} 不支持索引式 OTA", model.name)
    };
    report(CreateProgress::Image);
    let data = initial_data(selected, binding)?;
    let layout = nand::layout(&ap, model.storage)?;
    fs::write(dir.join(AP), ap)?;
    let mut system = BTreeMap::new();
    let mut remaining = MAX_NAND;
    // Indexed OTA files for peripheral controllers are staged separately
    // from /system in the package. The runtime drivers load them from
    // /system/tp and /system/nfc, including N67's WXN panel firmware.
    for path in ota.paths() {
        let name = path.strip_prefix("/system/").or_else(|| {
            path.strip_prefix("/data/ota/").filter(|name| {
                name.starts_with("tp/")
                    || name.starts_with("nfc/")
                    || *name == "sensorhub/vela_audio.bin"
            })
        });
        if let Some(name) = name {
            let bytes = ota.extract(path, remaining)?;
            remaining -= bytes.len() as u64;
            ensure!(system.insert(name, bytes).is_none(), "OTA 资源重复 {name}");
        }
    }
    if model.firmware_files.contains(&SENSOR) {
        fs::write(dir.join(SENSOR), ota.extract(SENSOR_PATH, MAX_IMAGE)?)?;
    }
    for &name in required {
        ensure!(
            system.contains_key(name),
            "{} 的全量 OTA 缺少 {name}",
            model.name
        );
    }
    if let Some(info) = system.get("version/version.ini") {
        let ini = std::str::from_utf8(info)?;
        let field = |name| -> Result<&str> {
            let mut fields = ini
                .lines()
                .filter_map(|s| s.split_once('='))
                .filter(|(k, _)| k.trim() == name);
            let (_, value) = fields
                .next()
                .with_context(|| format!("version.ini 缺少 {name}"))?;
            ensure!(fields.next().is_none(), "version.ini 字段重复 {name}");
            Ok(value.trim())
        };
        ensure!(
            field("version")? == ota.version
                && field("file_num")?.parse::<usize>()? == ota.paths().len(),
            "索引式 OTA 与 version.ini 的版本或文件数不符"
        );
    }
    report(CreateProgress::WritingData);
    let mut config = selected.config(firmware, nor::create(dir, model, binding, selected.firmware.version)?);
    config.system_pages = Some(nand::yaffs(dir, &system, layout.system.end)?);
    nand::data(dir, &data, layout.data)?;
    config.system_files = Some(system.len());
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn empty_indexed_build_property_requires_a_matching_ap_header() -> Result<()> {
        let selected = crate::Model::select("o65", Some("3.100.105"))?;
        let version = selected.firmware.version;
        let mut ap = vec![0; 0x850];
        ap.extend(
            format!(
                "\0{}\0\nCHIP={}\nro.build.version=\n",
                selected.model.product, selected.model.chip
            )
            .as_bytes(),
        );
        let len = ap.len() as u32;
        words(&mut ap, 0x800, &[0xdead_dead, 0, len, 0]);
        put(&mut ap, 0x810, version.as_bytes());
        validate_ap(&ap, Some(version), selected)?;
        assert!(validate_ap(&ap, None, selected).is_err());
        assert!(validate_ap(&ap, Some("3.100.038"), selected).is_err());
        assert!(indexed_ap_version(&ap[..0x840]).is_err());
        for pos in [0x800, 0x808, 0x810, 0x84f] {
            let mut bad = ap.clone();
            bad[pos] ^= 1;
            assert!(validate_ap(&bad, Some(version), selected).is_err());
        }
        // A differing, nonempty property must never fall through to the header.
        ap.pop();
        ap.extend_from_slice(b"3.100.038\n");
        let len = ap.len() as u32;
        words(&mut ap, 0x808, &[len]);
        assert!(validate_ap(&ap, Some(version), selected).is_err());
        Ok(())
    }

    #[test]
    fn product_must_match_selected_board_platform_and_container() -> Result<()> {
        use crate::{MODELS, Model};
        let mut boards = std::collections::BTreeSet::new();
        for m in MODELS {
            assert!(boards.insert(m.board));
            assert_eq!(
                m.machine().split(',').nth(1).unwrap(),
                format!("profile={}", m.board)
            );
            let mut versions = std::collections::BTreeSet::new();
            for firmware in m.versions {
                let v = firmware.version;
                assert!(versions.insert(v));
                let selected = Model::select(m.board, Some(v))?;
                let index = m.indexed().then_some(v);
                let ap = |sku: &str, chip: &str| {
                    if chip == "xring-t1" {
                        return format!(
                            "{sku}\0Marconi1\0ARMv8-M\0clk_m55_main\0ro.build.version={v}\n"
                        );
                    }
                    format!("{sku}\nCHIP={chip}\nro.build.version={v}\n")
                };
                for delimiter in ['\0', '"'] {
                    let sku = format!("{delimiter}{}{delimiter}", m.product);
                    validate_ap(ap(&sku, m.chip).as_bytes(), index, selected)?;
                    assert!(validate_ap(ap(&sku, "unknown").as_bytes(), index, selected).is_err());
                    let wrong = index.is_none().then_some(v);
                    assert!(validate_ap(ap(&sku, m.chip).as_bytes(), wrong, selected).is_err());
                    let longer = format!("{delimiter}{}ex{delimiter}", m.product);
                    assert!(validate_ap(ap(&longer, m.chip).as_bytes(), index, selected).is_err());
                }
            }
            assert_eq!(
                Model::select(m.board, None)?.firmware.version,
                m.versions[0].version
            );
        }
        let shared = b"\0miwear.watch.q66cn\0miwear.watch.q66nfc\0\nCHIP=best1503\nro.build.version=4.100.211\n";
        for board in ["q66", "q66nfc"] {
            validate_ap(shared, None, Model::select(board, Some("4.100.211"))?)?;
        }
        assert!(validate_ap(shared, None, Model::select("q66", None)?).is_err());
        assert!(Model::select("xmb11", None).is_err());
        Ok(())
    }

    #[test]
    fn duplicate_zip_names_cannot_publish_an_instance() -> Result<()> {
        let root = tempfile::tempdir()?;
        let ota = root.path().join("source.bin");
        let mut zip = zip::ZipWriter::new(File::create(&ota)?);
        for data in [b"first".as_slice(), b"second"] {
            zip.start_file(AP, zip::write::FileOptions::default())?;
            zip.write_all(data)?;
        }
        drop(zip.finish()?);
        let instances = root.path().join("instances");
        let dir = prepare(&instances.join("unit"))?;
        let err = from_ota(
            dir.path(),
            &ota,
            crate::Model::select("n67", None)?,
            &mut |_| {},
        )
        .err()
        .unwrap();
        drop(dir);
        assert!(err.to_string().contains("同名文件"));
        assert_eq!(fs::read_dir(instances)?.count(), 0);
        Ok(())
    }

    #[test]
    fn ignored_index_entries_must_still_have_disjoint_ranges() -> Result<()> {
        // The firmware stores 128-byte index entries after the inner
        // 84-byte header. Even entries not copied into /system take space.
        let first = 84 + 2 * 128;
        let mut raw = vec![0; 92 + first + 8];
        put(&mut raw, 0, b"\x60ZZ~");
        words(&mut raw, 84, &[92, (first + 8) as u32]);
        let inner = &mut raw[92..];
        put(inner, 0, b"ZZZ~");
        put(inner, 70, &2u16.to_le_bytes());
        for i in [84, 84 + 128] {
            words(inner, i, &[first as u32, 4]);
            put(inner, i + 8, b"/data/ota/unused");
        }
        let root = tempfile::tempdir()?;
        let ota = root.path().join("indexed.bin");
        fs::write(&ota, &raw)?;
        let dir = prepare(&root.path().join("unit"))?;
        let err = from_ota(
            dir.path(),
            &ota,
            crate::Model::select("n67", None)?,
            &mut |_| {},
        )
        .err()
        .unwrap();
        drop(dir);
        assert!(err.to_string().contains("越界或重叠"));
        assert_eq!(fs::read_dir(root.path())?.count(), 1);
        Ok(())
    }
}
