//! Installed program locations and per-package data. Archives exclude
//! program files and the global installer index. Use portable UTF-8
//! names. An archive name never becomes a host path.
use super::{Client, GuestError, Session, files::path_bytes};
use crate::{App, ErrorCode};
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashSet},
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

pub(super) fn validate_package(package: &str) -> Result<()> {
    super::files::validate_relative(package)?;
    ensure!(
        !package.contains(['/', '\\']),
        ErrorCode::InvalidArgument.with_message("无效的快应用包名")
    );
    Ok(())
}

impl AppLayout {
    pub(super) fn program(self, package: &str) -> Result<String> {
        validate_package(package)?;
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

    async fn program_dirs(&mut self, filter: Option<&str>) -> Result<Vec<(AppLayout, String)>> {
        if let Some(package) = filter {
            validate_package(package)?;
        }
        let mut dirs = Vec::new();
        for layout in [NESTED, FLAT] {
            let root = format!("{}/app", layout.0);
            let entries = match self.list(&root).await {
                Ok(entries) => entries,
                Err(e) if matches!(e.downcast_ref::<GuestError>(), Some(GuestError(-2))) => {
                    continue;
                }
                Err(e) => return Err(e.context(root)),
            };
            for item in entries {
                if item.kind == 4 && filter.is_none_or(|p| p == item.name) {
                    dirs.push((layout, item.name));
                }
            }
        }
        Ok(dirs)
    }

    // Content verification compares the manifest as a file, even if damaged.
    pub(super) async fn app_layout(&mut self, package: &str) -> Result<Option<AppLayout>> {
        match self.program_dirs(Some(package)).await?.as_slice() {
            [(layout, _)] => Ok(Some(*layout)),
            [] => Ok(None),
            _ => bail!("{package} 有多个程序目录，无法核对"),
        }
    }

    // A root can contain empty directories (e.g. app/app on Watch S5).
    // Use the guest manifest for identity, not the phone's installed list.
    async fn manifest(&mut self, layout: AppLayout, package: &str) -> Result<Option<App>> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Manifest {
            package: String,
            name: String,
            version_code: i64,
        }
        let path = format!("{}/manifest.json", layout.program(package)?);
        let mut bytes = Vec::new();
        match self.download(&path, &mut bytes).await {
            Ok(_) => (),
            Err(e) if matches!(e.downcast_ref::<GuestError>(), Some(GuestError(-2))) => {
                return Ok(None);
            }
            Err(e) => return Err(e.context(path)),
        }
        let manifest: Manifest = serde_json::from_slice(&bytes).with_context(|| path.clone())?;
        ensure!(manifest.package == package, "{path} 与程序目录包名不符");
        Ok(Some(App {
            package: manifest.package,
            name: manifest.name,
            version: manifest.version_code,
        }))
    }

    pub(super) async fn app_manifests(
        &mut self,
        filter: Option<&str>,
    ) -> Result<(Vec<App>, Vec<String>)> {
        let mut found = BTreeMap::new();
        let mut issues = Vec::new();
        for (layout, package) in self.program_dirs(filter).await? {
            let result = self.manifest(layout, &package).await;
            let app = match result {
                Ok(None) => continue,
                Ok(Some(app)) => Some(app),
                Err(e) if self.link.is_some() => {
                    issues.push(format!("{package} {e:#}"));
                    None
                }
                Err(e) => return Err(e),
            };
            if found.contains_key(&package) {
                issues.push(format!("{package} 有多个程序目录"));
                found.insert(package, None);
            } else {
                found.insert(package, app);
            }
        }
        Ok((found.into_values().flatten().collect(), issues))
    }

    pub(super) async fn installed_app(&mut self, package: &str) -> Result<(AppLayout, App)> {
        let missing =
            || ErrorCode::PathNotFound.with_message(format!("未找到快应用 {package} 的程序清单"));
        let layout = self.app_layout(package).await?.with_context(missing)?;
        let app = self
            .manifest(layout, package)
            .await?
            .with_context(missing)?;
        Ok((layout, app))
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
            ErrorCode::Busy.with_message(format!("{package} 正在运行，请先退出以免读写不一致"))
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

fn entry_error(path: &str, err: anyhow::Error, limit: Option<usize>) -> anyhow::Error {
    if matches!(err.downcast_ref::<GuestError>(), Some(GuestError(-2)))
        && path.rsplit('/').next().map(str::len) == limit
    {
        return err.context(format!(
            "目录项 {path} 可能被固件截短，请按备份中的完整路径改短名称"
        ));
    }
    err.context(format!("无法核对设备目录项 {path}"))
}

impl Session {
    pub(crate) async fn check_install_path(&self, package: &str, name: &str) -> Result<()> {
        use super::files::MAX_PATH_BYTES;
        // Most packages fit both layouts. Only borderline paths need a device lookup.
        if NESTED.program(package)?.len() + 1 + name.len() <= MAX_PATH_BYTES {
            return Ok(());
        }
        let layout = if self.active()?.endpoints.guest.is_some() {
            self.guest().await?.app_layout(package).await?
        } else {
            None
        };
        let id = self.device.identity();
        let layout = match (layout, id.board.as_str(), id.version.as_str()) {
            (Some(found), _, _) => found,
            (None, "p67", "3.101.043") => FLAT,
            (None, "n66" | "n66nfc", "3.1.32" | "3.1.35")
            | (None, "n67", "3.1.190")
            | (None, "o65m", "3.110.078") => NESTED,
            // Even the shorter of the two roots cannot accommodate this entry.
            _ if FLAT.program(package)?.len() + 1 + name.len() > MAX_PATH_BYTES => FLAT,
            _ => return Ok(()),
        };
        let path = format!("{}/{name}", layout.program(package)?);
        ensure!(
            path.len() <= MAX_PATH_BYTES,
            ErrorCode::InvalidArgument.with_message(format!(
                "安装路径 {path} 需要 {} 字节，固件上限 {MAX_PATH_BYTES} 字节",
                path.len()
            ))
        );
        Ok(())
    }

    async fn data_client(&self, package: &str) -> Result<(Client, AppLayout)> {
        let mut c = self.guest().await?;
        let (layout, _) = c.installed_app(package).await?;
        Ok((c, layout))
    }

    pub async fn app_data(&self, package: &str) -> Result<GuestAppData> {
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

    pub async fn export_app_data(&self, package: &str, output: &Path) -> Result<GuestDataTransfer> {
        let _guard = self.lock_app(package)?;
        let output = std::path::absolute(output)?;
        ensure!(
            !output.try_exists()?,
            ErrorCode::PathAlreadyExists
                .with_message(format!("导出路径已存在 {}", output.display()))
        );
        let mut tmp = NamedTempFile::new_in(output.parent().context("导出路径无效")?)?;
        let (mut c, layout) = self.data_client(package).await?;
        let entries = c.data_tree(layout, package).await?;
        let limit = self.device.guest_profile()?.layout.dirent_bytes;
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
                    .map_err(|e| entry_error(&path, e, limit))?;
                stats.files += 1;
            }
        }
        c.require_idle(package).await?;
        archive.finish()?;
        drop(archive);
        tmp.persist_noclobber(output)?;
        Ok(stats)
    }

    pub async fn clear_app_data(&self, package: &str) -> Result<usize> {
        let _guard = self.lock_app(package)?;
        let (mut c, layout) = self.data_client(package).await?;
        let files = c.data_tree(layout, package).await?;
        let limit = self.device.guest_profile()?.layout.dirent_bytes;
        // Directory traversal already opened each directory. Resolve every
        // file too, before deleting siblings of a truncated readdir name.
        for entry in files.iter().filter(|entry| !entry.dir) {
            let path = layout.remote(package, &entry.name)?;
            ensure!(
                c.stat(&path)
                    .await
                    .map_err(|e| entry_error(&path, e, limit))?
                    .regular(),
                "不是普通文件 {path}"
            );
        }
        c.require_idle(package).await?;
        for entry in files.iter().rev() {
            let path = layout.remote(package, &entry.name)?;
            c.remove(&path)
                .await
                .with_context(|| format!("清理在 {path} 中断，之前的删除已生效"))?;
        }
        Ok(files.len())
    }

    pub async fn import_app_data(
        &self,
        package: &str,
        archive: &Path,
    ) -> Result<GuestDataTransfer> {
        let _guard = self.lock_app(package)?;
        let (mut c, layout) = self.data_client(package).await?;
        let available = c.storage("/data").await?.available_bytes;
        let boot = c.boot.clone();
        drop(c); // Release the guest channel while unpacking on the host.
        let path = archive.to_path_buf();
        let pkg = package.to_owned();
        let (tmp, entries) =
            tokio::task::spawn_blocking(move || unpack(layout, &pkg, &path, available)).await??;
        let mut c = self.guest().await?;
        ensure!(c.boot == boot, crate::OperationError::changed());
        let limit = self.device.guest_profile()?.layout.dirent_bytes;
        if let Some(limit) = limit {
            for name in entries.keys() {
                ensure!(
                    name.split('/').all(|part| part.len() <= limit),
                    ErrorCode::InvalidArgument.with_message(format!(
                        "备份条目 {name} 的单项名称超过设备可枚举的 {limit} 字节，请先改短"
                    ))
                );
            }
        }
        let mut existing = HashSet::new();
        for entry in c.data_tree(layout, package).await? {
            ensure!(entry.dir, "应用已有数据，请先导出并明确清理后再导入");
            if matches!(entries.get(&entry.name), Some(Some(_))) {
                return Err(GuestError(-17))
                    .with_context(|| format!("备份文件与设备目录重名 {}", entry.name));
            }
            existing.insert(entry.name);
        }
        let mut stats = GuestDataTransfer::default();
        c.require_idle(package).await?;
        for (name, file) in entries {
            let dest = layout.remote(package, &name)?;
            if let Some((i, size)) = file {
                let input = File::open(tmp.path().join(i.to_string()))?;
                c = c
                    .upload(input, size, &dest, false)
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
                if !existing.contains(&name) {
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
fn unpack(
    layout: AppLayout,
    package: &str,
    path: &Path,
    mut available: u64,
) -> Result<(TempDir, Contents)> {
    let mut zip = ZipArchive::new(File::open(path)?)?;
    let tmp = tempfile::tempdir()?;
    let mut files = Contents::new();
    for i in 0..zip.len() {
        let f = zip.by_index(i)?;
        let name = std::str::from_utf8(f.name_raw())?
            .strip_prefix(&format!("{package}/"))
            .context("备份包名不匹配")?;
        let name = name.strip_suffix('/').unwrap_or(name).to_owned();
        layout.remote(package, &name)?;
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
        let (staging, entries) = unpack(NESTED, "demo.a", tmp.path(), 3)?;
        assert_eq!(entries.len(), 2);
        assert_eq!(std::fs::read(staging.path().join("1"))?, b"\0\xff\x81");
        assert!(unpack(NESTED, "demo.b", tmp.path(), 3).is_err());
        let no_space = unpack(NESTED, "demo.a", tmp.path(), 2).unwrap_err();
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
            assert!(unpack(NESTED, "demo.a", tmp.path(), 3).is_err());
        }
        Ok(())
    }
}
