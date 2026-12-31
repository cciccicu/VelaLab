//! Watch S4 uses 4 KiB LittleFS factory blocks and an exFAT data
//! partition. Its data LBA follows the variable sizes of the ROMFS images.
use super::{
    File, MARKER, Offline, Read, Result, ScreenTimeout, Seek, SeekFrom, ensure, regular, retention,
    transfer,
};
use crate::{Storage, model::Factory, provision::nor};
use std::io::Write;

pub(super) fn copy_partitions(old: &Offline, new: &mut Offline) -> Result<()> {
    let before = old.factory_info()?;
    ensure!(before.roots == [true, true]);
    ensure!(matches!(
        new.device.model.storage,
        Storage::DualNorEmmc { gib: 4, .. }
    ));
    let Factory::LittleFs { offset, .. } = old.device.model.factory else {
        anyhow::bail!("出厂分区格式变化")
    };
    ensure!(offset == 0x3bf000);
    let block = nor::root_block_size(true);
    let start = offset + 2 * block;
    for dir in [&old.device.path, &new.device.path] {
        let mut source = regular(&dir.join("bth-nor.img"))?;
        source.seek(SeekFrom::Start(start as u64))?;
        let mut rest = vec![0; 62 * block];
        source.read_exact(&mut rest)?;
        ensure!(rest.iter().all(|&b| b == 0xff), "工厂卷存在额外文件块");
    }
    transfer(
        &old.device.path,
        &new.device.path,
        "bth-nor.img",
        offset as u64..start as u64,
    )?;
    ensure!(new.factory_info()? == before);
    move_data(old, new)
}

fn move_data(old: &Offline, new: &mut Offline) -> Result<()> {
    let from = old.partition("data")?;
    let to = new.partition("data")?;
    ensure!(
        from.start == 537 << 20
            && to.start == 545 << 20
            && from.bytes == (2 << 30)
            && to.bytes == from.bytes,
        "S4 数据分区范围不匹配"
    );
    eprintln!(
        "S4 2 GiB data at MiB {} -> {}",
        from.start >> 20,
        to.start >> 20
    );
    ensure!(old.files("data")?.read(MARKER, 64)? == b"before update");
    {
        // The fresh target contains the version seed written by initial_data.
        // Preserve the source as-is so the stock app scanner sees the update.
        let firmware = new.device.firmware;
        let config = format!("/{}", firmware.layout.quick_app_config);
        let seed = serde_json::to_vec(&serde_json::json!({"fw.version": firmware.version}))?;
        let mut view = new.files("data")?;
        ensure!(
            view.list("/")?.len() == 1 && view.read(&config, seed.len())? == seed,
            "目标卷初始内容变化"
        );
    }
    let mut source = regular(&old.device.path.join("emmc.img"))?;
    let mut target = File::options()
        .read(true)
        .write(true)
        .open(new.device.path.join("emmc.img"))?;
    const MIB: usize = 1 << 20;
    let mut data = vec![0; MIB];
    let mut scratch = vec![0; MIB];
    for (gate, part, file) in [(old, &from, &mut source), (new, &to, &mut target)] {
        // The tested Bluetooth watch uses no cellular NVRAM. Do not
        // assume the same of a different version, model or used instance.
        let nv = gate.partition("nv")?;
        ensure!(nv.bytes == (32 << 20) && nv.start + nv.bytes == part.start);
        file.seek(SeekFrom::Start(nv.start))?;
        for _ in 0..nv.bytes / MIB as u64 {
            file.read_exact(&mut data)?;
            ensure!(data == scratch, "非空 NV 分区");
        }
        let mut offset = [0; 8];
        file.seek(SeekFrom::Start(part.start + 64))?;
        file.read_exact(&mut offset)?;
        ensure!(offset == [0; 8], "exFAT 分区使用绝对偏移");
        file.seek(SeekFrom::Start(part.start))?;
    }
    for _ in 0..from.bytes / MIB as u64 {
        source.read_exact(&mut data)?;
        target.read_exact(&mut scratch)?;
        if data != scratch {
            target.seek(SeekFrom::Current(-(data.len() as i64)))?;
            target.write_all(&data)?;
        }
    }
    target.sync_all()?;
    drop(target);
    ensure!(new.files("data")?.read(MARKER, 64)? == b"before update");
    Ok(())
}

#[tokio::test]
#[ignore = "needs cached o62 3.101.47 + 3.201.79 OTAs, worker, QEMU and Guest Tools"]
async fn same_board_o62_data_retention_experiment() -> Result<()> {
    retention(
        "o62",
        "3.101.47",
        "3.201.79",
        ScreenTimeout::Milliseconds(5000),
    )
    .await
}
