//! Bind file ownership once, including the first style that actually
//! uses Lua or Rive. Directory conventions are irrelevant to the file encoder.
use super::{AppEntry, AppFile, Page, Scripts, files, subdirectory};
use crate::engine::assets::AppAssets;
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};

impl AppEntry {
    pub(super) fn from_file(path: String) -> Result<Self> {
        if Path::new(&path)
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("lua"))
        {
            Ok(Self::Lua(path))
        } else {
            ensure!(
                path.ends_with(".riv"),
                "app 入口应以 .lua 或 .riv 结尾，收到 {path:?}"
            );
            Ok(Self::Rive(path))
        }
    }
}

impl AppAssets {
    fn files(self, dir: &Path) -> Result<Vec<(String, PathBuf)>> {
        let root = subdirectory(dir, "app")?
            .with_context(|| format!("缺少 app 目录 {}", dir.join("app").display()))?;
        let mut result = vec![];
        visit(&root, "", &mut result, 0, self)?;
        Ok(result)
    }

    /// The installer extracts all pages under one directory. A local
    /// AOD/app must never shadow a day file. Some installers also overwrite
    /// only the beginning of a file when updating an existing installation.
    fn prefix(self, root: &Path, local_aod: bool) -> Result<String> {
        match (self.version, local_aod) {
            (Some(v), false) => Ok(format!("v{v}/")),
            (Some(v), true) => Ok(format!("a{v}/")),
            (None, false) => Ok(String::new()),
            (None, true) => {
                if let Some(main) = subdirectory(root, "app")? {
                    ensure!(
                        subdirectory(&main, "_aod")?.is_none(),
                        "使用独立 AOD/app 时，请保留 app/_aod 目录名或指定 v:version"
                    );
                }
                Ok("_aod/".into())
            }
        }
    }

    fn install(self, root: &Path, local: bool, inputs: Vec<(String, PathBuf)>) -> Result<Scripts> {
        let prefix = self.prefix(root, local)?;
        let files = inputs
            .into_iter()
            .map(|(key, path)| AppFile {
                installed: format!("{prefix}{key}"),
                key,
                path,
            })
            .collect();
        Ok(Scripts::Files {
            encoding: self,
            files,
        })
    }

    pub(super) fn bind(
        self,
        pages: &mut [Page],
        mut declared: Option<Vec<(String, PathBuf)>>,
    ) -> Result<()> {
        let root = pages.first().context("工程缺少页面")?.dir.clone();
        let mut owner = None;
        for (i, page) in pages.iter_mut().enumerate() {
            if !page.uses_app() {
                continue;
            }
            let local =
                page.theme.aod && page.dir != root && subdirectory(&page.dir, "app")?.is_some();
            page.scripts = if local {
                self.install(
                    &root,
                    true,
                    self.files(&page.dir).context("读取 AOD app 资源")?,
                )?
            } else if let Some(owner) = owner {
                Scripts::Shared { owner }
            } else {
                owner = Some(i);
                let files = match declared.take() {
                    Some(files) => files,
                    None => self.files(&root).context(if page.theme.aod {
                        "读取 AOD 共用 app 资源"
                    } else {
                        "读取 app 资源"
                    })?,
                };
                self.install(&root, false, files)?
            };
        }
        Ok(())
    }
}

fn visit(
    dir: &Path,
    prefix: &str,
    output: &mut Vec<(String, PathBuf)>,
    depth: u8,
    images: AppAssets,
) -> Result<()> {
    ensure!(depth <= 32, "app 子目录层级超过 32");
    // Windows releases put a directory's own files before its child folders.
    // Recurse in a stable order, including when creation order differs on Unix.
    let mut items = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for entry in fs::read_dir(dir).with_context(|| format!("枚举 {} 失败", dir.display()))? {
        let entry = entry?;
        let filename = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("app 内文件名不是 UTF-8"))?;
        let name = format!("{prefix}{filename}");
        files::relative_name(&name)?;
        ensure!(
            name.len() <= 255,
            "app 路径 {name:?} 超过 255 个 UTF-8 字节"
        );
        let kind = entry.file_type()?;
        ensure!(
            kind.is_file() || kind.is_dir(),
            "app 资源 {name:?} 不能是链接或特殊文件"
        );
        let name = if kind.is_file() {
            format!("{prefix}{}", images.name(filename))
        } else {
            name
        };
        files::relative_name(&name)?;
        items.push((kind.is_dir(), name, entry.path()));
        ensure!(items.len() <= 16384, "app 目录条目过多");
    }
    items.sort_by_cached_key(|(dir, name, _)| (*dir, name.to_lowercase()));
    for (folder, name, path) in items {
        ensure!(
            seen.insert(name.to_lowercase()),
            "app 路径存在大小写冲突或转换后重名：{name}"
        );
        if folder {
            visit(&path, &format!("{name}/"), output, depth + 1, images)?;
        } else {
            let limit = usize::from(u16::MAX);
            ensure!(
                output.len() < limit,
                "app 文件数超过 {limit}，资源编号将重复"
            );
            output.push((name, path));
        }
    }
    Ok(())
}
