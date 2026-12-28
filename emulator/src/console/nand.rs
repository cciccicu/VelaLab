//! In-band YAFFS2 tags. Only the newest object names and data chunks are live.
use super::{MAX_BYTES, read_at, word};
use crate::provision::nand::{CHUNK, STRIDE};
use anyhow::{Context, Result, ensure};
use std::{collections::HashMap, fs::File, io::Read};

#[derive(Clone, Copy, PartialOrd, Ord, PartialEq, Eq)]
struct Stamp(u32, u64);

struct Header {
    stamp: Stamp,
    parent: u32,
    kind: u32,
    name: Vec<u8>,
    size: usize,
}

pub(super) fn read(file: &mut File, start: u32) -> Result<Vec<u8>> {
    const BLOCK: usize = 64;
    let mut buf = vec![0; BLOCK * STRIDE];
    let mut headers = HashMap::<u32, Header>::new();
    let mut chunks = Vec::new();
    let end = file.metadata()?.len() / STRIDE as u64;
    for block in (u64::from(start)..end).step_by(BLOCK) {
        // YAFFS writes pages in order within each erase block.
        read_at(file, block * STRIDE as u64, &mut buf[..STRIDE])?;
        if matches!(word(&buf, CHUNK), 0 | u32::MAX) {
            continue;
        }
        file.read_exact(&mut buf[STRIDE..])?;
        for (i, page) in buf.chunks_exact(STRIDE).enumerate() {
            let seq = word(page, CHUNK);
            if matches!(seq, 0 | u32::MAX) {
                break;
            }
            let stamp = Stamp(seq, block + i as u64);
            let id = word(page, CHUNK + 4) & 0x0fff_ffff;
            let key = word(page, CHUNK + 8);
            if key != 0 && key & 0x8000_0000 == 0 {
                chunks.push((id, key as usize - 1, stamp, word(page, CHUNK + 12) as usize));
            } else if headers.get(&id).is_none_or(|h| stamp > h.stamp) {
                let name = page[10..266].split(|&b| b == 0).next().unwrap();
                headers.insert(
                    id,
                    Header {
                        stamp,
                        parent: word(page, 4),
                        kind: word(page, 0),
                        name: name.into(),
                        size: word(page, 292) as usize,
                    },
                );
            }
        }
    }
    let lookup = |parent, kind, name: &[u8]| {
        headers
            .iter()
            .filter(|(_, h)| h.parent == parent && h.kind == kind && h.name == name)
            .max_by_key(|(_, h)| h.stamp)
    };
    let (&dir, _) = lookup(1, 3, b"log").context("固件尚未创建 log 目录")?;
    let (&id, header) = lookup(dir, 1, b"tmp.log").context("固件尚未写入 tmp.log")?;
    let mut size = header.size;
    let mut live = HashMap::new();
    for (object, index, stamp, count) in chunks {
        if object != id {
            continue;
        }
        ensure!(
            count <= CHUNK && index < MAX_BYTES.div_ceil(CHUNK),
            "日志页标签损坏"
        );
        if stamp > header.stamp {
            size = size.max(index * CHUNK + count);
        }
        let value = live.entry(index).or_insert((stamp, count));
        *value = (*value).max((stamp, count));
    }
    ensure!(size <= MAX_BYTES, "固件日志长度异常 {size}");
    let mut data = vec![0; size];
    let mut page = [0; STRIDE];
    for (i, dest) in data.chunks_mut(CHUNK).enumerate() {
        let &(Stamp(seq, position), count) = live.get(&i).context("缺少日志数据页")?;
        read_at(file, position * STRIDE as u64, &mut page)?;
        ensure!(
            count >= dest.len()
                && word(&page, CHUNK) == seq
                && word(&page, CHUNK + 4) == id
                && word(&page, CHUNK + 8) == i as u32 + 1,
            "读取期间日志数据页发生变化或不完整"
        );
        dest.copy_from_slice(&page[..dest.len()]);
    }
    Ok(data)
}
