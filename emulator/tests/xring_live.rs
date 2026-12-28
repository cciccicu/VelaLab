//! Linux/Windows end-to-end checks using the actual CLI, emulator worker and QEMU.
//! Supply an absolute VELALAB_XRING_CLI and VELALAB_QEMU. The separate
//! VELALAB_XRING_O65M / VELALAB_XRING_O62M inputs must be full OTAs
//! matching the respective first version in `velalab emulator presets`.
//! Every case owns a new temporary directory, never an existing instance.
//! cargo test -p velalab-emulator --test xring_live -- --ignored
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{
    env, fs,
    path::PathBuf,
    process::Command,
    thread,
    time::{Duration, Instant},
};
use velalab_emulator::SensorInput;

#[path = "xring_support/spi.rs"]
mod spi;
mod xring_support;
use xring_support::{Lab, nci_exchange};

// Read the generated GPT independently before giving QEMU the disk.
// Compare every populated partition against its own ZIP entry, including
// the SP image which is loaded by the firmware rather than by -kernel.
fn verify_disk(lab: &Lab, board: &str, ota: &str) -> Result<u64> {
    use crc::{CRC_32_ISO_HDLC, Crc};
    use std::io::{Read, Seek, SeekFrom};
    const CRC: Crc<u32> = Crc::<u32>::new(&CRC_32_ISO_HDLC);
    let path = lab.temp.path().join("instances/xrtest");
    let meta: Value = serde_json::from_slice(&fs::read(path.join("xring.json"))?)?;
    let user = meta["user_offset"].as_u64().context("缺少 eMMC 偏移")?;
    let bytes = meta["user_bytes"].as_u64().context("缺少 eMMC 容量")?;
    let sp = meta["sensor"]["base"].as_u64().context("缺少 SP 向量")?;
    ensure!(user == 4 << 20 && bytes == 4 << 30, "eMMC 容量不符");
    ensure!(
        meta["memory"]["sensor"]["address"] == sp + 0x2200_0000,
        "SP 地址空间错误"
    );
    let mut disk = fs::File::open(path.join("emmc.img"))?;
    ensure!(disk.metadata()?.len() == user + bytes, "eMMC 磁盘大小错误");
    let le = |slice: &[u8], i: usize| u64::from_le_bytes(slice[i..i + 8].try_into().unwrap());
    let last = bytes / 512 - 1;
    let mut gpt = |lba: u64, backup: u64, entries: u64| -> Result<Vec<u8>> {
        let mut h = [0; 512];
        disk.seek(SeekFrom::Start(user + lba * 512))?;
        disk.read_exact(&mut h)?;
        ensure!(
            &h[..8] == b"EFI PART"
                && le(&h, 24) == lba
                && le(&h, 32) == backup
                && le(&h, 72) == entries,
            "GPT LBA {lba} 定位错误"
        );
        let crc = u32::from_le_bytes(h[16..20].try_into()?);
        h[16..20].fill(0);
        ensure!(crc == CRC.checksum(&h[..92]), "GPT 头校验错误");
        let mut table = vec![0; 128 * 128];
        disk.seek(SeekFrom::Start(user + entries * 512))?;
        disk.read_exact(&mut table)?;
        ensure!(
            CRC.checksum(&table).to_le_bytes() == h[88..92],
            "GPT 分区表校验错误"
        );
        Ok(table)
    };
    let table = gpt(1, last, 2)?;
    ensure!(table == gpt(last, 1, last - 32)?, "GPT 主备内容不同");
    let mut zip = zip::ZipArchive::new(fs::File::open(ota)?)?;
    let mut names = std::collections::BTreeSet::new();
    let parts = meta["partitions"].as_array().context("缺少 GPT 分区记录")?;
    let mut next = 34;
    let mut buf = vec![0; 128 * 1024];
    for (i, desc) in table.chunks_exact(128).enumerate() {
        let Some(part) = parts.get(i) else {
            ensure!(desc == [0; 128], "多余的 GPT 条目");
            continue;
        };
        let units: Vec<_> = desc[56..]
            .chunks_exact(2)
            .map(|v| u16::from_le_bytes([v[0], v[1]]))
            .take_while(|&v| v != 0)
            .collect();
        let name = String::from_utf16(&units)?;
        let (start, end) = (le(desc, 32), le(desc, 40));
        ensure!(
            !name.is_empty() && names.insert(name.clone()) && part["name"] == name,
            "GPT 名称错误或重复 {name}"
        );
        ensure!(
            start >= next
                && start <= end
                && end < last - 32
                && part["offset"] == user + start * 512
                && part["bytes"] == (end + 1 - start) * 512,
            "GPT 分区 {name} 越界或重叠"
        );
        next = end + 1;
        let Some(crc) = part["crc32"].as_u64() else {
            continue;
        };
        let file = format!("vela_{name}.bin");
        let root = if board == "o62m" && (name.starts_with("dl_nv_") || name.starts_with("mg_nv")) {
            "c00/"
        } else {
            ""
        };
        let entry = zip.by_name(&format!("{root}{file}"))?;
        ensure!(
            entry.size() <= (end + 1 - start) * 512
                && part["image_bytes"] == entry.size()
                && u64::from(entry.crc32()) == crc,
            "{file} 与分区记录不同"
        );
        if name == "vendor" {
            let expected = if board == "o65m" {
                ["gnss_demo.bin", "hyn_firmware.bin", "D11A06.bin"]
            } else {
                ["gnss_CM4.bin", "hyn_o62m_9217_fw.bin", "sn220tu.cesfwu"]
            };
            for (key, expected) in ["gnss", "touch", "nfc"].into_iter().zip(expected) {
                let info = &meta["peripherals"][key];
                let offset = info["offset"].as_u64().context("缺少外设程序偏移")?;
                let n = info["bytes"].as_u64().context("缺少外设程序长度")?;
                let base = user + start * 512;
                let header_len = (16 + expected.len() + 1).next_multiple_of(16);
                ensure!(
                    info["source"] == expected
                        && (512..=4 << 20).contains(&n)
                        && offset >= base + header_len as u64
                        && offset
                            .checked_add(n)
                            .is_some_and(|end| end <= base + entry.size()),
                    "{key} 来源不符"
                );
                let mut header = vec![0; header_len];
                disk.seek(SeekFrom::Start(offset - header_len as u64))?;
                disk.read_exact(&mut header)?;
                ensure!(
                    header[16..].split(|&b| b == 0).next() == Some(expected.as_bytes())
                        && u64::from(u32::from_be_bytes(header[8..12].try_into()?)) == n,
                    "{key} ROMFS 文件头不符"
                );
                let mut image = vec![0u8; n as usize];
                disk.read_exact(&mut image)?;
                ensure!(
                    image == fs::read(path.join(format!("xring-{key}.bin")))?,
                    "{key} 程序和 vendor 不同"
                );
            }
        }
        disk.seek(SeekFrom::Start(user + start * 512))?;
        let mut input = (&mut disk).take(entry.size());
        let mut digest = CRC.digest();
        while input.limit() != 0 {
            let n = input.read(&mut buf)?;
            ensure!(n != 0, "分区 {name} 被截断");
            digest.update(&buf[..n]);
        }
        ensure!(
            digest.finalize() == entry.crc32(),
            "分区 {name} 与 OTA 内容不同"
        );
    }
    ensure!(
        names.len() == parts.len()
            && ["tee", "ap", "sensor", "ppt", "vendor", "user_data"]
                .iter()
                .all(|k| names.contains(*k)),
        "缺少必要分区"
    );
    Ok(sp)
}

fn exercise(var: &str, board: &str, screen: [u32; 2]) -> Result<()> {
    let lab = Lab::new()?;
    let path = env::var(var).with_context(|| format!("请提供独立测试固件 {var}"))?;
    lab.invoke(&["emulator", "create", board, "xrtest", "--ota", &path])?;
    let sensor_base = verify_disk(&lab, board, &path)?;
    spi::verify(&lab.temp.path().join("instances/xrtest"), board)?;
    let run = (|| -> Result<()> {
        let boot = lab.start()?;
        ensure!(
            boot.device.board == board && boot.panel_visible,
            "未到达 {board} 活动屏幕"
        );
        let panel = &boot.xring;
        ensure!(
            panel.panel_power && panel.panel_reset_n && panel.panel_valid_frame,
            "{board} 缺少面板信号"
        );
        // Development images open on the watchface. A new frame alone could
        // just be a clock tick, so also verify the empty notification center.
        let empty = if board == "o65m" {
            "暂无消息"
        } else {
            "暂无消息通知"
        };
        let tree = lab.drawn_page(Instant::now() + Duration::from_secs(25))?;
        ensure!(
            tree.nodes.iter().any(|v| v.kind == "wfimg")
                && !tree.nodes.iter().any(|v| v.text.as_deref() == Some(empty)),
            "{board} 初始画面不是表盘"
        );
        let before = lab.capture("before.png", screen)?;
        let previous = boot.xring.frames;
        let [w, h] = screen;
        let x = (w / 2).to_string();
        lab.command(&[
            "swipe",
            &x,
            &(h / 12).to_string(),
            &x,
            &(h * 7 / 8).to_string(),
            "--duration",
            "425",
        ])?;
        let until = Instant::now() + Duration::from_secs(30);
        let after = loop {
            thread::sleep(Duration::from_millis(250));
            let s = lab.sample(&boot.session)?;
            if s.xring.frames > previous && s.panel_visible {
                let png = lab.capture("after.png", screen)?;
                if png != before {
                    break s;
                }
            }
            ensure!(Instant::now() < until, "触摸后未读到不同的有效画面");
        };
        let d = &after.xring;
        ensure!(
            [
                d.ap_ticks,
                d.tee_ticks,
                d.hci_commands,
                d.hci_events,
                d.uart_bytes,
                d.frames
            ]
            .into_iter()
            .all(|n| n > 0),
            "{board} 处理器、蓝牙、串口或帧计数未增加，{d:?}"
        );
        ensure!(d.frame_errors == 0, "{board} 有不支持的 DPU 传输");
        let until = Instant::now() + Duration::from_secs(25);
        loop {
            let current = lab.drawn_page(until)?;
            if current
                .nodes
                .iter()
                .any(|v| v.text.as_deref() == Some(empty))
            {
                break;
            }
            ensure!(Instant::now() < until, "{board} 下滑后未打开空通知中心");
            thread::sleep(Duration::from_millis(250));
        }

        // Exercise the worker and the guest sensor driver. A successful
        // qom-set alone does not demonstrate that the guest read anything.
        let device = lab.device()?;
        let rt = &lab.rt;
        ensure!(
            rt.block_on(device.xring_crown(0)).is_err(),
            "零位移应被拒绝"
        );
        ensure!(
            rt.block_on(device.set_sensor(SensorInput::Acceleration([0, i16::MIN, 0])))
                .is_err(),
            "越界加速度应被拒绝"
        );
        ensure!(
            rt.block_on(device.set_sensor(SensorInput::Gyroscope([0, i32::MIN, 0])))
                .is_err(),
            "越界角速度应被拒绝"
        );
        ensure!(
            rt.block_on(device.set_sensor(SensorInput::Magnetic([0, 0, 4_912_001])))
                .is_err(),
            "越界磁场应被拒绝"
        );
        rt.block_on(device.set_sensor(SensorInput::Gyroscope([0, -45000, 12500])))?;
        rt.block_on(device.set_sensor(SensorInput::Magnetic([-27000, 16000, -33000])))?;
        rt.block_on(device.set_sensor(SensorInput::Acceleration([600, -800, 250])))?;
        rt.block_on(device.set_sensor(SensorInput::Light([8000, 2000])))?;
        rt.block_on(device.xring_crown(32))?;
        let until = Instant::now() + Duration::from_secs(12);
        loop {
            let now = lab.sample(&boot.session)?.xring;
            let sampled = now.crown_events == 1 && now.crown_samples == 1;
            let sensor = now.sensor_vtor > 0
                && [
                    now.sensor_ticks,
                    now.sensor_irq_acks,
                    now.imu_reads,
                    now.imu_writes,
                    now.mag_reads,
                    now.mag_writes,
                ]
                .into_iter()
                .all(|n| n > 0);
            let peripherals = now.haptic_ram_bytes > 0 && now.haptic_completed > 0;
            // The SP queries the receiver on a new disk. A later boot
            // can reuse the SP's cache and skip the transaction.
            let receiver = now.gnss_starts > 0 && now.gnss_queries > 0 && now.gnss_rx_bytes > 15;
            if sampled && sensor && peripherals && receiver {
                ensure!(
                    !now.gnss_signal && now.gnss_errors == 0 && now.gnss_samples == 0,
                    "{board} 定位器初始状态异常"
                );
                ensure!(
                    u64::from(now.sensor_vtor) == sensor_base,
                    "{board} 启动的 SP 向量与原厂分区不符"
                );
                ensure!(
                    now.haptic_errors == 0 && now.frame_errors == 0,
                    "{board} 振动或传输报错"
                );
                break;
            }
            ensure!(
                Instant::now() < until,
                "{board} 表冠、传感器核、接收器或振动未活动 {now:?}"
            );
            thread::sleep(Duration::from_millis(250));
        }

        Ok(())
    })();
    let stop = lab.command(&["stop"]);
    run?;
    stop.context("停止临时 XRING 测试实例")?;
    Ok(())
}

#[test]
#[ignore = "requires a public o65m full OTA and XRING build"]
fn redmi_watch_5_esim() -> Result<()> {
    exercise("VELALAB_XRING_O65M", "o65m", [432, 514])
}

#[test]
#[ignore = "requires a public o62m full OTA and XRING build"]
fn watch_s4_anniversary() -> Result<()> {
    exercise("VELALAB_XRING_O62M", "o62m", [466, 466])
}

// Use an independent development disk to exercise the retail brightness
// policy without installing an app.
fn development_sensors(var: &str, board: &str) -> Result<()> {
    let lab = Lab::new()?;
    let path = env::var(var).with_context(|| format!("请提供独立测试固件 {var}"))?;
    lab.invoke(&["emulator", "create", board, "xrtest", "--ota", &path])?;
    let run = (|| -> Result<()> {
        let start = lab.start()?;
        ensure!(
            start.device.board == board && start.device.companion,
            "未创建 {board} 开发设备"
        );
        let device = lab.device()?;
        let rt = &lab.rt;
        let snapshot = || lab.sample(&start.session);
        let baseline = &start.xring;
        let levels = if board == "o65m" {
            (2446, 136)
        } else {
            (136, 1547)
        };
        ensure!(
            baseline.adc_id0 == levels.0 && baseline.adc_id1 == levels.1,
            "{board} 识别电阻采样不符"
        );
        let fix = velalab_emulator::GnssFix {
            latitude_udeg: 12_345_670,
            longitude_udeg: -141_234_560,
            altitude_dm: 567,
            speed_cms: 200,
            course_deci_deg: 600,
        };
        ensure!(
            rt.block_on(
                device.set_sensor(SensorInput::Gnss(Some(velalab_emulator::GnssFix {
                    course_deci_deg: 3600,
                    ..fix
                })))
            )
            .is_err(),
            "航向边界检查未生效"
        );
        rt.block_on(device.set_sensor(SensorInput::Gnss(Some(fix))))?;
        ensure!(snapshot()?.xring.gnss_signal, "未接受模拟卫星输入");
        rt.block_on(device.set_sensor(SensorInput::Gnss(None)))?;
        ensure!(!snapshot()?.xring.gnss_signal, "模拟卫星信号未撤回");
        ensure!(
            !baseline.vbus
                && baseline.vbus_edges == 0
                && baseline.charger_reads > 0
                && baseline.charger_writes > 0,
            "{board} 充电控制器还未初始化"
        );
        ensure!(
            rt.block_on(device.set_sensor(SensorInput::Battery {
                mv: 4500,
                load_ma: 5
            }))
            .is_err()
                && rt
                    .block_on(device.set_sensor(SensorInput::Battery {
                        mv: 4040,
                        load_ma: 601
                    }))
                    .is_err(),
            "电池边界检查未生效"
        );
        ensure!(
            baseline.pvt_input == 258
                && rt
                    .block_on(device.set_sensor(SensorInput::Temperature(1024)))
                    .is_err(),
            "芯片温度传感器未初始化或未校验输入"
        );
        rt.block_on(device.set_sensor(SensorInput::Temperature(320)))?;
        if board == "o62m" {
            ensure!(
                baseline.baro_pa == Some(101325) && baseline.baro_centi_c == Some(2500),
                "S4 缺少气压计默认输入"
            );
            ensure!(
                rt.block_on(device.set_sensor(SensorInput::Barometer {
                    pa: 29999,
                    centi_c: 2300
                }))
                .is_err()
                    && rt
                        .block_on(device.set_sensor(SensorInput::Barometer {
                            pa: 95500,
                            centi_c: 8501
                        }))
                        .is_err(),
                "气压计输入越界"
            );
            rt.block_on(device.set_sensor(SensorInput::Barometer {
                pa: 95500,
                centi_c: 2150,
            }))?;
        } else {
            ensure!(
                baseline.baro_pa.is_none()
                    && baseline.baro_centi_c.is_none()
                    && baseline.baro_reads == 0
                    && baseline.baro_samples == 0
                    && rt
                        .block_on(device.set_sensor(SensorInput::Barometer {
                            pa: 95500,
                            centi_c: 2150
                        }))
                        .is_err(),
                "REDMI 不应挂载 MSPC120"
            );
        }
        rt.block_on(device.set_sensor(SensorInput::Light([32000, 8000])))?;
        ensure!(
            baseline.acceleration_mg == [0, 0, 1000] && baseline.angular_rate_mdps == [0, 0, 0],
            "{board} 初始静置条件错误"
        );
        rt.block_on(device.set_sensor(SensorInput::Motion {
            mg: [600, -800, 250],
            mdps: [0, 1250, -2750],
            nt: [0, 30000, -36000],
        }))?;
        ensure!(
            rt.block_on(device.set_sensor(SensorInput::Motion {
                mg: [50; 3],
                mdps: [0; 3],
                nt: [0, 0, i32::MAX]
            }))
            .is_err(),
            "磁场越界检查未生效"
        );
        let inputs = snapshot()?;
        let d = &inputs.xring;
        ensure!(
            d.acceleration_mg == [600, -800, 250]
                && d.angular_rate_mdps == [0, 1250, -2750]
                && d.magnetic_nt == [0, 30000, -36000],
            "{board} 运动输入未能完整保留"
        );
        // Wait for the guest's own inactivity timer. Under Wine a busy
        // cold boot can advance by less than 5 guest seconds in 35 s.
        let seconds = if cfg!(windows) { 120 } else { 35 };
        let until = Instant::now() + Duration::from_secs(seconds);
        let mut woke = false;
        loop {
            let s = snapshot()?;
            let d = &s.xring;
            if !woke && !d.panel_power && !d.panel_reset_n {
                ensure!(
                    !s.panel_visible && !d.panel_valid_frame,
                    "{board} 关闭供电后仍显示旧帧"
                );
                lab.command(&["wake"])?;
                let awake = snapshot()?;
                let panel = &awake.xring;
                ensure!(
                    awake.panel_visible
                        && panel.panel_power
                        && panel.panel_reset_n
                        && panel.panel_valid_frame
                        && panel.frames > d.frames,
                    "{board} 唤醒后没有重新送帧"
                );
                woke = true;
            }
            let advanced = d.imu_samples > baseline.imu_samples
                && d.imu_fifo_bytes > baseline.imu_fifo_bytes
                && d.light_samples > baseline.light_samples
                && d.light_records > baseline.light_records;
            // ID + 18 trim bytes, operating mode and a complete pressure
            // transfer. Retail firmware may switch the chip off after this.
            let pressure = board != "o62m"
                || (d.baro_reads >= 19
                    && d.baro_writes > 0
                    && d.baro_samples > 0
                    && d.baro_pa == Some(95500)
                    && d.baro_centi_c == Some(2150));
            let temperature =
                d.pvt_input == 320 && d.pvt_last == 320 && d.pvt_reads > baseline.pvt_reads;
            // A read at startup programs ACC_RANGE. The first input
            // configuration frame should cause another read by the SP.
            let range_seen =
                board != "o62m" || (d.imu_config_frames != 0 && d.imu_range_reads >= 2);
            if advanced && pressure && temperature && woke && range_seen && nci_exchange(d, board) {
                ensure!(
                    d.frame_errors == 0 && d.haptic_errors == 0,
                    "{board} 面板或振动控制器报错"
                );
                break;
            }
            ensure!(
                Instant::now() < until,
                "{board} 开发实例未完成休眠唤醒、传感器消费或 NCI 传输，已唤醒={woke}，{d:?}"
            );
            thread::sleep(Duration::from_millis(300));
        }
        // A cable edge alone cannot establish that the AP handled it.
        // Both drivers read their charger and reprogram it after attach.
        let before = snapshot()?;
        let gauge = &before.xring;
        rt.block_on(device.set_sensor(SensorInput::Battery {
            mv: 4010,
            load_ma: 12,
        }))?;
        rt.block_on(device.set_sensor(SensorInput::Power(true)))?;
        rt.block_on(device.set_sensor(SensorInput::Power(true)))?; // same level, no new edge
        let until = Instant::now() + Duration::from_secs(30);
        loop {
            let s = snapshot()?;
            let d = &s.xring;
            ensure!(
                d.vbus && d.vbus_edges == 1 && d.battery_mv == 4010,
                "{board} 接入电源后输入电平不符"
            );
            if d.charger_active
                && d.battery_net_ma < 0
                && d.charger_writes > gauge.charger_writes
                && d.charger_reads > gauge.charger_reads
                && d.battery_in_raw > gauge.battery_in_raw
            {
                break;
            }
            ensure!(Instant::now() < until, "{board} 未见驱动充电响应 {d:?}");
            thread::sleep(Duration::from_millis(300));
        }
        rt.block_on(device.set_sensor(SensorInput::Power(false)))?;
        let s = snapshot()?;
        let d = &s.xring;
        ensure!(
            !d.vbus && d.vbus_edges == 2 && !d.charger_active && d.battery_net_ma == 12,
            "{board} 拔线后应按给定的负载放电"
        );
        Ok(())
    })();
    let stop = lab.command(&["stop"]);
    run?;
    stop.context("停止临时开发设备")?;
    Ok(())
}

#[test]
#[ignore = "requires a public o65m full OTA and XRING build"]
fn redmi_development_sensors() -> Result<()> {
    development_sensors("VELALAB_XRING_O65M", "o65m")
}

#[test]
#[ignore = "requires a public o62m full OTA and XRING build"]
fn anniversary_development_sensors() -> Result<()> {
    development_sensors("VELALAB_XRING_O62M", "o62m")
}

/// The direct machine entry may be used without a Rust-provisioned disk.
/// Check that a malformed mapping or image is rejected *before* any disk
/// is opened. These fixtures contain headers only, no executable firmware.
#[test]
#[ignore = "requires an XRING QEMU build"]
fn direct_qemu_checks_image_ranges() -> Result<()> {
    let qemu =
        PathBuf::from(env::var_os("VELALAB_QEMU").context("需要 VELALAB_QEMU")?).canonicalize()?;
    let dir = tempfile::tempdir()?;
    let entry = |tag: &str, address: u32, capacity: u32| {
        let mut row = [0u8; 32];
        row[..tag.len()].copy_from_slice(tag.as_bytes());
        row[20..24].copy_from_slice(&address.to_le_bytes());
        row[24..28].copy_from_slice(&capacity.to_le_bytes());
        row[28] = 1;
        row
    };
    let vector = |name: &str, base: u32, pc: u32| -> Result<()> {
        let mut data = [0u8; 32];
        data[..4].copy_from_slice(&(base + 256).to_le_bytes());
        data[4..8].copy_from_slice(&pc.to_le_bytes());
        fs::write(dir.path().join(name), data)?;
        Ok(())
    };
    let reject = |map: &[[u8; 32]], why: &str| -> Result<()> {
        fs::write(dir.path().join("vela_mmap.bin"), map.concat())?;
        let out = Command::new(&qemu)
            .current_dir(dir.path())
            .args([
                "-machine",
                "xring-t1,profile=o65m",
                "-nodefaults",
                "-display",
                "none",
                "-S",
                "-kernel",
                "vela_ap.bin",
                "-bios",
                "vela_tee.bin",
            ])
            .output()?;
        let message = String::from_utf8_lossy(&out.stderr);
        ensure!(
            !out.status.success() && message.contains(why),
            "需要错误 {why}，实际收到 {message}"
        );
        Ok(())
    };
    let header = entry("mmap", 0x6000_0000, 4096);
    let ap = entry("ap", 0x6000_2000, 4096);
    let tee = entry("tee", 0x63e0_0000, 4096);
    let overlap = entry("ap", 0x63df_fc00, 4096);
    vector("vela_ap.bin", 0x6000_2000, 0x6000_2008)?;
    vector("vela_tee.bin", 0x73e0_0000, 0x73e0_0021)?;
    reject(&[header, ap, tee, ap], "duplicate ap")?;
    reject(&[header, overlap, tee], "placement")?;
    reject(&[header, ap, tee], "Thumb entry in vela_ap.bin")?;
    vector("vela_ap.bin", 0x6000_2000, 0x6000_2009)?;
    reject(&[header, ap, tee], "Thumb entry in vela_tee.bin")?;
    Ok(())
}

fn packages(lab: &Lab) -> Result<std::collections::BTreeSet<String>> {
    let apps = lab.rt.block_on(lab.device()?.apps())?;
    let mut names = std::collections::BTreeSet::new();
    for app in apps {
        let name = app.package;
        ensure!(names.insert(name.clone()), "重复登记 {name}");
    }
    Ok(names)
}

#[test]
#[ignore = "requires the public 3.110.078 OTA, KeyTrial fixture and local XRING build"]
fn redmi_quickapp_install() -> Result<()> {
    const APP: &str = "org.vela.keytrial";
    const SKIP: [&str; 2] = ["com.watch.qq.vela", "com.vela.minigame.2048"];
    let lab = Lab::new()?;
    let ota = env::var("VELALAB_XRING_O65M")?;
    let rpk = PathBuf::from(
        env::var_os("VELALAB_XRING_KEYTRIAL").context("请设置 VELALAB_XRING_KEYTRIAL")?,
    );
    let rpk = rpk
        .canonicalize()
        .context("请设置 VELALAB_XRING_KEYTRIAL")?;
    let args = |a, b| {
        [
            "emulator",
            "create",
            "o65m@3.110.078",
            "xrtest",
            "--ota",
            ota.as_str(),
            "--skip-preload",
            a,
            "--skip-preload",
            b,
        ]
    };
    let error = lab
        .invoke(&args(SKIP[0], "com.xiaomi.miwear.settings"))
        .unwrap_err();
    ensure!(
        error.to_string().contains("预装快应用包名")
            && !lab.temp.path().join("instances/xrtest").exists(),
        "错误包名未按预期拒绝或残留实例"
    );
    lab.invoke(&args(SKIP[0], SKIP[1]))?;
    let device = lab.device()?;
    let config = device.config();
    ensure!(
        config.board == "o65m" && config.version == "3.110.078",
        "测试需要指定版本"
    );
    verify_disk(&lab, "o65m", &ota)?;
    let run = (|| -> Result<()> {
        lab.start()?;
        let until = Instant::now() + Duration::from_secs(if cfg!(windows) { 900 } else { 300 });
        let mut expected = loop {
            let names = packages(&lab)?;
            ensure!(
                SKIP.iter().all(|n| !names.contains(*n)) && !names.contains(APP),
                "跳过项或 KeyTrial 意外登记"
            );
            if names.len() == 19 && names.contains("com.tencent.wechatrtos") {
                break names;
            }
            ensure!(
                Instant::now() < until && names.len() < 19,
                "预装登记异常，共 {} 项",
                names.len()
            );
            thread::sleep(Duration::from_secs(2));
        };
        // The same complete baseline must survive a reboot before installing.
        lab.command(&["restart"])?;
        lab.command(&["quickapp", "list"])?;
        ensure!(packages(&lab)? == expected, "重启后预装集合发生变化");
        lab.command(&["install", rpk.to_str().context("RPK 路径编码")?])?;
        expected.insert(APP.into());
        ensure!(packages(&lab)? == expected, "未确认第 20 个快应用");
        lab.command(&["quickapp", "launch", APP])?;
        thread::sleep(Duration::from_secs(2));
        lab.command(&["wake"])?;
        let limit = Instant::now() + Duration::from_secs(30);
        loop {
            let tree = lab.drawn_page(limit)?;
            if ["1", "A", "L", "T"]
                .iter()
                .all(|k| tree.nodes.iter().any(|n| n.text.as_deref() == Some(*k)))
            {
                break;
            }
            ensure!(Instant::now() < limit, "未观察到 KeyTrial 键盘");
            thread::sleep(Duration::from_millis(300));
        }
        println!(
            "o65m 3.110.078 | 19 preloads, reboot verified, KeyTrial installed as #20, keyboard observed"
        );
        Ok(())
    })();
    let stop = lab.command(&["stop"]);
    run?;
    stop?;
    Ok(())
}
