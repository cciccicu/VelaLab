//! Band 11 has a YAFFS2 data volume and independent factory / NV regions.
use super::{Offline, Path, Range, Read, Result, Seek, SeekFrom, ensure, regular, transfer};
use crate::{
    Storage,
    model::Factory,
    provision::{
        self,
        nand::{self, STRIDE},
        nor,
    },
};

// Matching /data and facmode alone does not preserve pairing on the NFC
// board. Only transfer the complete NV volume when both APs describe
// the same, consecutive 512-byte-sector ranges. Leave nvflash0 untouched.
const NV: Range<u64> = 0xfe_0000..0x100_0000;

fn verify_band_nor(ap: &[u8]) -> Result<()> {
    let mut expected = [0; 116 * 3];
    for (row, (name, first, len)) in expected.chunks_exact_mut(116).zip([
        ("nvflash0", 32192, 64),
        ("facmode", 32256, 256),
        ("nv", 32512, 256),
    ]) {
        provision::put(row, 0, name.as_bytes());
        provision::words(row, 104, &[first, len, 0]);
    }
    ensure!(
        memchr::memmem::find_iter(ap, &expected).count() == 1,
        "手环 NOR 分区描述变化，停止试验"
    );
    Ok(())
}

fn transfer_band_nv(old: &Path, new: &Path) -> Result<()> {
    for dir in [old, new] {
        let image = regular(&dir.join("vela_ap.bin"))?;
        ensure!(image.metadata()?.len() <= NV.end, "AP 镜像超出 NOR 容量");
        let mut ap = Vec::new();
        image.take(NV.end).read_to_end(&mut ap)?;
        verify_band_nor(&ap)?;
    }
    let mut flash = regular(&new.join("nor.img"))?;
    ensure!(flash.metadata()?.len() == NV.end);
    flash.seek(SeekFrom::Start(NV.start))?;
    let mut bytes = vec![0; (NV.end - NV.start) as usize];
    flash.read_exact(&mut bytes)?;
    ensure!(bytes.iter().all(|&x| x == 0xff), "目标 NV 分区已有数据");
    drop(flash);
    transfer(old, new, "nor.img", NV)
}

#[test]
fn band_nv_requires_unique_consecutive_partition_descriptors() -> Result<()> {
    let mut ap = [0; 116 * 3];
    for (i, (name, start, len)) in [
        ("nvflash0", 0x7dc0u32, 0x40u32),
        ("facmode", 0x7e00, 0x100),
        ("nv", 0x7f00, 0x100),
    ]
    .into_iter()
    .enumerate()
    {
        let row = &mut ap[i * 116..];
        row[..name.len()].copy_from_slice(name.as_bytes());
        row[104..108].copy_from_slice(&start.to_le_bytes());
        row[108..112].copy_from_slice(&len.to_le_bytes());
    }
    verify_band_nor(&ap)?;
    assert!(verify_band_nor(&ap.repeat(2)).is_err());
    for offset in [0, 116 + 104, 232 + 108, 232 + 112] {
        let mut wrong = ap;
        wrong[offset] ^= 1;
        assert!(verify_band_nor(&wrong).is_err());
    }
    Ok(())
}

pub(super) fn copy_partitions(gate: &Offline, target: &mut Offline) -> Result<()> {
    let old = &gate.device;
    let new = &target.device.path;
    let slots = nand::installed(&old.path, old.model.storage)?;
    ensure!(
        matches!(old.model.storage, Storage::Resource { .. })
            && slots == nand::installed(new, old.model.storage)?
            && slots.data == (65536..262144),
        "NAND 分区布局变化，停止试验"
    );
    let at = |page: u32| u64::from(page) * STRIDE as u64;
    transfer(
        &old.path,
        new,
        "nand.img",
        at(slots.data.start)..at(slots.data.end),
    )?;
    let Factory::LittleFs {
        offset,
        persist_board_id: true,
    } = old.model.factory
    else {
        anyhow::bail!("出厂分区格式变化")
    };
    ensure!(offset == 0xfc0000 && gate.factory_info()?.roots == [true, true]);
    let end = offset + 2 * nor::root_block_size(false);
    transfer(&old.path, new, "nor.img", offset as u64..end as u64)?;
    transfer_band_nv(&old.path, new)?;
    ensure!(target.factory_info()? == gate.factory_info()?);
    Ok(())
}
