//! A freshly formatted UnQLite linear-hash file. The four/eight short records
//! used at first boot fit in a single primary bucket, with no overflow pages.
//! Layout: UnQLite 1.x pager, linear hash header and big-endian lhCell fields.
//! Don't copy a live database: deleted cells can retain unrelated user data.
use anyhow::{Result, ensure};

const PAGE: usize = 4096;
const CELL: usize = 26;

pub(crate) fn database<'a>(
    records: impl IntoIterator<Item = (&'a [u8], &'a [u8])>,
) -> Result<Vec<u8>> {
    let mut bytes = vec![0; PAGE * 3];
    let (file, rest) = bytes.split_at_mut(PAGE);
    let (map, bucket) = rest.split_at_mut(PAGE);
    file[..7].copy_from_slice(b"unqlite");
    file[7..11].copy_from_slice(&0xdb7c2712u32.to_be_bytes());
    file[11..15].copy_from_slice(&0x58210000u32.to_be_bytes()); // DOS date 2024-01-01
    file[15..19].copy_from_slice(&512u32.to_be_bytes());
    file[19..23].copy_from_slice(&(PAGE as u32).to_be_bytes());
    file[23..29].copy_from_slice(b"\0\x04hash");
    map[..4].copy_from_slice(&0xfa782dcbu32.to_be_bytes());
    map[4..8].copy_from_slice(&0x03f523f5u32.to_be_bytes()); // default hash function ID
    map[24..32].copy_from_slice(&1u64.to_be_bytes()); // next split at bucket 1
    map[40..44].copy_from_slice(&1u32.to_be_bytes()); // one mapping: bucket 0 → page 2
    map[52..60].copy_from_slice(&2u64.to_be_bytes());

    let mut previous = 0u16;
    let mut offset = 12;
    for (key, value) in records {
        let end = offset + CELL + key.len() + value.len();
        ensure!(
            !key.is_empty() && key.len() < 256 && end + 4 <= PAGE,
            "初始化数据超出 UnQLite 单页容量"
        );
        let hash = key.iter().fold(5381u32, |h, &c| {
            h.wrapping_mul(33).wrapping_add(u32::from(c))
        });
        let cell = &mut bucket[offset..end];
        cell[..4].copy_from_slice(&hash.to_be_bytes());
        cell[4..8].copy_from_slice(&(key.len() as u32).to_be_bytes());
        cell[8..16].copy_from_slice(&(value.len() as u64).to_be_bytes());
        cell[16..18].copy_from_slice(&previous.to_be_bytes());
        // Bytes 18..26: no overflow. The next offset links back to the last cell.
        cell[CELL..CELL + key.len()].copy_from_slice(key);
        cell[CELL + key.len()..].copy_from_slice(value);
        previous = offset as u16;
        offset = end;
    }
    bucket[..2].copy_from_slice(&previous.to_be_bytes());
    bucket[2..4].copy_from_slice(&(offset as u16).to_be_bytes());
    bucket[offset + 2..offset + 4].copy_from_slice(&((PAGE - offset) as u16).to_be_bytes());
    Ok(bytes)
}
