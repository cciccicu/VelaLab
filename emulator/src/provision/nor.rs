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

pub(super) fn create(dir: &Path, model: &Model, binding: &Binding) -> Result<String> {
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

    let (name, size) = match model.storage {
        Storage::Yaffs { .. } | Storage::IndexedYaffs { .. } => ("nor.img", 8 << 20),
        Storage::DualNorEmmc { .. } => ("bth-nor.img", 4 << 20),
        Storage::Resource { .. } => ("nor.img", 16 << 20),
        Storage::Emmc { sensor_mib, .. } => ("sensor-nor.img", (sensor_mib as usize) << 20),
        Storage::XringEmmc { .. } => anyhow::bail!("{} 用独立的 XRING eMMC 初始化", model.board),
    };
    let mut flash = vec![0xff; size];
    match model.factory {
        Factory::Xring => anyhow::bail!("{} 不能使用 BES 出厂镜像", model.board),
        Factory::SerFlash => ser_flash(&mut flash, &mac, &did.to_string(), &psn)?,
        Factory::RawInfo => {
            let rec = &mut flash[16368 * 512..][..1292];
            put(rec, 0, &0x9a55u16.to_le_bytes());
            // n66 and o66 ReadBoardId prefer the factory byte at +0xe2
            // over the ADC strap. 0 is EVB, 1 is NFC and 2 is CN.
            if let Some(id) = model.board_id {
                rec[0xe2] = id;
            }
            put(rec, 0x8a, &addr);
            put(rec, 0x92, did.to_string().as_bytes());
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
            if let Some(id) = model.board_id {
                props.push_str(&format!("ro.factory.board_id={id}\n"));
                if persist_board_id {
                    props.push_str(&format!("persist.boardid={id}\n"));
                }
            }
            match model.sensors.gnss {
                Some(GnssReceiver::UartWithChip { chip, .. }) => {
                    props.push_str(&format!("ro.factory.gnss.chip={chip}\n"));
                }
                Some(GnssReceiver::UartWithFlash(_)) => {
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
fn littlefs(part: &mut [u8], props: &[u8], sensor: bool) -> Result<()> {
    let (block, count, io, version) = if sensor {
        (4096usize, 64, 256usize, 0x20000)
    } else {
        (8192usize, 16, 512usize, 0x20001)
    };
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
