//! Per-instance factory identity, development settings and NOR partitions.
use super::{put, words};
use crate::{
    Model, Storage,
    development::Binding,
    model::{Factory, GnssReceiver},
};
use anyhow::{Context, Result, ensure};
use crc::{CRC_16_XMODEM, CRC_32_ISO_HDLC, Crc};
use std::{fs, path::Path};
use uuid::Uuid;

const FSN: std::ops::Range<usize> = 0x13f..0x14f;
const VARIANT: std::ops::Range<usize> = 3..5;

pub(crate) fn factory_flash(model: &Model) -> Result<(&'static str, usize)> {
    Ok(match model.storage {
        Storage::Yaffs { .. } | Storage::IndexedYaffs { .. } => ("nor.img", 8 << 20),
        Storage::DualNorEmmc { .. } => ("bth-nor.img", 4 << 20),
        Storage::Resource { .. } => ("nor.img", 16 << 20),
        Storage::Emmc { sensor_mib, .. } => ("sensor-nor.img", (sensor_mib as usize) << 20),
        Storage::XringEmmc { .. } => anyhow::bail!("{} 用独立的 XRING eMMC 初始化", model.board),
    })
}

pub(super) fn create(
    dir: &Path,
    model: &Model,
    binding: &Binding,
    version: &str,
) -> Result<String> {
    let board_id = model.board_id_for(version);
    let id = Uuid::new_v4();
    // Locally administered unicast, distinct from the HCI bridge. Use 46
    // random bits rather than sharing a 24-bit prefix across all instances.
    let mut addr = [0; 6];
    getrandom::fill(&mut addr)?;
    addr[0] = (addr[0] & 0xfc) | 0x02;
    let suffix = hex::encode_upper(&addr[3..]);
    let mac = addr.map(|b| format!("{b:02X}")).join(":");
    let did = 150_000_000 + u64::from(getrandom::u32()? % 1_000_000);
    let psn = if matches!(model.factory, Factory::SerFlash) {
        format!("QEMU1506{suffix}")
    } else {
        let chip = model.chip.trim_start_matches("best").trim_end_matches('p');
        format!(
            "QEMU{chip}{:02X}{:02X}{suffix}",
            id.as_bytes()[3],
            id.as_bytes()[4]
        )
    };

    let (name, size) = factory_flash(model)?;
    let mut flash = vec![0xff; size];
    match model.factory {
        Factory::Xring => anyhow::bail!("{} 不能使用 BES 出厂镜像", model.board),
        Factory::SerFlash => ser_flash(&mut flash, &mac, &did.to_string(), &psn)?,
        Factory::RawInfo { fsn_code } => {
            let rec = &mut flash[16368 * 512..][..1292];
            put(rec, 0, &0x9a55u16.to_le_bytes());
            // n66 and o66 ReadBoardId prefer the factory byte at +0xe2
            // over the ADC strap. 0 is EVB, 1 is NFC and 2 is CN.
            if let Some(id) = board_id {
                rec[0xe2] = id;
            }
            put(rec, 0x8a, &addr);
            put(rec, 0x92, did.to_string().as_bytes());
            if let Some(code) = fsn_code {
                // FSN precedes the independent PSN. Keep this a synthetic
                // factory record, including when a product needs a variant.
                let fsn = &mut rec[FSN];
                fsn.fill(0);
                put(fsn, 0, b"EMU");
                fsn[VARIANT].copy_from_slice(&code);
                put(fsn, VARIANT.end, suffix.as_bytes());
            }
            rec[0x14f..0x14f + 24].fill(0);
            put(rec, 0x14f, psn.as_bytes());
            let mut crc = CRC.digest_with_initial(0);
            crc.update(&rec[12..1291]);
            words(rec, 4, &[!crc.finalize()]);
        }
        Factory::WatchRecord => {
            let rec = &mut flash[0xcc0000..][..256];
            rec.fill(0);
            put(rec, 8, &addr);
            put(rec, 14, &did.to_be_bytes());
            put(
                rec,
                22,
                &Uuid::new_v4().simple().to_string().as_bytes()[..16],
            );
            put(rec, 39, psn.as_bytes());
            put(rec, 63, format!("QEMU1502{suffix}").as_bytes());
            put(rec, 77, model.model_number.as_bytes());
        }
        Factory::LittleFs {
            offset,
            persist_board_id,
        } => {
            let mut props =
                format!("ro.factory.did={did}\nro.factory.psn={psn}\nro.factory.mac_bt={mac}\n");
            if let Some(id) = board_id {
                props.push_str(&format!("ro.factory.board_id={id}\n"));
                if persist_board_id {
                    props.push_str(&format!("persist.boardid={id}\n"));
                }
            }
            match model.sensors.gnss {
                Some(GnssReceiver::UartWithChip { chip }) => {
                    props.push_str(&format!("ro.factory.gnss.chip={chip}\n"));
                }
                Some(GnssReceiver::UartWithFlash) => {
                    let bytes = fs::read(dir.join(crate::peripheral::GNSS_IMAGE))?;
                    let version = crate::peripheral::ag3335_version(&bytes)?;
                    props.push_str(&format!("persist.gnss_firmware={version}\n"));
                }
                _ => {}
            }
            binding.append_factory(&mut props);
            littlefs(
                &mut flash[offset..],
                props.as_bytes(),
                matches!(
                    model.storage,
                    Storage::Emmc { .. } | Storage::DualNorEmmc { .. }
                ),
            )?;
        }
    }
    fs::write(dir.join(name), flash)?;
    Ok(mac)
}

// n67cn 3.1.190 reads a 1 KiB SER_FLASH record in flash_config.
fn ser_flash(flash: &mut [u8], mac: &str, did: &str, psn: &str) -> Result<()> {
    let addr = mac.replace(':', "").to_ascii_uppercase();
    ensure!(
        addr.len() == 12
            && addr.bytes().all(|b| b.is_ascii_hexdigit())
            && did.len() <= 17
            && psn.len() <= 21,
        "无效的 SER_FLASH 出厂信息"
    );
    let rec = &mut flash[0x7c000..0x7c400];
    rec.fill(0);
    rec[0] = 0xa5;
    put(rec, 9, format!("VELALAB{}", &addr[6..]).as_bytes());
    put(rec, 0x39, addr.as_bytes());
    put(rec, 0x69, psn.as_bytes());
    rec[0xc0] = 0xa5;
    put(rec, 0xc1, did.as_bytes());
    let crc = Crc::<u16>::new(&CRC_16_XMODEM);
    let sum = crc.checksum(&rec[0xc0..0xfe]);
    put(rec, 0xfe, &sum.to_le_bytes());
    rec[0x3fe] = crc.checksum(&rec[..0x3fe]) as u8;
    Ok(())
}

const CRC: Crc<u32> = Crc::<u32>::new(&CRC_32_ISO_HDLC);

// A freshly formatted littlefs v2 root with two short inline files.
// Only the root metadata pair is needed. Tags are big-endian deltas,
// while revision counters, the superblock and CRC words are little-endian.
// https://github.com/littlefs-project/littlefs/blob/master/SPEC.md
pub(crate) fn root_block_size(sensor: bool) -> usize {
    if sensor { 4096 } else { 8192 }
}

pub(crate) fn littlefs(part: &mut [u8], props: &[u8], sensor: bool) -> Result<()> {
    let block = root_block_size(sensor);
    let (count, io, version) = if sensor {
        (64, 256usize, 0x20000)
    } else {
        (16, 512usize, 0x20001)
    };
    ensure!(part.len() >= 2 * block, "littlefs 根元数据对越界");
    ensure!(
        props.len() <= (block / 8).min(1022),
        "factory.prop 超过 littlefs 内联文件限制"
    );
    let mut superblock = [0u8; 24];
    words(
        &mut superblock,
        0,
        &[version, block as u32, count, 32, 0x7fff_ffff, 1022],
    );
    for (i, page) in part.chunks_exact_mut(block).take(2).enumerate() {
        let mut data = (i as u32 + 1).to_le_bytes().to_vec();
        let mut previous = u32::MAX;
        let mut tag = |kind: u32, id: u32, bytes: &[u8]| {
            let next = (kind << 20) | (id << 10) | bytes.len() as u32;
            data.extend((previous ^ next).to_be_bytes());
            data.extend(bytes);
            previous = next;
        };
        tag(0x0ff, 0, b"littlefs");
        tag(0x201, 0, &superblock);
        for (id, name) in [(1, "factory.prop"), (2, "factory.prop.bkup")] {
            tag(0x001, id, name.as_bytes());
            tag(0x201, id, props);
        }
        if version >= 0x20001 {
            let mut forward = [0; 8];
            words(&mut forward, 0, &[io as u32, !CRC.checksum(&page[..io])]);
            tag(0x5ff, 0x3ff, &forward);
        }
        let end = (data.len() + 8).next_multiple_of(io);
        let padding = (end - data.len() - 4) as u32;
        let commit = (0x500 << 20) | (0x3ff << 10) | padding;
        data.extend((previous ^ commit).to_be_bytes());
        data.extend((!CRC.checksum(&data)).to_le_bytes());
        put(page, 0, &data);
    }
    Ok(())
}

// The two BEST1502P builds report 384 8 KiB erase blocks at block 1664
// in /proc/partitions. Their AP partition tables call it "audio". The
// address at the end of this image is not a NOR address.
const WATCH_AUDIO_OFFSET: u64 = 0xd0_0000;
pub(super) const WATCH_AUDIO_SIZE: u64 = 3 << 20;

pub(super) fn watch_audio(dir: &Path, image: super::manifest::Image<'_>) -> Result<()> {
    use std::io::{Seek, SeekFrom};

    let mut flash = fs::OpenOptions::new()
        .write(true)
        .open(dir.join("nor.img"))?;
    ensure!(
        flash.metadata()?.len() == WATCH_AUDIO_OFFSET + WATCH_AUDIO_SIZE
            && image.size() <= WATCH_AUDIO_SIZE,
        "音频镜像与手表 NOR 分区不匹配"
    );
    let mut audio = Vec::with_capacity(image.size() as usize);
    image.copy_to(&mut audio, false)?;
    ensure!(
        audio.starts_with(&0xbe57_ec1cu32.to_le_bytes())
            && super::find(&audio, b"CHIP=best1502p\nCHIP_ROLE=CP\n").is_some(),
        "vela_audio.bin 缺少 BEST1502P 音频协处理器镜像头或机型标记"
    );
    flash.seek(SeekFrom::Start(WATCH_AUDIO_OFFSET))?;
    std::io::Write::write_all(&mut flash, &audio)?;
    Ok(())
}

// A BEST1600 OTA spans three different media. Its HiFi image lives
// above the AP in SYS NOR. BTH executes CP from a second NOR, which
// also holds the sensor loader on N62 and the writable /misc volume.
pub(super) fn coprocessors(
    dir: &Path,
    zip: &mut zip::ZipArchive<fs::File>,
    images: &super::manifest::Images,
    ap: &[u8],
    sensor: bool,
    recovery: bool,
) -> Result<()> {
    use std::io::{Seek, SeekFrom, Write};

    let mut read = |name, max: usize| -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        images
            .open(zip, name, max as u64)?
            .copy_to(&mut bytes, false)?;
        ensure!(bytes.len() >= 32, "{name} 固件镜像过短");
        Ok(bytes)
    };
    let mut sys = vec![0xff; 16 << 20];
    if recovery {
        // N62W OTA_CODE_OFFSET=0x40000, TEE starts at SYS+0x200000.
        // Retain the supplied updater as data. QEMU boots the AP directly.
        const OTA: usize = 0x4_0000;
        let update = read("vela_ota.bin", 0x20_0000 - OTA)?;
        ensure!(
            super::word(&update, update.len() - 4) == 0x2c00_0000 + OTA,
            "升级镜像与 SYS NOR 分区不符"
        );
        put(&mut sys, OTA, &update);
    }
    let audio = read("vela_audio.bin", 4 << 20)?;
    let address = super::word(&audio, audio.len() - 4);
    let offset = address.checked_sub(0x2c00_0000);
    let start = if sensor { 0x300000 } else { 0x1c0000 };
    let offset = offset
        .filter(|&i| i >= start + ap.len() && i <= sys.len() - audio.len())
        .context("HiFi 镜像地址与 SYS NOR 分区不符")?;
    put(&mut sys, offset, &audio);
    fs::write(dir.join("nor.img"), sys)?;

    const MISC: usize = 0x3bf000;
    const SENSOR: usize = 0x2bf000;
    let mut bth = fs::OpenOptions::new()
        .write(true)
        .open(dir.join("bth-nor.img"))?;
    let cp = read("vela_cp.bin", if sensor { SENSOR } else { MISC })?;
    ensure!(
        super::word(&cp, cp.len() - 4) == 0x3400_0000,
        "CP 镜像地址与 BTH NOR 分区不符"
    );
    // Complete the unsigned V4 install word in the emulated flash.
    // N62 subsys_check_boot_struct expects NORMAL_BOOT after programming.
    ensure!(
        super::word(&cp, 0) == 0xffff_ffff && super::word(&cp, 4) == 0x0004_0000,
        "无法识别 CP 安装头"
    );
    bth.write_all(&0xbe57_ec1cu32.to_le_bytes())?;
    bth.write_all(&cp[4..])?;
    if sensor {
        let data = read("vela_sensor.bin", MISC - SENSOR)?;
        ensure!(
            super::word(&data, data.len() - 4) == 0x3400_0000 + SENSOR,
            "传感器镜像地址与 BTH NOR 分区不符"
        );
        bth.seek(SeekFrom::Start(SENSOR as u64))?;
        bth.write_all(&data)?;
    }
    Ok(())
}

/// Carry only the immutable manufacturing record into a freshly prepared
/// NOR. Other flash pages (AP, user data and peripherals) remain fresh.
pub(crate) fn retain_record(model: &Model, mac: &str, old: &[u8], new: &mut [u8]) -> Result<()> {
    let (_, size) = factory_flash(model)?;
    ensure!(old.len() == size && new.len() == size, "工厂 NOR 容量不符");
    let hex = mac.replace(':', "");
    let addr: [u8; 6] = hex::decode(&hex)?
        .try_into()
        .map_err(|_| anyhow::anyhow!("实例 MAC 无效"))?;
    let range = match model.factory {
        Factory::RawInfo { fsn_code } => {
            let start = 16368 * 512;
            let rec = &old[start..][..1292];
            let mut crc = CRC.digest_with_initial(0);
            crc.update(&rec[12..1291]);
            ensure!(
                rec[..2] == 0x9a55u16.to_le_bytes()
                    && rec[4..8] == (!crc.finalize()).to_le_bytes()
                    && rec[0x8a..0x90] == addr
                    && model.board_id.is_none_or(|id| rec[0xe2] == id)
                    && fsn_code.is_none_or(|code| rec[FSN][VARIANT] == code),
                "RawInfo 工厂信息校验失败"
            );
            start..start + 1292
        }
        Factory::SerFlash => {
            let rec = &old[0x7c000..0x7c400];
            let crc = Crc::<u16>::new(&CRC_16_XMODEM);
            ensure!(
                rec[0] == 0xa5
                    && rec[0xc0] == 0xa5
                    && rec[0x39..0x45] == *hex.as_bytes()
                    && rec[0xfe..0x100] == crc.checksum(&rec[0xc0..0xfe]).to_le_bytes()
                    && rec[0x3fe] == crc.checksum(&rec[..0x3fe]) as u8,
                "SER_FLASH 工厂信息校验失败"
            );
            0x7c000..0x7c400
        }
        Factory::WatchRecord => {
            let rec = &old[0xcc0000..][..256];
            ensure!(
                rec[8..14] == addr && rec[77..].starts_with(model.model_number.as_bytes()),
                "手表工厂信息与实例不符"
            );
            0xcc0000..0xcc0100
        }
        _ => anyhow::bail!("{} 不使用固定工厂记录", model.board),
    };
    new[range.clone()].copy_from_slice(&old[range]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_board_rejects_the_other_factory_variant() -> Result<()> {
        let first = Model::find("o66glt")?;
        let second = Model::find("o66glp")?;
        let (name, size) = factory_flash(first)?;
        let tmp = tempfile::tempdir()?;
        let mac = create(tmp.path(), first, &Binding::generate()?, first.versions[0].version)?;
        let old = fs::read(tmp.path().join(name))?;
        let mut new = vec![0xff; size];
        let rec = &old[16368 * 512..];
        assert!(rec[FSN].starts_with(b"EMUT8"));
        assert!(rec[FSN.end..].starts_with(b"QEMU"));
        assert_eq!(first.board_id, second.board_id);
        assert!(retain_record(second, &mac, &old, &mut new).is_err());
        assert!(new.iter().all(|b| *b == 0xff));
        retain_record(first, &mac, &old, &mut new)?;
        assert_eq!(old, new);
        Ok(())
    }

    #[test]
    fn retain_only_the_expected_factory_record() -> Result<()> {
        for board in ["n66", "n67", "p65"] {
            let model = Model::find(board)?;
            let (name, size) = factory_flash(model)?;
            let temp = tempfile::tempdir()?;
            let mac = create(temp.path(), model, &Binding::generate()?, model.versions[0].version)?;
            let mut source = fs::read(temp.path().join(name))?;
            let mut dest = vec![0xff; size];
            assert!(retain_record(model, "00:00:00:00:00:00", &source, &mut dest).is_err());
            source[128] = 1;
            retain_record(model, &mac, &source, &mut dest)?;
            source[128] = 0xff;
            assert!(source == dest);
        }
        Ok(())
    }
}
