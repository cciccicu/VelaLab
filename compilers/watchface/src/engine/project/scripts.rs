//! Bind file ownership once, including the first style that actually
//! uses Lua or Rive. Directory conventions are irrelevant to the file encoder.
use super::{AppEntry, AppFile, Page, Scripts, files};
use crate::engine::assets::{AppAssets, Inputs};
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

impl Inputs {
    pub(super) fn directory(
        &mut self,
        app: AppAssets,
        root: &Path,
        prefix: &str,
    ) -> Result<Vec<(String, PathBuf)>> {
        let mut result = vec![];
        visit(root, prefix, &mut result, 0, app)?;
        self.directories.push(root.to_owned());
        Ok(result)
    }
}

impl AppAssets {
    pub(super) fn install(self, prefix: &str, inputs: Vec<(String, PathBuf)>) -> Scripts {
        let files = inputs
            .into_iter()
            .map(|(key, path)| AppFile {
                installed: format!("{prefix}{key}"),
                key,
                path,
            })
            .collect();
        Scripts::Files {
            encoding: self,
            files,
        }
    }

    /// Each declared file is installed once. A page with a private file
    /// table has already been bound by the frontend.
    pub(super) fn bind(self, pages: &mut [Page], files: Vec<(String, PathBuf)>) {
        let mut shared = pages
            .iter_mut()
            .enumerate()
            .filter(|(_, page)| matches!(page.scripts, Scripts::None) && page.uses_app());
        if let Some((owner, first)) = shared.next() {
            let prefix = self.version.map(|v| format!("v{v}/")).unwrap_or_default();
            first.scripts = self.install(&prefix, files);
            for (_, page) in shared {
                page.scripts = Scripts::Shared { owner };
            }
        }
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
