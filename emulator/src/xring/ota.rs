//! The XRING ZIP has no BES ota.json. Read a bounded set of named images,
//! never execute ota.sh or unpack arbitrary entry paths.
use crate::{
    Config, Model, Storage,
    development::Binding,
    provision::{emmc, manifest, read_entry},
    write_json,
};
use anyhow::{Context, Result, ensure};
use memchr::memmem::find;
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
};
use zip::ZipArchive;

const MIB: u64 = 1 << 20;
pub(crate) const RPMB: u64 = 4 * MIB;
const DDR: u32 = 0x6000_0000;
const AON: u32 = 0x2200_0000;
const AON_LEN: u32 = 0x14_0000;
const SECURE_ALIAS: u32 = 0x1000_0000;
pub(crate) fn validate_ap(model: &Model, ap: &[u8]) -> Result<()> {
    for marker in ["Marconi1", "ARMv8-M", "clk_m55_main"] {
        ensure!(
            find(ap, marker.as_bytes()).is_some(),
            "{} AP 缺少 XRING 平台标记 {marker}",
            model.board
        );
    }
    Ok(())
}

const NV_FILES: &[&str] = &["dl_nv_d", "dl_nv_d_bak", "mg_nv", "mg_nv_1"];

#[derive(Debug, Serialize)]
struct Region {
    address: u32,
    size: u32,
    image: bool,
}

fn word(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap())
}

fn memory_map(raw: &[u8]) -> Result<BTreeMap<&str, Region>> {
    ensure!(
        raw.len().is_multiple_of(32) && raw.len() <= 0xfc0,
        "vela_mmap.bin 记录长度错误"
    );
    let mut map = BTreeMap::new();
    for row in raw.chunks_exact(32) {
        if row == [0; 32] {
            continue;
        }
        let name = std::str::from_utf8(row[..20].split(|&b| b == 0).next().unwrap())?;
        let address = word(row, 20);
        let size = word(row, 24);
        let flags = word(row, 28);
        ensure!(
            !name.is_empty() && flags <= 1 && size != 0 && address.checked_add(size).is_some(),
            "vela_mmap.bin 分区 {name} 无效"
        );
        let region = Region {
            address,
            size,
            image: flags == 1,
        };
        ensure!(
            map.insert(name, region).is_none(),
            "vela_mmap.bin 重复分区 {name}"
        );
    }
    let get = |name: &str| {
        map.get(name)
            .with_context(|| format!("vela_mmap.bin 缺少 {name}"))
    };
    let (mmap, ap, tee) = (get("mmap")?, get("ap")?, get("tee")?);
    let uncached = get("ap_uncache")?;
    ensure!(
        mmap.image
            && mmap.address == DDR
            && mmap.size == 4096
            && ap.image
            && tee.image
            && ap.address >= DDR + mmap.size
            && !uncached.image
            && ap.address + ap.size <= uncached.address
            && uncached.address + uncached.size <= tee.address
            && tee.address + tee.size <= DDR + (64 << 20),
        "XRING DDR 映射冲突或越界"
    );
    // sensor_f and the dump windows can intentionally overlap. Only the
    // normal SP image is launched. It must fit above the shared banks.
    let sensor = get("sensor")?;
    ensure!(
        sensor.image && sensor.address > AON && sensor.address + sensor.size <= AON + AON_LEN,
        "XRING SP 不在常开 SRAM 内"
    );
    for name in ["sp_ap_sm", "lps_tee"] {
        let data = get(name)?;
        ensure!(
            !data.image && data.address >= AON && data.address + data.size <= sensor.address,
            "XRING SP 与 {name} 映射冲突或越界"
        );
    }
    Ok(map)
}

/// Display objects, their class metadata and strings all live in AP DDR.
/// Only follow the two non-secure AP regions, never TEE, CP or MMIO.
pub(crate) fn display_memory(ap: &Path) -> Result<(std::ops::Range<u32>, std::ops::Range<u32>)> {
    let path = ap.with_file_name("vela_mmap.bin");
    ensure!(fs::metadata(&path)?.len() <= 4096, "XRING 内存映射过大");
    let raw = fs::read(path)?;
    let map = memory_map(&raw)?;
    let code = &map["ap"];
    let data = &map["ap_uncache"];
    let primary = code.address..code.address + code.size;
    let uncached = data.address..data.address + data.size;
    Ok((primary, uncached))
}

#[derive(Serialize)]
struct Vector {
    base: u32,
    sp: u32,
    reset: u32,
}

// The SP partition is streamed to the eMMC. Its vector is local to the
// sensor CPU, the AP uses DDR and the TEE uses the secure alias.
fn vector(header: &[u8], len: u64, base: u32, capacity: u32) -> Result<Vector> {
    ensure!(
        header.len() >= 8 && (8..=u64::from(capacity)).contains(&len),
        "镜像超出映射范围或缺少向量"
    );
    let end = base.checked_add(capacity).context("向量地址溢出")?;
    let sp = word(header, 0);
    let reset = word(header, 4);
    ensure!(
        base.is_multiple_of(1024) && sp.is_multiple_of(8) && sp > base && sp <= end,
        "初始 MSP 异常 {sp:#x}"
    );
    ensure!(
        reset & 1 == 1 && (base + 8..base + len as u32).contains(&reset),
        "Thumb 复位向量异常 {reset:#x}"
    );
    Ok(Vector { base, sp, reset })
}

#[derive(Serialize)]
struct Partition<'a> {
    name: &'a str,
    offset: u64,
    bytes: u64,
    image_bytes: u64,
    crc32: Option<u32>,
}

// Seed only per-package preferences on a new user volume. Omitting
// fw.version keeps the stock scanner active. Only the guest may populate
// the package database or decide that a complete scan can be cached.
fn preload_preferences(manifest: &[u8], skip: &[String]) -> Result<Vec<u8>> {
    #[derive(serde::Deserialize)]
    struct Manifest {
        #[serde(rename = "appList")]
        apps: Vec<Entry>,
    }
    #[derive(serde::Deserialize)]
    struct Entry {
        package: String,
    }
    let list: Manifest = serde_json::from_slice(manifest).context("解析 quickapp/rpk_info.json")?;
    let mut packages = std::collections::BTreeSet::new();
    for entry in &list.apps {
        ensure!(
            packages.insert(entry.package.as_str()),
            "快应用预装清单包名重复 {}",
            entry.package
        );
    }
    let mut preferences = BTreeMap::new();
    for name in skip {
        ensure!(
            packages.contains(name.as_str())
                && !name.eq_ignore_ascii_case("fw.version")
                && name.contains('.')
                && name.split('.').all(|part| {
                    !part.is_empty()
                        && part
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
                }),
            "预装快应用包名无效或不在当前 OTA 清单中 {name:?}"
        );
        ensure!(
            preferences
                .insert(name, serde_json::json!({"uninstalled": true}))
                .is_none(),
            "重复指定预装快应用 {name}"
        );
    }
    Ok(serde_json::to_vec(&preferences)?)
}

pub(crate) fn import(
    dir: &Path,
    zip: &mut ZipArchive<File>,
    ap: &[u8],
    firmware: String,
    selected: crate::model::Selection,
    binding: &Binding,
    skip_preload: &[String],
) -> Result<Config> {
    let model = selected.model;
    let Storage::XringEmmc { gib } = model.storage else {
        anyhow::bail!("{} 需要 eMMC", model.board);
    };
    let raw = read_entry(zip, "vela_mmap.bin", 4096)?;
    let map = memory_map(&raw)?;
    let tee = read_entry(zip, "vela_tee.bin", 2 * MIB)?;
    let ap_vector =
        vector(ap, ap.len() as u64, map["ap"].address, map["ap"].size).context("检查 AP")?;
    let tee_vector = vector(
        &tee,
        tee.len() as u64,
        map["tee"].address + SECURE_ALIAS,
        map["tee"].size,
    )
    .context("检查 TEE")?;
    let mut sp_vector = None;
    for (file, data) in [
        ("vela_ap.bin", ap),
        ("vela_tee.bin", &tee),
        ("vela_mmap.bin", &raw),
    ] {
        fs::write(dir.join(file), data).with_context(|| format!("写入 {file}"))?;
    }

    let mut parts = Vec::new();
    let empty = BTreeMap::new();
    let mut data = super::volume::data_files(binding)?;
    // The SBL's bootflag script selects the standard partition for a
    // consumer boot (1), the factory *_f image when resetcause_flag is 0.
    // A missing /ppt/boot_flag.txt makes the AP abort its sensor startup.
    let ppt = BTreeMap::from([("boot_flag.txt", b"resetcause_flag=1\n".to_vec())]);
    let board = model.xring.as_ref().context("缺少 XRING 板级配置")?;
    emmc::write_gpt(dir, gib, RPMB, |disk, add| {
        for &name in ["mmap", "tee", "ap", "sensor", "dsp", "sbl", "sbl_bak"]
            .iter()
            .chain(board.romfs)
            .chain(NV_FILES)
        {
            // AP NVD opens both copies of its local defaults. C00 is
            // the retail subdirectory for o62m. The unprovisioned runtime
            // banks are initialized by the guest. No modem is instantiated.
            let nv = NV_FILES.contains(&name);
            let prefix = if nv { board.nv_prefix } else { "" };
            let file = format!("{prefix}vela_{name}.bin");
            let mut entry = zip.by_name(&file).with_context(|| format!("缺少 {file}"))?;
            let len = entry.size();
            let max = if board.romfs.contains(&name) {
                320 * MIB
            } else {
                map.get(name).map_or(2 * MIB, |r| u64::from(r.size))
            };
            let minimum = if nv { 20 } else { 512 };
            ensure!((minimum..=max).contains(&len), "{file} 长度 {len} 越界");
            let offset = add(name, len)?;
            disk.seek(SeekFrom::Start(offset))?;
            let mut header = [0; 512];
            let used = len.min(512) as usize;
            entry
                .read_exact(&mut header[..used])
                .with_context(|| format!("读取 {file}"))?;
            if name == "sensor" {
                let sp = &map[name];
                sp_vector = Some(
                    vector(&header, len, sp.address - AON, sp.size)
                        .context("检查传感器处理器 SP")?,
                );
            }
            if board.romfs.contains(&name) {
                manifest::romfs(&file, len, &header).with_context(|| format!("验证 {file}"))?;
            }
            if nv {
                let valid = if name.starts_with("mg_nv") {
                    header.starts_with(b"MGNV") && u64::from(word(&header, 4)) == len
                } else {
                    header.starts_with(b"XRNVV0.1") && u64::from(word(&header, 16)) == len
                };
                ensure!(valid, "{file} NV 格式或长度错误");
            }
            disk.write_all(&header[..used])?;
            let crc32 = Some(entry.crc32());
            let copied = io::copy(&mut entry.take(len - used as u64 + 1), disk)
                .with_context(|| format!("写入 eMMC {name}"))?;
            ensure!(copied + used as u64 == len, "{file} 解压长度不符");
            if name == "quickapp" && !skip_preload.is_empty() {
                let manifest = super::peripheral::preload_manifest(dir, offset, len)
                    .context("读取 XRING 预装清单")?;
                data.insert(
                    "app/quickapp/config.json",
                    preload_preferences(&manifest, skip_preload)?,
                );
            }
            parts.push(Partition {
                name,
                offset,
                bytes: len.next_multiple_of(MIB),
                image_bytes: len,
                crc32,
            });
        }
        for &(name, mib) in board.writable_mib {
            let bytes = mib * MIB;
            let offset = add(name, bytes)?;
            // Keep all the FAT volumes consistent at first boot. In particular
            // o65m's fsckexfat can fault when only user_data is formatted.
            if !matches!(name, "dl_nv_r" | "dl_nv_r_bak") {
                let contents = match name {
                    "user_data" => &data,
                    "ppt" => &ppt,
                    _ => &empty,
                };
                super::volume::format(disk, offset, bytes, contents)
                    .with_context(|| format!("初始化 XRING 卷 {name}"))?;
            }
            parts.push(Partition {
                name,
                offset,
                bytes,
                image_bytes: 0,
                crc32: None,
            });
        }
        Ok(())
    })
    .context("生成 XRING GPT eMMC")?;
    let sp_vector = sp_vector.context("缺少 SP 复位向量")?;
    let vendor = parts
        .iter()
        .find(|p| p.name == "vendor")
        .context("缺少 vendor 卷")?;
    let peripherals = super::peripheral::provision(dir, board, vendor.offset, vendor.image_bytes)
        .with_context(|| format!("{} 从 vendor 准备外设镜像", model.board))?;
    write_json(
        &dir.join("xring.json"),
        &serde_json::json!({
            "board": model.board, "version": selected.firmware.version, "memory": map,
            "rpmb_bytes": RPMB, "user_offset": RPMB, "user_bytes": u64::from(gib) << 30,
            "ap": ap_vector, "tee": tee_vector, "sensor": sp_vector, "partitions": parts,
            "peripherals": peripherals,
            "user_data": {"format": "exfat", "development": true, "cellular": false, "skip_preload": skip_preload},
        }),
    )?;
    create_otp(dir)?;
    // Locally administered address for the isolated H4 controller.
    let mut address = [0; 6];
    getrandom::fill(&mut address)?;
    address[0] = (address[0] & 0xfc) | 2;
    Ok(selected.config(firmware, address.map(|b| format!("{b:02X}")).join(":")))
}

/// Private state, never mapped into the guest or included in xring.json.
/// Sector 0 belongs to the eMMC controller (empty RPMB metadata). Sector 1
/// holds synthetic roots for this device. No program-auth-key command is
/// issued by the host. The original TEE decides how to provision the eMMC.
fn create_otp(dir: &Path) -> Result<()> {
    let mut options = File::options();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut state = [0u8; 1024];
    state[512..520].copy_from_slice(b"XRT1OTP1");
    getrandom::fill(&mut state[528..560])?;
    options.open(dir.join("xring.nvram"))?.write_all(&state)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_preload_preferences_are_seeded() -> Result<()> {
        let manifest = br#"{"appList":[{"package":"org.a.Test_2"},{"package":"org.b"}]}"#;
        let data = preload_preferences(manifest, &["org.a.Test_2".into()])?;
        let prefs: serde_json::Value = serde_json::from_slice(&data)?;
        assert_eq!(
            prefs,
            serde_json::json!({"org.a.Test_2":{"uninstalled":true}})
        );
        for name in ["org.a.test_2", "org.a", "org.c", "fw.version", ""] {
            assert!(preload_preferences(manifest, &[name.into()]).is_err());
        }
        assert!(preload_preferences(manifest, &["org.b".into(), "org.b".into()]).is_err());
        Ok(())
    }

    #[test]
    fn invalid_preload_manifests_fail_closed() {
        for malformed in [
            r#"{"appList":[{"package":"org.b"},{"package":"org.b"}]}"#,
            r#"{"appList":[{"fileName":"org.b.rpk"}]}"#,
            r#"{"appList":[]}"#,
            "{}",
        ] {
            assert!(preload_preferences(malformed.as_bytes(), &["org.b".into()]).is_err());
        }
        for name in ["fw.version", "FW.VERSION", "org..b", "org.b/x"] {
            let manifest = serde_json::json!({"appList": [{"package": name}]});
            assert!(preload_preferences(manifest.to_string().as_bytes(), &[name.into()]).is_err());
        }
    }

    fn row(name: &str, address: u32, len: u32, image: bool) -> [u8; 32] {
        let mut r = [0; 32];
        r[..name.len()].copy_from_slice(name.as_bytes());
        r[20..24].copy_from_slice(&address.to_le_bytes());
        r[24..28].copy_from_slice(&len.to_le_bytes());
        r[28..32].copy_from_slice(&u32::from(image).to_le_bytes());
        r
    }

    fn fixture() -> Vec<u8> {
        [
            row("mmap", DDR, 0x1000, true),
            row("ap", DDR + 0x2000, 0x4000, true),
            row("ap_uncache", DDR + 0x6000, 0x1000, false),
            row("tee", DDR + 0x8000, 0x8000, true),
            row("sensor", AON + 0xa000, AON_LEN - 0xa000, true),
            row("sp_ap_sm", AON + 0x800, 0x2400, false),
            row("lps_tee", AON + 0x5000, 0x5000, false),
            [0; 32],
        ]
        .concat()
    }

    #[test]
    fn map_is_bounded_and_unambiguous() -> Result<()> {
        let data = fixture();
        let regions = memory_map(&data)?;
        assert_eq!(regions.len(), 7);
        assert!(regions["tee"].image);
        assert_eq!(regions["ap"].address, DDR + 0x2000);
        assert!(!regions["ap_uncache"].image);
        assert!(memory_map(&data[1..]).is_err());
        assert!(memory_map(&[]).is_err());
        assert!(memory_map(&[0; 4096]).is_err());
        for bad in [
            row("ap", DDR, 0x1000, true),
            row("ap", DDR + 0x2000, 0x7000, true),
            row("ap", DDR + 0x2000, 0, true),
            row("ap", DDR + 0x2000, 0x4000, false),
            row("ap", u32::MAX - 10, 0x1000, true),
            row("mmap", DDR + 0x1000, 0x1000, true),
            row("", DDR + 0x2000, 0x4000, true),
        ] {
            let mut malformed = data.clone();
            malformed[32..64].copy_from_slice(&bad);
            assert!(memory_map(&malformed).is_err());
        }
        let mut duplicate = data;
        duplicate.extend(row("tee", DDR + 0x9000, 0x8000, true));
        assert!(memory_map(&duplicate).is_err());
        Ok(())
    }

    #[test]
    fn inspection_ranges_exclude_secure_and_non_ap_memory() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mapfile = tmp.path().join("vela_mmap.bin");
        let ap = tmp.path().join("vela_ap.bin");
        let mut data = fixture();
        fs::write(&mapfile, &data)?;
        let (a, b) = display_memory(&ap)?;
        assert_eq!(a, DDR + 0x2000..DDR + 0x6000);
        assert_eq!(b, DDR + 0x6000..DDR + 0x7000);
        for address in [DDR + 0x5000, DDR + 0x8000, DDR + SECURE_ALIAS, 0x4000_0000] {
            data[64..96].copy_from_slice(&row("ap_uncache", address, 0x1000, false));
            fs::write(&mapfile, &data)?;
            assert!(display_memory(&ap).is_err());
        }
        Ok(())
    }

    #[test]
    fn sensor_sram_and_shared_windows_must_be_disjoint() -> Result<()> {
        let data = fixture();
        for invalid in [
            [0; 32],
            row("sensor", 0xa000, 0x1000, true),
            row("sensor", AON + 0x1000, 0x4000, true),
            row("sensor", AON + 0x9800, 0x8000, true),
            row("sensor", AON + 0xa000, AON_LEN, true),
            row("sensor", AON + 0xa000, 0x1000, false),
        ] {
            let mut bad = data.clone();
            bad[128..160].copy_from_slice(&invalid);
            assert!(memory_map(&bad).is_err());
        }
        let mut alternate = data;
        alternate[128..160].copy_from_slice(&row("sensor", AON + 0xb800, AON_LEN - 0xb800, true));
        alternate.extend(row("sensor_f", AON + 0xb800, AON_LEN - 0xb800, true));
        let sp = &memory_map(&alternate)?["sensor"];
        assert_eq!(sp.address - AON, 0xb800);
        Ok(())
    }

    #[test]
    fn entry_must_be_thumb_and_inside_loaded_bytes() -> Result<()> {
        let raw = fixture();
        let map = memory_map(&raw)?;
        for (name, base) in [
            ("ap", map["ap"].address),
            ("tee", map["tee"].address + SECURE_ALIAS),
            ("sensor", map["sensor"].address - AON),
        ] {
            let r = &map[name];
            let sp = base + r.size;
            let v = |stack: u32, pc: u32| {
                let mut buf = [0; 16];
                buf[..4].copy_from_slice(&stack.to_le_bytes());
                buf[4..8].copy_from_slice(&pc.to_le_bytes());
                vector(&buf, buf.len() as u64, base, r.size)
            };
            assert_eq!(v(sp, base + 9)?.reset, base + 9);
            assert!(v(sp, base + 8).is_err());
            assert!(v(sp, base + 7).is_err());
            assert!(v(sp, base + 17).is_err());
            assert!(v(sp - 4, base + 9).is_err());
            assert!(v(sp + 8, base + 9).is_err());
            assert!(v(base, base + 9).is_err());
            assert!(vector(&[0; 7], 16, base, r.size).is_err());
            assert!(vector(&[0; 8], u64::from(r.size) + 1, base, r.size).is_err());
        }
        Ok(())
    }
}
