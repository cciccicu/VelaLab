//! Read the 4 KiB metadata logs after a BES watch has mounted /misc.
//! littlefs v2.1 can compact the original v2.0 root and insert additional
//! inline files, shifting both factory file IDs. Never rewrite such a log.
//! See littlefs SPEC.md, "Metadata Blocks", "CREATE", "CRC" and "FCRC".
use anyhow::{Context, Result, ensure};
use crc::{CRC_32_ISO_HDLC, Crc};

const CRC: Crc<u32> = Crc::<u32>::new(&CRC_32_ISO_HDLC);
const BLOCK: usize = 4096;

#[derive(Default)]
struct File<'a> {
    name: Option<&'a [u8]>,
    contents: Option<&'a [u8]>,
}

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[..4].try_into().unwrap())
}

pub(super) fn properties(pair: &[u8]) -> Result<&str> {
    ensure!(pair.len() == BLOCK * 2, "LittleFS 根元数据对长度错误");
    let (a, b) = pair.split_at(BLOCK);
    let (ra, rb) = (word(a), word(b));
    ensure!(
        ra.wrapping_add(1) == rb || rb.wrapping_add(1) == ra,
        "LittleFS 根块版本不相邻"
    );
    let text = parse(a)?;
    ensure!(text == parse(b)?, "两个 LittleFS 根块中的工厂属性不一致");
    Ok(text)
}

fn parse(block: &[u8]) -> Result<&str> {
    let mut files = Vec::<File<'_>>::new();
    let mut superblock = false;
    let mut previous = u32::MAX;
    let mut begin = 0;
    let mut pos = 4;
    let mut forward = None;
    while pos < BLOCK {
        if pos == begin && block[pos..].iter().all(|&b| b == 0xff) {
            break;
        }
        let raw = block.get(pos..pos + 4).context("LittleFS 标签不完整")?;
        let tag = u32::from_be_bytes(raw.try_into()?) ^ previous;
        let kind = tag >> 20;
        let id = (tag >> 10 & 0x3ff) as usize;
        let size = (tag & 0x3ff) as usize;
        ensure!(size != 0x3ff, "不支持删除标记");
        let end = pos + 4 + size;
        let data = block.get(pos + 4..end).context("LittleFS 记录越界")?;
        previous = tag;
        ensure!(
            (pos != 4 || kind == 0xff) && (forward.is_none() || matches!(kind, 0x500 | 0x501)),
            "LittleFS 元数据顺序错误"
        );
        match (kind, id) {
            (0xff, 0) if pos == 4 && data == b"littlefs" => {}
            (0x201, 0) if !superblock && size == 24 => {
                ensure!(
                    matches!(word(data), 0x20000 | 0x20001)
                        && data[4..].chunks_exact(4).map(word).eq([
                            4096,
                            64,
                            32,
                            0x7fff_ffff,
                            1022
                        ]),
                    "LittleFS 超级块不是本机型的工厂卷"
                );
                superblock = true;
            }
            // Compaction emits names in order, without CREATE tags.
            (1, 1..) if id <= files.len() + 1 && (1..=32).contains(&size) => {
                if id > files.len() {
                    files.push(File::default());
                }
                ensure!(
                    !data.contains(&0)
                        && !data.contains(&b'/')
                        && !files.iter().any(|f| f.name == Some(data))
                        && files[id - 1].name.is_none(),
                    "LittleFS 文件名异常"
                );
                files[id - 1].name = Some(data);
            }
            (0x401, 1..) if size == 0 && id <= files.len() + 1 => {
                files.insert(id - 1, File::default());
            }
            (0x201, 1..) if id <= files.len() && size <= BLOCK / 8 => {
                ensure!(files[id - 1].name.is_some(), "LittleFS 缺少文件名");
                files[id - 1].contents = Some(data);
            }
            (0x300..=0x3ff, 1..) if id <= files.len() => {} // User attributes.
            (0x5ff, 0x3ff) if size == 8 => {
                // Forward CRC describes the erased program unit at commit
                // time. Later commits may already occupy that unit.
                let n = word(data) as usize;
                ensure!(
                    matches!(n, 256 | 512 | 1024)
                        && word(&data[4..]) == !CRC.checksum(&[0xff; 1024][..n]),
                    "LittleFS FCRC 不匹配"
                );
                forward = Some(n);
            }
            (0x500 | 0x501, 0x3ff) if size >= 4 => {
                ensure!(
                    word(data) == !CRC.checksum(&block[begin..pos + 4])
                        && data[4..].iter().all(|&b| b == 0xff)
                        && end.is_multiple_of(256)
                        && forward.take().is_none_or(|n| end + n <= BLOCK),
                    "LittleFS 提交校验或边界错误"
                );
                previous ^= (kind & 1) << 31;
                begin = end;
            }
            _ => anyhow::bail!("不支持的 LittleFS 工厂卷标签 {kind:#x}"),
        }
        pos = end;
    }
    ensure!(
        pos == begin && superblock && files.iter().all(|f| f.contents.is_some()),
        "LittleFS 元数据提交不完整"
    );
    let find = |name: &[u8]| {
        files
            .iter()
            .find(|f| f.name == Some(name))
            .and_then(|f| f.contents)
            .context("缺少 LittleFS 工厂属性")
    };
    let props = find(b"factory.prop")?;
    ensure!(props == find(b"factory.prop.bkup")?, "工厂属性备份不一致");
    Ok(std::str::from_utf8(props)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provision::nor;

    // Reproduce the S4's first mount. v2.1 compacts both inline files,
    // inserts a third one at ID 1, adds an attribute, then writes data.
    fn pair(text: &[u8], backup: &[u8]) -> Result<Vec<u8>> {
        let mut pair = vec![0xff; 2 * BLOCK];
        nor::littlefs(&mut pair, text, true)?;
        let mut log = 3u32.to_le_bytes().to_vec();
        let mut previous = u32::MAX;
        let mut begin = 0;
        let mut superblock = pair[20..44].to_vec();
        superblock[0] = 1;
        let mut commit = |tags: &[(u32, u32, &[u8])]| {
            let mut append = |kind, id, data: &[u8]| {
                let tag: u32 = (kind << 20) | (id << 10) | data.len() as u32;
                log.extend((previous ^ tag).to_be_bytes());
                log.extend(data);
                previous = tag;
            };
            for &(kind, id, data) in tags {
                append(kind, id, data);
            }
            let end = begin + 1024;
            if end < BLOCK {
                let mut marker = 1024u32.to_le_bytes().to_vec();
                marker.extend((!CRC.checksum(&[0xff; 1024])).to_le_bytes());
                append(0x5ff, 0x3ff, &marker);
            }
            let next = (0x500 << 20) | (0x3ff << 10) | (end - log.len() - 4) as u32;
            log.extend((next ^ previous).to_be_bytes());
            log.extend((!CRC.checksum(&log[begin..])).to_le_bytes());
            log.resize(end, 0xff);
            previous = next;
            begin = end;
        };
        commit(&[
            (0xff, 0, b"littlefs"),
            (1, 1, b"factory.prop"),
            (0x201, 1, text),
            (1, 2, b"factory.prop.bkup"),
            (0x201, 2, backup),
            (0x201, 0, &superblock),
        ]);
        commit(&[(0x401, 1, b""), (1, 1, b"doubat.health"), (0x201, 1, b"")]);
        commit(&[(0x300, 1, &[42; 40])]);
        commit(&[(0x201, 1, &[0; 4])]);
        pair[..BLOCK].copy_from_slice(&log);
        Ok(pair)
    }

    #[test]
    fn read_both_factory_files_after_id_shifts_and_verify_every_commit() -> Result<()> {
        let props = b"test=1\n";
        let mut image = pair(props, props)?;
        let layout = super::super::Layout::from(crate::Model::find("o62")?)?;
        assert_eq!(layout.parse(&image)?, ("test=1\n", [true, true]));
        for pos in [0, 16, 36, 1024, 1038, 2048, 2060, 3078, 3085, BLOCK + 60] {
            image[pos] ^= 1;
            ensure!(properties(&image).is_err(), "未发现错误偏移 {pos}");
            image[pos] ^= 1;
        }
        ensure!(properties(&pair(props, b"test=2\n")?).is_err());
        image[BLOCK..].fill(0xff);
        // The surviving v2.1 log has additional files. The mirror repair
        // path must reject it instead of synthesizing an earlier revision.
        ensure!(layout.parse(&image).is_err());
        Ok(())
    }
}
