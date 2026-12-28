//! Publish a fully provisioned instance by renaming its private staging directory.
pub(super) mod emmc;
pub(super) mod manifest;
pub(crate) mod nand;
mod nor;

use crate::{
    Config, Storage,
    development::Binding,
    model::{Factory, Selection},
    read_json, write_json,
};
use anyhow::{Context, Result, bail, ensure};
use memchr::memmem::{find, find_iter};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Cursor, Read, Seek},
    path::Path,
};
use zip::ZipArchive;

const AP: &str = "vela_ap.bin";
const MAX_IMAGE: u64 = 64 << 20;
// Indexed OTAs target 512 MiB NAND. Bound both the container and its
// expanded files before allocating, not just when writing YAFFS pages.
const MAX_NAND: u64 = 512 << 20;

pub(super) fn create(dest: &Path, prepare: impl FnOnce(&Path) -> Result<Config>) -> Result<Config> {
    if dest.try_exists()? {
        return Err(crate::InstanceError::AlreadyExists)
            .with_context(|| dest.display().to_string());
    }
    let root = dest.parent().context("缺少实例目录")?;
    fs::create_dir_all(root)?;
    let mut builder = tempfile::Builder::new();
    // Protect writable flash and future HCI state, even under a permissive umask.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let tmp = builder.prefix(".creating-").tempdir_in(root)?;
    let config = prepare(tmp.path())?;
    write_json(&tmp.path().join("device.json"), &config)?;
    // Publishing must not replace another creator's directory, even if
    // that creator appeared while we were populating the image.
    #[cfg(target_os = "linux")]
    {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        renameat_with(CWD, tmp.path(), CWD, dest, RenameFlags::NOREPLACE)
            .with_context(|| format!("保存实例 {}", dest.display()))?;
    }
    #[cfg(not(target_os = "linux"))]
    fs::rename(tmp.path(), dest).with_context(|| format!("保存实例 {}", dest.display()))?;
    Ok(config)
}

pub(crate) fn put(data: &mut [u8], pos: usize, bytes: &[u8]) {
    data[pos..pos + bytes.len()].copy_from_slice(bytes);
}

pub(crate) fn words(data: &mut [u8], pos: usize, values: &[u32]) {
    for (i, n) in values.iter().enumerate() {
        put(data, pos + i * 4, &n.to_le_bytes());
    }
}

pub(super) fn from_ota(
    dir: &Path,
    source: &Path,
    selected: Selection,
    skip_preload: &[String],
) -> Result<Config> {
    let binding = Binding::generate()?;
    let model = selected.model;
    let mut file = File::open(source).with_context(|| source.display().to_string())?;
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic).context("OTA 文件不完整")?;
    file.rewind()?;
    let firmware = source.to_string_lossy().into_owned();
    let mut config = match &magic {
        b"\x60ZZ~" => indexed(dir, file, firmware, &binding, selected)?,
        b"PK\x03\x04" => archive(
            dir,
            ZipArchive::new(file)?,
            firmware,
            &binding,
            selected,
            skip_preload,
        )?,
        _ => bail!("不支持的 OTA 格式，请使用 models 列出的机型及对应全量固件"),
    };
    if !matches!(model.factory, Factory::LittleFs { .. } | Factory::Xring) {
        let start = match model.storage {
            Storage::Yaffs { pages, .. }
            | Storage::IndexedYaffs { pages, .. }
            | Storage::Resource { pages } => pages,
            Storage::Emmc { .. } | Storage::DualNorEmmc { .. } | Storage::XringEmmc { .. } => {
                bail!("{} 缺少 /data 初始化布局", model.board)
            }
        };
        nand::data(dir, &binding.data_files()?, start).context("写入开发实例 /data")?;
    }
    binding.write_companion(dir).context("创建虚拟伴侣")?;

    config.source = Some("development".into());
    Ok(config)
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
        std::str::from_utf8(value)?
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

fn archive(
    dir: &Path,
    mut zip: ZipArchive<File>,
    firmware: String,
    binding: &Binding,
    selected: Selection,
    skip_preload: &[String],
) -> Result<Config> {
    // zip 0.6 looks entries up in a name map, which collapses duplicates.
    ensure!(
        zip.file_names().count() == zip.len(),
        "OTA 压缩包包含同名文件"
    );
    let ap = read_entry(&mut zip, AP, MAX_IMAGE)?;
    validate_ap(&ap, None, selected)?;
    let model = selected.model;
    if model.is_xring() {
        return crate::xring::import(
            dir,
            &mut zip,
            &ap,
            firmware,
            selected,
            binding,
            skip_preload,
        );
    }
    ensure!(skip_preload.is_empty(), "只有 XRING 支持选择预装快应用");
    fs::write(dir.join(AP), &ap)?;
    let mut config = selected.config(firmware, nor::create(dir, model, binding)?);
    if let Storage::Yaffs { pages, magic } = model.storage {
        let (count, used) =
            manifest::yaffs(&mut zip, magic, selected.firmware.version, &ap, dir, pages)?;
        config.system_files = Some(count);
        config.system_pages = Some(used);
        return Ok(config);
    }
    let images = manifest::Images::load(&mut zip, model, &ap)?;
    for &name in model.firmware_files {
        if name != AP {
            images
                .open(&mut zip, name, MAX_IMAGE)?
                .copy_to(&mut File::create(dir.join(name))?, false)?;
        }
    }
    match model.storage {
        Storage::Resource { pages } => {
            let entry = images.open(&mut zip, "vela_resource.bin", u64::from(pages) * 2048)?;
            config.system_pages = Some(nand::resource(dir, entry, pages)?);
        }
        Storage::DualNorEmmc {
            gib,
            sensor,
            recovery,
            ..
        } => {
            nor::coprocessors(dir, &mut zip, &images, &ap, sensor, recovery)?;
            emmc::build(dir, &mut zip, &images, gib, model)?;
        }
        Storage::Emmc { gib, modem_nor, .. } => {
            emmc::build(dir, &mut zip, &images, gib, model)?;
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
    file: File,
    firmware: String,
    binding: &Binding,
    selected: Selection,
) -> Result<Config> {
    const AP_PATH: &str = "/data/ota/app/vela_ap.bin";
    const SENSOR_PATH: &str = "/data/ota/sensorhub/vela_sensor.bin";
    const SENSOR: &str = "vela_sensor.bin";
    let mut raw = Vec::new();
    ensure!(
        file.metadata()?.len() <= MAX_NAND,
        "索引式 OTA 超出 NAND 容量"
    );
    file.take(MAX_NAND + 1).read_to_end(&mut raw)?;
    ensure!(raw.len() as u64 <= MAX_NAND, "索引式 OTA 超出 NAND 容量");
    ensure!(raw.len() >= 92, "OTA 文件头不完整");
    let start = word(&raw, 84);
    let size = word(&raw, 88);
    ensure!(start >= 92, "索引与 OTA 文件头重叠");
    let data = raw.get(start..start + size).context("OTA 文件不完整")?;
    ensure!(size >= 212 && data.starts_with(b"ZZZ~"), "OTA 索引损坏");
    let version = text(&data[4..68])?;
    ensure!(text(&raw[4..68])? == version, "OTA 内外层版本不一致");
    let first = word(data, 84);
    ensure!(
        (212..=size).contains(&first) && (first - 84).is_multiple_of(128),
        "OTA 文件表长度无效"
    );
    let mut end = first;
    let entries = data[84..first].chunks_exact(128);
    let count = entries.len();
    let declared = u16::from_le_bytes([data[70], data[71]]);
    ensure!(count == usize::from(declared), "OTA 文件数不一致");
    let mut inventory = BTreeMap::new();
    for entry in entries {
        let path = text(&entry[8..124])?;
        ensure!(
            path.starts_with("/system/") || path.starts_with("/data/ota/"),
            "不支持的索引式 OTA 路径 {path}"
        );
        let (offset, length) = (word(entry, 0), word(entry, 4));
        ensure!(
            offset >= end && length > 0 && offset + length <= size,
            "OTA 文件越界或重叠 {path}"
        );
        end = offset + length;
        ensure!(
            inventory.insert(path, &data[offset..end]).is_none(),
            "OTA 路径重复 {path}"
        );
    }
    let extract = |path: &str, limit| -> Result<Vec<u8>> {
        let entry = inventory
            .get(path)
            .with_context(|| format!("全量 OTA 缺少 {path}"))?;
        let mut zip =
            ZipArchive::new(Cursor::new(*entry)).with_context(|| format!("解析 {path}"))?;
        ensure!(zip.len() == 1, "索引项需包含一个文件 {path}");
        let bytes = read_entry(&mut zip, path.rsplit('/').next().unwrap(), limit)?;
        ensure!(!bytes.is_empty(), "OTA 资源为空 {path}");
        Ok(bytes)
    };

    let ap = extract(AP_PATH, MAX_IMAGE)?;
    validate_ap(&ap, Some(version), selected)?;
    let model = selected.model;
    let Storage::IndexedYaffs { pages, required } = model.storage else {
        bail!("{} 不支持索引式 OTA", model.name)
    };
    fs::write(dir.join(AP), ap)?;
    let mut system = BTreeMap::new();
    let mut remaining = MAX_NAND;
    // Indexed OTA files for peripheral controllers are staged separately
    // from /system in the package. The runtime drivers load them from
    // /system/tp and /system/nfc, including N67's WXN panel firmware.
    for &path in inventory.keys() {
        let name = path.strip_prefix("/system/").or_else(|| {
            path.strip_prefix("/data/ota/").filter(|name| {
                name.starts_with("tp/")
                    || name.starts_with("nfc/")
                    || *name == "sensorhub/vela_audio.bin"
            })
        });
        if let Some(name) = name {
            let bytes = extract(path, remaining)?;
            remaining -= bytes.len() as u64;
            ensure!(system.insert(name, bytes).is_none(), "OTA 资源重复 {name}");
        }
    }
    if model.firmware_files.contains(&SENSOR) {
        fs::write(dir.join(SENSOR), extract(SENSOR_PATH, MAX_IMAGE)?)?;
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
            field("version")? == version && field("file_num")?.parse::<usize>()? == count,
            "索引式 OTA 与 version.ini 的版本或文件数不符"
        );
    }
    let mut config = selected.config(firmware, nor::create(dir, model, binding)?);
    config.system_pages = Some(nand::yaffs(dir, &system, pages)?);
    config.system_files = Some(system.len());
    Ok(config)
}

pub(super) fn from_mirage(dir: &Path, source: &Path, selected: Selection) -> Result<Config> {
    #[derive(Deserialize)]
    struct Identity {
        #[serde(rename = "bluetoothAddress")]
        mac: String,
        did: String,
        serial: String,
    }
    #[derive(Deserialize)]
    struct Binding {
        bound: bool,
        #[serde(rename = "authKey")]
        key: String,
    }
    #[derive(Deserialize)]
    struct DevelopmentDevice {
        #[serde(rename = "profileID")]
        board: String,
        #[serde(rename = "firmwareID")]
        firmware: String,
        #[serde(rename = "lastBootedAt")]
        last_boot: Option<serde_json::Value>,
        binding: Binding,
        identity: Identity,
    }
    #[derive(Deserialize)]
    struct Firmware {
        product: String,
        version: String,
    }

    let dev: DevelopmentDevice = read_json(&source.join("device.json"))?;
    ensure!(
        dev.last_boot.is_none() && dev.binding.bound,
        "请指定由 miragectl create 新建、未启动的开发设备"
    );
    let library = source
        .parent()
        .and_then(Path::parent)
        .context("无效的 Mirage 库目录")?;
    let fw = library.join("Firmwares").join(&dev.firmware);
    let meta: Firmware = read_json(&fw.join("firmware.json"))?;
    let id = dev.identity;
    let model = selected.model;
    ensure!(!model.is_xring(), "{} 只支持全量 OTA 导入", model.board);
    ensure!(
        dev.board == model.board
            && meta.product == model.product
            && meta.version == selected.firmware.version,
        "Mirage 设备 {} {} 与所选 {} {} 不符",
        dev.board,
        meta.version,
        model.board,
        selected.firmware.version
    );
    for &name in model.firmware_files {
        fs::copy(fw.join(name), dir.join(name)).with_context(|| format!("固件缺少 {name}"))?;
    }
    for &name in model.images() {
        if name == "nor.img" && matches!(model.factory, Factory::SerFlash) {
            let mut flash = vec![0xff; 8 << 20];
            nor::ser_flash(&mut flash, &id.mac, &id.did, &id.serial)?;
            fs::write(dir.join(name), flash)?;
        } else {
            fs::copy(source.join(name), dir.join(name)).with_context(|| format!("导入 {name}"))?;
        }
    }
    let pair = dir.join("companion");
    fs::create_dir(&pair)?;
    // Only import a host bond when this firmware also retains its peer
    // record. All other models pair through the on-screen confirmation.
    if model.mirage_pairing == crate::MiragePairing::Imported {
        fs::copy(source.join("AstroBox/link-keys"), pair.join("link-keys"))
            .context("缺少 Mirage 的虚拟蓝牙配对文件 AstroBox/link-keys")?;
    }
    write_json(
        &pair.join("companion.json"),
        &serde_json::json!({"authkey": dev.binding.key}),
    )?;
    let mut config = selected.config(dev.firmware, id.mac);
    config.source = Some("Mirage".into());
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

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
        let err = create(&instances.join("unit"), |dir| {
            from_ota(dir, &ota, crate::Model::select("n67", None)?, &[])
        })
        .unwrap_err();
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
        let err = create(&root.path().join("unit"), |dir| {
            from_ota(dir, &ota, crate::Model::select("n67", None)?, &[])
        })
        .unwrap_err();
        assert!(err.to_string().contains("越界或重叠"));
        assert_eq!(fs::read_dir(root.path())?.count(), 1);
        Ok(())
    }
}
