//! Read-only indexed OTA access. Keep container validation independent
//! from the YAFFS and factory image writers.
use super::{MAX_IMAGE, MAX_NAND, read_entry, text, word};
use anyhow::{Context, Result, ensure};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Cursor, Read},
};
use zip::ZipArchive;

pub(super) fn read(file: File) -> Result<Vec<u8>> {
    let mut raw = Vec::new();
    ensure!(
        file.metadata()?.len() <= MAX_NAND,
        "索引式 OTA 超出 NAND 容量"
    );
    file.take(MAX_NAND + 1).read_to_end(&mut raw)?;
    ensure!(raw.len() as u64 <= MAX_NAND, "索引式 OTA 超出 NAND 容量");
    Ok(raw)
}

pub(super) struct Index<'a> {
    pub version: &'a str,
    inventory: BTreeMap<&'a str, &'a [u8]>,
}

impl<'a> Index<'a> {
    pub fn parse(raw: &'a [u8]) -> Result<Self> {
        ensure!(raw.len() >= 92, "OTA 文件头不完整");
        let start = word(raw, 84);
        let size = word(raw, 88);
        ensure!(start >= 92, "索引与 OTA 文件头重叠");
        let data = raw.get(start..start + size).context("OTA 文件不完整")?;
        ensure!(size >= 212 && data.starts_with(b"ZZZ~"), "OTA 索引损坏");
        let version = text(&data[4..68])?;
        ensure!(text(&raw[4..68])? == version, "OTA 内外层版本不一致");
        let first = word(data, 84);
        ensure!(
            (212..=size).contains(&first) && (first - 84).is_multiple_of(128),
            "OTA 文件表长度无效"
        );
        let mut end = first;
        let entries = data[84..first].chunks_exact(128);
        let count = entries.len();
        let declared = u16::from_le_bytes([data[70], data[71]]);
        ensure!(count == usize::from(declared), "OTA 文件数不一致");
        let mut inventory = BTreeMap::new();
        for entry in entries {
            let path = text(&entry[8..124])?;
            ensure!(
                path.starts_with("/system/") || path.starts_with("/data/ota/"),
                "不支持的索引式 OTA 路径 {path}"
            );
            let (offset, length) = (word(entry, 0), word(entry, 4));
            ensure!(
                offset >= end && length > 0 && offset + length <= size,
                "OTA 文件越界或重叠 {path}"
            );
            end = offset + length;
            ensure!(
                inventory.insert(path, &data[offset..end]).is_none(),
                "OTA 路径重复 {path}"
            );
        }
        Ok(Self { version, inventory })
    }

    pub fn paths(&self) -> impl ExactSizeIterator<Item = &'a str> + '_ {
        self.inventory.keys().copied()
    }

    pub fn ap(&self) -> Result<Vec<u8>> {
        self.extract("/data/ota/app/vela_ap.bin", MAX_IMAGE)
    }

    pub fn extract(&self, path: &str, limit: u64) -> Result<Vec<u8>> {
        let entry = self
            .inventory
            .get(path)
            .with_context(|| format!("全量 OTA 缺少 {path}"))?;
        let mut zip =
            ZipArchive::new(Cursor::new(*entry)).with_context(|| format!("解析 {path}"))?;
        ensure!(zip.len() == 1, "索引项需包含一个文件 {path}");
        let bytes = read_entry(&mut zip, path.rsplit('/').next().unwrap(), limit)?;
        ensure!(!bytes.is_empty(), "OTA 资源为空 {path}");
        Ok(bytes)
    }
}

#[test]
fn app_read_uses_the_validated_named_member_and_enforces_its_limit() -> Result<()> {
    use std::io::Write;
    let mut member = zip::ZipWriter::new(Cursor::new(Vec::new()));
    member.start_file("vela_ap.bin", zip::write::FileOptions::default())?;
    member.write_all(b"example")?;
    let member = member.finish()?.into_inner();
    let mut raw = vec![0; 92 + 212];
    let path = b"/data/ota/app/vela_ap.bin";
    for base in [0, 92] {
        raw[base + 4..base + 7].copy_from_slice(b"1.2");
    }
    raw[..4].copy_from_slice(b"\x60ZZ~");
    raw[84..88].copy_from_slice(&92u32.to_le_bytes());
    raw[88..92].copy_from_slice(&(212 + member.len() as u32).to_le_bytes());
    let inner = &mut raw[92..];
    inner[..4].copy_from_slice(b"ZZZ~");
    inner[70..72].copy_from_slice(&1u16.to_le_bytes());
    inner[84..88].copy_from_slice(&212u32.to_le_bytes());
    inner[88..92].copy_from_slice(&(member.len() as u32).to_le_bytes());
    inner[92..92 + path.len()].copy_from_slice(path);
    raw.extend_from_slice(&member);
    let ota = Index::parse(&raw)?;
    assert_eq!(ota.version, "1.2");
    assert_eq!(ota.ap()?, b"example");
    assert!(ota.extract("/data/ota/app/vela_ap.bin", 6).is_err());
    assert!(ota.extract("/system/vela_ap.bin", MAX_IMAGE).is_err());
    raw[4] = b'2';
    assert!(Index::parse(&raw).is_err());
    Ok(())
}
