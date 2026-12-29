//! Quick-app data only. Never traverse the code directory or the global
//! installer index. Archives have one explicit package and portable UTF-8
//! names. An archive name never becomes a host path.
use super::{Client, Device, GuestError, files::path_bytes};
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Read},
    path::Path,
};
use tempfile::{NamedTempFile, TempDir};
use zip::{ZipArchive, ZipWriter, write::FileOptions};

// Both observed installers use the same package-relative layout. Some
// place app/, files/ and cache/ directly under /data. Their system database
// still lives under /data/quickapp. Resolve the installed package, not the
// board name or the mere presence of either directory.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct AppLayout(&'static str);
pub(super) const NESTED: AppLayout = AppLayout("/data/quickapp");
const FLAT: AppLayout = AppLayout("/data");
const AREAS: [&str; 6] = ["files", "file", "cache", "tmp", "mass", "system"];

#[derive(Serialize, Debug)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct GuestAppData {
    pub package: String,
    pub pid: Option<u32>,
    pub program: String,
    pub directories: Vec<String>,
}
#[derive(Default, Serialize, Debug)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct GuestDataTransfer {
    pub files: usize,
    pub directories: usize,
    pub bytes: u64,
}

impl AppLayout {
    pub(super) fn program(self, package: &str) -> Result<String> {
        ensure!(!package.contains(['/', '\\']), "无效的快应用包名");
        let dir = format!("{}/app/{package}", self.0);
        path_bytes(&dir)?;
        Ok(dir)
    }

    fn base(self, area: &str) -> &'static str {
        if area == "system" { NESTED.0 } else { self.0 }
    }

    // Preserve the same ZIP paths across both layouts.
    fn remote(self, package: &str, name: &str) -> Result<String> {
        let (area, tail) = name.split_at(name.find('/').unwrap_or(name.len()));
        ensure!(
            AREAS.contains(&area) && !name.contains('\\') && !package.contains(['/', '\\']),
            "无效的快应用数据路径 {name}"
        );
        let path = format!("{}/{area}/{package}{tail}", self.base(area));
        path_bytes(&path)?;
        Ok(path)
    }
}

struct Entry {
    name: String,
    dir: bool,
}

impl Client {
    // Do not mistake a link, another application's files or an I/O error
    // for a missing directory.
    async fn has_directory(&mut self, parent: &str, name: &str) -> Result<bool> {
        let entries = self.list(parent).await?;
        let Some(entry) = entries.iter().find(|e| e.name == name) else {
            return Ok(false);
        };
        ensure!(entry.kind == 4, "{parent}/{name} 不是目录");
        Ok(true)
    }

    pub(super) async fn app_layout(&mut self, package: &str) -> Result<AppLayout> {
        NESTED.program(package)?;
        let mut found = None;
        for layout in [NESTED, FLAT] {
            if layout == NESTED && !self.has_directory("/data", "quickapp").await? {
                continue;
            }
            if self.has_directory(layout.0, "app").await?
                && self
                    .has_directory(&format!("{}/app", layout.0), package)
                    .await?
            {
                ensure!(
                    found.is_none(),
                    "{package} 有多个程序目录，无法确定数据位置"
                );
                found = Some(layout);
            }
        }
        found.with_context(|| format!("未找到 {package} 的程序目录"))
    }

    async fn data_areas(&mut self, layout: AppLayout, package: &str) -> Result<Vec<Entry>> {
        let mut out = Vec::new();
        for base in [FLAT.0, NESTED.0] {
            if base == FLAT.0 && layout == NESTED {
                continue;
            }
            if base == NESTED.0 && !self.has_directory("/data", "quickapp").await? {
                continue;
            }
            for row in self.list(base).await? {
                if !AREAS.contains(&row.name.as_str()) || layout.base(&row.name) != base {
                    continue;
                }
                ensure!(row.kind == 4, "{base}/{} 不是目录", row.name);
                if self
                    .has_directory(&format!("{base}/{}", row.name), package)
                    .await?
                {
                    out.push(Entry {
                        name: row.name,
                        dir: true,
                    });
                }
            }
        }
        Ok(out)
    }
    async fn require_idle(&mut self, package: &str) -> Result<()> {
        ensure!(
            self.app_pid(package).await?.is_none(),
            "{package} 正在运行，请先退出以免读写不一致"
        );
        Ok(())
    }
    async fn data_tree(&mut self, layout: AppLayout, package: &str) -> Result<Vec<Entry>> {
        self.require_idle(package).await?;
        let mut entries = self.data_areas(layout, package).await?;
        // Parent before child for backup, reverse for deletion. Reject
        // links, devices and unknown types before deleting anything.
        let mut i = 0;
        while i < entries.len() {
            if entries[i].dir {
                let dir = layout.remote(package, &entries[i].name)?;
                for item in self.list(&dir).await? {
                    ensure!(
                        matches!(item.kind, 4 | 8),
                        "不处理链接或特殊文件 {dir}/{}",
                        item.name
                    );
                    let name = format!("{}/{}", entries[i].name, item.name);
                    layout.remote(package, &name)?;
                    entries.push(Entry {
                        name,
                        dir: item.kind == 4,
                    });
                }
            }
            i += 1;
        }
        Ok(entries)
    }
}

impl Device {
    async fn data_client(&self, package: &str) -> Result<(Client, AppLayout)> {
        NESTED.program(package)?;
        self.installed(package).await?;
        let mut c = self.guest().await?;
        let layout = c.app_layout(package).await?;
        Ok((c, layout))
    }

    pub async fn guest_app_data(&self, package: &str) -> Result<GuestAppData> {
        let (mut c, layout) = self.data_client(package).await?;
        Ok(GuestAppData {
            package: package.to_owned(),
            pid: c.app_pid(package).await?,
            program: layout.program(package)?,
            directories: c
                .data_areas(layout, package)
                .await?
                .into_iter()
                .map(|e| layout.remote(package, &e.name))
                .collect::<Result<_>>()?,
        })
    }

    pub async fn guest_export_data(
        &self,
        package: &str,
        output: &Path,
    ) -> Result<GuestDataTransfer> {
        let output = std::path::absolute(output)?;
        ensure!(!output.try_exists()?, "导出路径已存在 {}", output.display());
        let mut tmp = NamedTempFile::new_in(output.parent().context("导出路径无效")?)?;
        let (mut c, layout) = self.data_client(package).await?;
        let entries = c.data_tree(layout, package).await?;
        ensure!(!entries.is_empty(), "应用还没有数据目录");
        let mut stats = GuestDataTransfer::default();
        let mut archive = ZipWriter::new(&mut tmp);
        let options = FileOptions::default();
        for entry in entries {
            let name = format!("{package}/{}", entry.name);
            if entry.dir {
                archive.add_directory(name, options)?;
                stats.directories += 1;
            } else {
                archive.start_file(name, options)?;
                let path = layout.remote(package, &entry.name)?;
                stats.bytes += c
                    .download(&path, &mut archive)
                    .await
                    .with_context(|| path)?;
                stats.files += 1;
            }
        }
        c.require_idle(package).await?;
        archive.finish()?;
        drop(archive);
        tmp.persist_noclobber(output)?;
        Ok(stats)
    }

    pub async fn guest_clear_data(&self, package: &str) -> Result<usize> {
        let (mut c, layout) = self.data_client(package).await?;
        let files = c.data_tree(layout, package).await?;
        c.require_idle(package).await?;
        for entry in files.iter().rev() {
            let path = layout.remote(package, &entry.name)?;
            c.remove(&path)
                .await
                .with_context(|| format!("清理在 {path} 中断，之前的删除已生效"))?;
        }
        Ok(files.len())
    }

    pub async fn guest_import_data(
        &self,
        package: &str,
        archive: &Path,
    ) -> Result<GuestDataTransfer> {
        let available = self.guest_storage("/data").await?.available_bytes;
        let path = archive.to_path_buf();
        let pkg = package.to_owned();
        let (tmp, entries) =
            tokio::task::spawn_blocking(move || unpack(&pkg, &path, available)).await??;
        let (mut c, layout) = self.data_client(package).await?;
        let existing = c.data_tree(layout, package).await?;
        ensure!(
            existing.iter().all(|e| e.dir),
            "应用已有数据，请先导出并明确清理后再导入"
        );
        let mut stats = GuestDataTransfer::default();
        c.require_idle(package).await?;
        for (name, file) in entries {
            let dest = layout.remote(package, &name)?;
            if let Some((i, size)) = file {
                let input = File::open(tmp.path().join(i.to_string()))?;
                c.upload(input, size, &dest, false)
                    .await
                    .with_context(|| format!("导入在 {dest} 中断，之前的写入已生效"))?;
                stats.bytes += u64::from(size);
                stats.files += 1;
            } else {
                if !name.contains('/') {
                    let base = layout.base(&name);
                    if base == NESTED.0 && !c.has_directory("/data", "quickapp").await? {
                        c.mkdir(base).await?;
                    }
                    if !c.has_directory(base, &name).await? {
                        c.mkdir(&format!("{base}/{name}")).await?;
                    }
                }
                if !existing.iter().any(|v| v.name == name) {
                    c.mkdir(&dest)
                        .await
                        .with_context(|| format!("创建 {dest} 失败，之前的写入已生效"))?;
                }
                stats.directories += 1;
            }
        }
        Ok(stats)
    }
}

// Validate the whole package and CRCs before the first VFS mutation.
// Index-only temporary files also avoid path aliasing on Windows.
type Contents = BTreeMap<String, Option<(usize, u32)>>;
fn unpack(package: &str, path: &Path, mut available: u64) -> Result<(TempDir, Contents)> {
    let mut zip = ZipArchive::new(File::open(path)?)?;
    let tmp = tempfile::tempdir()?;
    let mut files = Contents::new();
    for i in 0..zip.len() {
        let f = zip.by_index(i)?;
        let name = std::str::from_utf8(f.name_raw())?
            .strip_prefix(&format!("{package}/"))
            .context("备份包名不匹配")?;
        let name = name.strip_suffix('/').unwrap_or(name).to_owned();
        // The longest supported root bounds paths in both layouts.
        NESTED.remote(package, &name)?;
        let mode = f.unix_mode().unwrap_or(0) & 0xf000;
        let file = if f.is_dir() {
            ensure!(
                matches!(mode, 0 | 0x4000) && f.size() == 0,
                "备份目录类型无效"
            );
            None
        } else {
            ensure!(
                matches!(mode, 0 | 0x8000) && name.contains('/'),
                "备份包含非数据文件 {name}"
            );
            let size = u32::try_from(f.size())?;
            available = available
                .checked_sub(u64::from(size))
                .context(GuestError(-28))?;
            let mut output = File::create_new(tmp.path().join(i.to_string()))?;
            let n = io::copy(&mut f.take(u64::from(size) + 1), &mut output)?;
            ensure!(n == u64::from(size), "备份文件长度不符 {name}");
            Some((i, size))
        };
        ensure!(files.insert(name, file).is_none(), "备份含重复项");
    }
    ensure!(!files.is_empty(), "空备份");
    for name in files.keys() {
        if let Some((dir, _)) = name.rsplit_once('/')
            && !matches!(files.get(dir), Some(None))
        {
            bail!("备份缺少父目录 {dir}")
        }
    }
    Ok((tmp, files))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restore_is_package_scoped() -> Result<()> {
        assert_eq!(
            NESTED.remote("a.b", "files/中文/1")?,
            "/data/quickapp/files/a.b/中文/1"
        );
        assert_eq!(FLAT.program("a.b")?, "/data/app/a.b");
        assert_eq!(FLAT.remote("a.b", "files/中文")?, "/data/files/a.b/中文");
        assert_eq!(
            FLAT.remote("a.b", "system/usr.db")?,
            "/data/quickapp/system/a.b/usr.db"
        );
        for name in [
            "app/main.js",
            "apps.json",
            "tmp/../app",
            "files//abc",
            "files/./a",
            "cache/a\\b",
            "system/",
        ] {
            assert!(NESTED.remote("a.b", name).is_err());
            assert!(FLAT.remote("a.b", name).is_err());
        }
        assert!(NESTED.remote("..", "files/test").is_err());
        assert!(NESTED.remote("a/b", "files").is_err());
        Ok(())
    }

    #[test]
    fn validate_entire_archive_before_import() -> Result<()> {
        use std::io::Write;
        let mut tmp = NamedTempFile::new()?;
        let mut zip = ZipWriter::new(&mut tmp);
        let opt = FileOptions::default();
        zip.add_directory("demo.a/files", opt)?;
        zip.start_file("demo.a/files/空 白", opt)?;
        zip.write_all(b"\0\xff\x81")?;
        zip.finish()?;
        drop(zip);
        let (staging, entries) = unpack("demo.a", tmp.path(), 3)?;
        assert_eq!(entries.len(), 2);
        assert_eq!(std::fs::read(staging.path().join("1"))?, b"\0\xff\x81");
        assert!(unpack("demo.b", tmp.path(), 3).is_err());
        let no_space = unpack("demo.a", tmp.path(), 2).unwrap_err();
        assert_eq!(no_space.downcast_ref::<GuestError>().unwrap().0, -28);
        for name in [
            "demo.a/app/main",
            "demo.a/cache/../app",
            "demo.a/cache/missing/1",
            "bad/files/x",
        ] {
            let mut tmp = NamedTempFile::new()?;
            let mut zip = ZipWriter::new(&mut tmp);
            zip.start_file(name, opt)?;
            zip.finish()?;
            drop(zip);
            assert!(unpack("demo.a", tmp.path(), 3).is_err());
        }
        Ok(())
    }
}
