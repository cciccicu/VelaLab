//! The factory volume is a board-specific littlefs root. Its mounted form
//! can contain additional commits. Only repair the exact generated layout.
mod mounted;
use super::{Offline, regular};
use crate::{Storage, model::Factory, provision::nor};
use anyhow::{Context, Result, ensure};
use std::io::{Read, Seek, SeekFrom, Write};

struct Layout {
    name: &'static str,
    flash_size: usize,
    offset: u64,
    sensor: bool,
    block: usize,
}

impl Layout {
    fn from(model: &crate::Model) -> Result<Self> {
        let Factory::LittleFs { offset, .. } = model.factory else {
            anyhow::bail!("{} 没有 littlefs 工厂卷", model.board)
        };
        let (name, flash_size) = nor::factory_flash(model)?;
        let sensor = matches!(
            model.storage,
            Storage::Emmc { .. } | Storage::DualNorEmmc { .. }
        );
        let block = nor::root_block_size(sensor);
        ensure!(offset + 2 * block <= flash_size, "工厂卷超出 NOR");
        Ok(Self {
            name,
            flash_size,
            offset: offset as u64,
            sensor,
            block,
        })
    }

    fn load(&self, dir: &std::path::Path) -> Result<Vec<u8>> {
        let mut input = regular(&dir.join(self.name))?;
        ensure!(
            input.metadata()?.len() == self.flash_size as u64,
            "工厂 NOR 容量不符"
        );
        input.seek(SeekFrom::Start(self.offset))?;
        let mut pair = vec![0; 2 * self.block];
        input.read_exact(&mut pair)?;
        Ok(pair)
    }

    fn encode(&self, text: &str) -> Result<Vec<u8>> {
        let mut pair = vec![0xff; 2 * self.block];
        nor::littlefs(&mut pair, text.as_bytes(), self.sensor)?;
        Ok(pair)
    }

    fn parse<'a>(&self, pair: &'a [u8]) -> Result<(&'a str, [bool; 2])> {
        ensure!(pair.len() == 2 * self.block, "LittleFS 根元数据对长度错误");
        if self.sensor
            && pair
                .chunks_exact(self.block)
                .all(|page| page.iter().any(|&b| b != 0xff))
        {
            return Ok((mounted::properties(pair)?, [true, true]));
        }
        let mut present = [false; 2];
        let mut props = None;
        for (index, block) in pair.chunks_exact(self.block).enumerate() {
            if !block.iter().all(|&b| b == 0xff) {
                present[index] = true;
                if props.is_none() {
                    props = Some(properties(block)?);
                }
            }
        }
        let text = props.context("工厂卷的两个根元数据块均为空")?;
        // Regeneration checks both revisions, superblock geometry, primary
        // and backup content, XOR tag stream, FCRC (v2.1), CRC and padding.
        let expected = self.encode(text)?;
        for (index, block) in pair.chunks_exact(self.block).enumerate() {
            let start = index * self.block;
            ensure!(
                !present[index] || block == &expected[start..start + self.block],
                "工厂卷校验失败或含额外元数据，保留原状"
            );
        }
        Ok((text, present))
    }
}

fn properties(block: &[u8]) -> Result<&str> {
    // Decode just enough of the tag stream to locate the first inline
    // payload. The entire pair must subsequently match the known layout.
    let mut pos = 4;
    let mut previous = u32::MAX;
    let mut data = &[][..];
    for (kind, id) in [(0x0ff, 0), (0x201, 0), (0x001, 1), (0x201, 1)] {
        let encoded = block.get(pos..pos + 4).context("工厂卷标签不完整")?;
        let tag = u32::from_be_bytes(encoded.try_into()?) ^ previous;
        ensure!(tag >> 10 == (kind << 10) | id, "不支持的工厂卷元数据");
        pos += 4;
        let end = pos + (tag & 0x3ff) as usize;
        data = block.get(pos..end).context("工厂卷记录越界")?;
        pos = end;
        previous = tag;
    }
    Ok(std::str::from_utf8(data)?)
}

/// Only the virtual device identifiers are reported. In particular, do
/// not expose the persistent companion settings in diagnostics.
#[derive(Debug, PartialEq, Eq)]
#[derive(serde::Serialize)]
pub struct FactoryInfo {
    pub did: String,
    pub psn: String,
    pub mac: String,
    pub roots: [bool; 2],
}

fn identify(text: &str, roots: [bool; 2]) -> Result<(FactoryInfo, &str)> {
    let mut rows = text.splitn(4, '\n');
    let mut field = |name: &str| {
        rows.next()
            .and_then(|row| row.strip_prefix(name))
            .context("工厂标识字段不匹配")
    };
    let did = field("ro.factory.did=")?;
    let psn = field("ro.factory.psn=")?;
    let mac = field("ro.factory.mac_bt=")?;
    ensure!(
        did.len() == 9
            && did.bytes().all(|b| b.is_ascii_digit())
            && psn.starts_with("QEMU")
            && psn.bytes().all(|b| b.is_ascii_alphanumeric())
            && mac.len() == 17
            && mac
                .split(':')
                .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit())),
        "工厂标识格式不匹配"
    );
    let rest = rows.next().context("缺少工厂配置")?;
    ensure!(
        !rest.lines().any(|line| line.starts_with("ro.factory.did=")
            || line.starts_with("ro.factory.psn=")
            || line.starts_with("ro.factory.mac_bt=")),
        "工厂标识重复"
    );
    Ok((
        FactoryInfo {
            did: did.into(),
            psn: psn.into(),
            mac: mac.into(),
            roots,
        },
        rest,
    ))
}

impl Offline {
    pub fn factory_info(&self) -> Result<FactoryInfo> {
        let layout = Layout::from(self.device.model)?;
        let pair = layout.load(&self.device.path)?;
        let (text, roots) = layout.parse(&pair)?;
        let (info, _) = identify(text, roots)?;
        ensure!(
            info.mac == self.device.identity().mac,
            "工厂 MAC 与实例不一致"
        );
        Ok(info)
    }

    /// Restore one erased member only. An unfamiliar or inconsistent but
    /// nonempty block might hold newer data, so it must not be overwritten.
    pub fn restore_factory_mirror(&mut self) -> Result<bool> {
        let layout = Layout::from(self.device.model)?;
        let pair = layout.load(&self.device.path)?;
        let (text, roots) = layout.parse(&pair)?;
        let (info, _) = identify(text, roots)?;
        ensure!(
            info.mac == self.device.identity().mac,
            "工厂 MAC 与实例不一致"
        );
        if roots == [true, true] {
            return Ok(false);
        }
        let rebuilt = layout.encode(text)?;
        let start = if roots[0] { layout.block } else { 0 };
        self.edit_image(layout.name, |file| {
            file.seek(SeekFrom::Start(layout.offset + start as u64))?;
            file.write_all(&rebuilt[start..start + layout.block])?;
            Ok(true)
        })
    }
}

impl Offline {
    /// Preserve only the board identity. Firmware defaults and the virtual
    /// companion configuration always come from the fresh import.
    pub(super) fn retain_factory_identity(&self, dir: &std::path::Path) -> Result<()> {
        let old = self.factory_info()?;
        let layout = Layout::from(self.device.model)?;
        let pair = layout.load(dir)?;
        let (text, roots) = layout.parse(&pair)?;
        let (_, rest) = identify(text, roots)?;
        let text = format!(
            "ro.factory.did={}\nro.factory.psn={}\nro.factory.mac_bt={}\n{}",
            old.did, old.psn, old.mac, rest
        );
        let mut file = std::fs::File::options()
            .write(true)
            .open(dir.join(layout.name))?;
        file.seek(SeekFrom::Start(layout.offset))?;
        file.write_all(&layout.encode(&text)?)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::offline::{live, tests::fixture};
    use std::fs;

    #[test]
    fn recover_only_a_missing_mirror_and_preserve_neighbor_bytes() -> Result<()> {
        for board in ["q66", "q63", "n62"] {
            let root = tempfile::tempdir()?;
            let d = fixture(root.path(), board)?;
            let layout = Layout::from(d.model)?;
            let text = "ro.factory.did=150000000\nro.factory.psn=QEMU12345678901234\nro.factory.mac_bt=02:00:00:00:00:01\npersist.test=1\n";
            let mut pair = layout.encode(text)?;
            let mut flash = vec![17; layout.flash_size];
            let offset = layout.offset as usize;
            flash[offset..offset + pair.len()].copy_from_slice(&pair);
            let path = d.path.join(layout.name);
            fs::write(&path, &flash)?;
            let mut service = d.offline()?;
            assert_eq!(service.factory_info()?.roots, [true, true]);
            assert!(!service.restore_factory_mirror()?);
            for i in [0, 1] {
                let mut test = flash.clone();
                let start = offset + i * layout.block;
                test[start..start + layout.block].fill(0xff);
                fs::write(&path, test)?;
                assert!(!service.factory_info()?.roots[i]);
                assert!(service.restore_factory_mirror()?);
                assert_eq!(fs::read(&path)?, flash);
            }
            pair[layout.block + 90] ^= 1;
            flash[offset..offset + pair.len()].copy_from_slice(&pair);
            fs::write(&path, &flash)?;
            assert!(service.restore_factory_mirror().is_err());
            assert_eq!(fs::read(path)?, flash);
        }
        Ok(())
    }

    #[tokio::test]
    #[ignore = "needs q66@4.100.179, a built worker, QEMU and Guest Tools"]
    async fn restored_mirror_preserves_the_factory_identity() -> Result<()> {
        let lab = live::Lab::create("q66", "4.100.179").await?;
        let info = {
            let mut service = lab.device.offline()?;
            let info = service.factory_info()?;
            let layout = Layout::from(lab.device.model)?;
            service.edit_image(layout.name, |file| {
                file.seek(SeekFrom::Start(layout.offset))?;
                file.write_all(&vec![0xff; layout.block])?;
                Ok(())
            })?;
            ensure!(service.restore_factory_mirror()?);
            ensure!(info == service.factory_info()?);
            info
        };
        live::online(&lab.device, async |s| {
            ensure!(!s.watchfaces().await?.is_empty());
            Ok(())
        })
        .await?;
        ensure!(info == lab.device.offline()?.factory_info()?);
        lab.finish()
    }
}
