//! Firmware data inventories for the two ZIP layouts. Compare the byte
//! streams we actually write with the package's own metadata. These legacy
//! checksums detect incomplete/mixed files; they do not authenticate an OTA.
use super::{AP, MAX_IMAGE, nand, read_entry};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use md5::{Digest, Md5};
use serde::Deserialize;
use sha1::Sha1;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{Read, Write},
    path::Path,
};
use zip::{ZipArchive, read::ZipFile};

/// A ROMFS superblock covers the first 512 bytes (or the whole filesystem
/// for smaller volumes). The image in the container can have trailing padding.
pub(crate) fn romfs(name: &str, size: u64, header: &[u8]) -> Result<()> {
    ensure!(
        header.len() >= 16 && header.starts_with(b"-rom1fs-"),
        "{name} 缺少 ROMFS 文件头"
    );
    let length = u32::from_be_bytes(header[8..12].try_into()?) as u64;
    ensure!(
        (32..=size).contains(&length) && length.is_multiple_of(16),
        "{name} 的 ROMFS 大小 {length} 与镜像长度 {size} 不符"
    );
    let block = header
        .get(..length.min(512) as usize)
        .context("ROMFS 文件头不完整")?;
    let mut sum = 0u32;
    for bytes in block.chunks_exact(4) {
        sum = sum.wrapping_add(u32::from_be_bytes(bytes.try_into()?));
    }
    ensure!(sum == 0, "{name} 的 ROMFS 文件头校验失败");
    Ok(())
}

#[derive(Deserialize)]
struct Manifest {
    magic_string: String,
    sw_version: String,
    firmware_type: String,
    sections: Vec<Section>,
}

#[derive(Deserialize)]
struct Section {
    section_type: String,
    location_path: String,
    update_way: String,
    md5sum: String,
}

// Both supported ota.json profiles mount these nine named volumes, plus
// /system/version. A non-empty collection alone does not make a full OTA.
const RESOURCES: &[&str] = &[
    "app.bin",
    "font.bin",
    "i18n.bin",
    "misc.bin",
    "quickapp.bin",
    "recovery.bin",
    "system.bin",
    "vendor.bin",
    "version",
    "watchface.bin",
];

pub(super) fn yaffs(
    zip: &mut ZipArchive<File>,
    magic: &str,
    version: &str,
    ap: &[u8],
    dir: &Path,
    pages: u32,
) -> Result<(usize, u32)> {
    let manifest: Manifest = serde_json::from_slice(&read_entry(zip, "ota.json", 1 << 20)?)
        .context("无法解析全量包 ota.json")?;
    ensure!(
        manifest.firmware_type == "all"
            && manifest.magic_string == magic
            && manifest.sw_version == version,
        "ota.json 和 AP 不匹配或并非全量包"
    );
    let mut remaining = u64::from(pages) * 2048;
    let mut files = BTreeMap::new();
    let mut paths = BTreeSet::new();
    for section in &manifest.sections {
        let name = section.location_path.as_str();
        ensure!(paths.insert(name), "ota.json 条目重复 {name}");
        ensure!(section.update_way == "all", "{name} 并非全量更新");
        let check = |data: &[u8]| -> Result<()> {
            ensure!(!data.is_empty(), "OTA 文件为空 {name}");
            ensure!(
                section
                    .md5sum
                    .eq_ignore_ascii_case(&hex::encode(Md5::digest(data))),
                "{name} 与 ota.json 的校验值不符"
            );
            Ok(())
        };
        match (section.section_type.as_str(), name) {
            ("main_app", AP) => check(ap)?,
            ("main_bootloader", "vela_ota.bin") => check(&read_entry(zip, name, MAX_IMAGE)?)?,
            ("main_res", name) if RESOURCES.contains(&name) => {
                let bytes = read_entry(zip, name, remaining)?;
                if name.ends_with(".bin") {
                    romfs(name, bytes.len() as u64, &bytes)?;
                }
                check(&bytes)?;
                remaining -= bytes.len() as u64;
                files.insert(name, bytes);
            }
            _ => anyhow::bail!("ota.json 分区与文件名不匹配 {name}"),
        }
    }
    for name in [AP, "vela_ota.bin"].iter().chain(RESOURCES) {
        ensure!(paths.contains(name), "ota.json 缺少全量包条目 {name}");
    }
    Ok((files.len(), nand::yaffs(dir, &files, pages)?))
}

/// Newer boards ship a JAR-style inventory instead of ota.json. Entries
/// in these manifests use short, single-line names and SHA1-Digest fields.
pub(super) struct Images(BTreeMap<String, [u8; 20]>);

impl Images {
    pub fn load(zip: &mut ZipArchive<File>, ap: &[u8]) -> Result<Self> {
        let text = String::from_utf8(read_entry(zip, "META-INF/MANIFEST.MF", 1 << 20)?)?;
        let images = Self::parse(&text)?;
        let expected = images.digest(AP)?;
        ensure!(
            <[u8; 20]>::from(Sha1::digest(ap)) == expected,
            "AP 与 MANIFEST.MF 校验值不符"
        );
        Ok(images)
    }

    fn parse(text: &str) -> Result<Self> {
        let mut sections = text.replace("\r\n", "\n");
        // A final blank line is optional.
        sections.truncate(sections.trim_end().len());
        let mut sections = sections.split("\n\n");
        ensure!(
            sections.next().and_then(|s| s.lines().next()) == Some("Manifest-Version: 1.0"),
            "MANIFEST.MF 格式不匹配"
        );
        let mut hashes = BTreeMap::new();
        for section in sections {
            let mut lines = section.lines();
            let name = lines
                .next()
                .and_then(|l| l.strip_prefix("Name: "))
                .filter(|s| !s.is_empty())
                .context("MANIFEST.MF 缺少文件名")?;
            let value = lines
                .next()
                .and_then(|l| l.strip_prefix("SHA1-Digest: "))
                .with_context(|| format!("MANIFEST.MF 缺少 {name} 的校验值"))?;
            let digest: [u8; 20] = STANDARD
                .decode(value)?
                .try_into()
                .ok()
                .context("SHA1-Digest 长度错误")?;
            ensure!(
                lines.next().is_none() && hashes.insert(name.to_owned(), digest).is_none(),
                "MANIFEST.MF 条目重复或无效 {name}"
            );
        }
        Ok(Self(hashes))
    }

    fn digest(&self, name: &str) -> Result<[u8; 20]> {
        self.0
            .get(name)
            .copied()
            .with_context(|| format!("MANIFEST.MF 缺少 {name}"))
    }

    pub fn open<'a>(
        &self,
        zip: &'a mut ZipArchive<File>,
        name: &str,
        max: u64,
    ) -> Result<Image<'a>> {
        let expected = self.digest(name)?;
        let file = zip
            .by_name(name)
            .with_context(|| format!("全量包缺少 {name}"))?;
        ensure!((1..=max).contains(&file.size()), "{name} 超出容量或为空");
        Ok(Image {
            file,
            hash: Sha1::new(),
            expected,
        })
    }
}

/// Stream large NAND/eMMC entries once, without allocating a partition-sized
/// buffer or verifying a different copy from the one being written.
pub(super) struct Image<'a> {
    file: ZipFile<'a>,
    hash: Sha1,
    expected: [u8; 20],
}

impl Image<'_> {
    pub fn size(&self) -> u64 {
        self.file.size()
    }

    pub fn read_exact(&mut self, buf: &mut [u8]) -> Result<()> {
        self.file
            .read_exact(buf)
            .with_context(|| format!("读取分区 {}", self.file.name()))?;
        self.hash.update(&*buf);
        Ok(())
    }

    pub fn finish(mut self) -> Result<()> {
        // This extra read also checks the ZIP member CRC.
        ensure!(
            self.file.read(&mut [0])? == 0,
            "分区长度不符 {}",
            self.file.name()
        );
        ensure!(
            <[u8; 20]>::from(self.hash.finalize()) == self.expected,
            "{} 与 MANIFEST.MF 校验值不符",
            self.file.name()
        );
        Ok(())
    }

    pub fn copy_to(mut self, dest: &mut impl Write, volume: bool) -> Result<()> {
        let mut buf = vec![0; 64 << 10];
        let mut left = self.size();
        while left > 0 {
            let chunk = &mut buf[..left.min(64 << 10) as usize];
            self.read_exact(chunk)?;
            if volume && left == self.size() {
                romfs(self.file.name(), left, chunk)?;
            }
            dest.write_all(chunk)?;
            left -= chunk.len() as u64;
        }
        self.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Seek, SeekFrom};
    use zip::{ZipWriter, write::FileOptions};

    #[test]
    fn romfs_length_checksum_and_padding() -> Result<()> {
        let mut data = [0u8; 1024];
        data[..8].copy_from_slice(b"-rom1fs-");
        data[8..12].copy_from_slice(&32u32.to_be_bytes());
        data[16..21].copy_from_slice(b"store");
        let mut sum = 0u32;
        for c in data[..32].chunks_exact(4) {
            sum = sum.wrapping_add(u32::from_be_bytes(c.try_into()?));
        }
        data[12..16].copy_from_slice(&sum.wrapping_neg().to_be_bytes());
        data[32..].fill(0xff);
        romfs("store", 1024, &data)?;
        assert!(romfs("store", 8, &data[..8]).is_err());
        assert!(romfs("store", 30, &data).is_err());
        data[22] ^= 1;
        assert!(romfs("store", 1024, &data).is_err());
        Ok(())
    }

    #[test]
    fn unused_parts_are_required_for_full_updates() -> Result<()> {
        let mut zip = ZipWriter::new(tempfile::tempfile()?);
        let mut manifest = String::from("Manifest-Version: 1.0\n\n");
        for name in [AP, "ota.sh", "vela_ota.bin", "vela_bl2.bin"] {
            zip.start_file(name, FileOptions::default())?;
            zip.write_all(name.as_bytes())?;
            let digest = STANDARD.encode(Sha1::digest(name.as_bytes()));
            manifest.push_str(&format!("Name: {name}\nSHA1-Digest: {digest}\n\n"));
        }
        zip.start_file("META-INF/MANIFEST.MF", FileOptions::default())?;
        zip.write_all(manifest.as_bytes())?;
        let mut zip = ZipArchive::new(zip.finish()?)?;
        let dir = tempfile::tempdir()?;
        let images = Images::load(&mut zip, AP.as_bytes())?;
        super::super::install_auxiliary(
            dir.path(),
            &mut zip,
            &images,
            crate::Model::select("p67", None)?,
        )?;
        let result = super::super::install_auxiliary(
            dir.path(),
            &mut zip,
            &images,
            crate::Model::select("p65", None)?,
        );
        assert!(matches!(result, Err(e) if e.to_string().contains("vela_audio.bin")));
        Ok(())
    }

    #[test]
    fn watch_audio_is_verified_before_writing_its_partition() -> Result<()> {
        const NAME: &str = "vela_audio.bin";
        const AUDIO: &[u8] = b"\x1c\xec\x57\xbe\0CHIP=best1502p\nCHIP_ROLE=CP\n";
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("nor.img");
        let mut flash = File::create(&path)?;
        flash.set_len(16 << 20)?;
        flash.seek(SeekFrom::Start(0xcf_ffff))?;
        flash.write_all(&[0xa5; AUDIO.len() + 2])?;
        drop(flash);
        let write = |data: &[u8], expected: &[u8]| -> Result<()> {
            let mut archive = ZipWriter::new(tempfile::tempfile()?);
            archive.start_file(NAME, FileOptions::default())?;
            archive.write_all(data)?;
            let mut zip = ZipArchive::new(archive.finish()?)?;
            let images = Images(BTreeMap::from([(
                NAME.into(),
                Sha1::digest(expected).into(),
            )]));
            let member = images.open(&mut zip, NAME, super::super::nor::WATCH_AUDIO_SIZE)?;
            super::super::nor::watch_audio(dir.path(), member)
        };
        let read = || -> Result<_> {
            let mut flash = File::open(&path)?;
            let mut bytes = [0; AUDIO.len() + 2];
            flash.seek(SeekFrom::Start(0xcf_ffff))?;
            flash.read_exact(&mut bytes)?;
            Ok(bytes)
        };

        assert!(write(AUDIO, b"wrong digest").is_err());
        assert!(write(&AUDIO[4..], &AUDIO[4..]).is_err());
        assert!(write(&AUDIO[..16], &AUDIO[..16]).is_err());
        assert_eq!(read()?, [0xa5; AUDIO.len() + 2]);
        write(AUDIO, AUDIO)?;
        assert_eq!(&read()?, &[&[0xa5], AUDIO, &[0xa5]].concat()[..]);
        Ok(())
    }

    #[test]
    fn streamed_member_must_match_inventory_even_with_valid_zip_crc() -> Result<()> {
        let body = vec![42; 70_000];
        let digest = STANDARD.encode(Sha1::digest(&body));
        let entry = format!("Name: data.bin\r\nSHA1-Digest: {digest}\r\n\r\n");
        let manifest = format!("Manifest-Version: 1.0\r\n\r\n{entry}");
        assert!(Images::parse(&format!("{manifest}{entry}")).is_err());
        assert!(Images::parse(&manifest.replace(&digest, "AQID")).is_err());
        let images = Images::parse(&manifest)?;
        assert!(images.digest("other.bin").is_err());
        for tamper in [false, true] {
            let mut archive = ZipWriter::new(tempfile::tempfile()?);
            archive.start_file("data.bin", FileOptions::default())?;
            let mut bytes = body.clone();
            if tamper {
                bytes[69999] ^= 1;
            }
            archive.write_all(&bytes)?;
            let mut zip = ZipArchive::new(archive.finish()?)?;
            assert!(images.open(&mut zip, "data.bin", 4096).is_err());
            let member = images.open(&mut zip, "data.bin", MAX_IMAGE)?;
            let mut output = tempfile::tempfile()?;
            assert_eq!(member.copy_to(&mut output, false).is_ok(), !tamper);
            if !tamper {
                output.seek(SeekFrom::Start(0))?;
                let mut copied = vec![];
                output.read_to_end(&mut copied)?;
                assert_eq!(copied, body);
            }
        }
        Ok(())
    }
}
