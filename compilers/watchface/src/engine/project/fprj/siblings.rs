//! EasyFace scans its source directory for alternate styles. Public projects
//! also keep device variants side by side, so use the project identity, not
//! resolution, file order, or the installation ID supplied on the CLI.
use super::{THEME_NAMESPACE, device_type, files, project_text, themes, xml};
use anyhow::{Context, Result, ensure};
use roxmltree::Node;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

#[derive(PartialEq)]
struct Identity {
    device: u32,
    id: String,
    title: String,
    canvas: Option<String>,
}

fn identity(root: Node<'_, '_>) -> Option<Identity> {
    let screen = root.children().find(|n| n.has_tag_name("Screen"))?;
    let title = screen.attribute("Title")?.trim();
    if title.is_empty() || themes::inline(root) {
        return None;
    }
    Some(Identity {
        device: device_type(root).ok()?,
        id: root.attribute("Id").unwrap_or_default().to_owned(),
        title: title.to_owned(),
        canvas: root
            .attribute((THEME_NAMESPACE, "canvas"))
            .map(str::to_owned),
    })
}

// A project with its own version, encoding or inline themes can own
// ordinary neighbours, but will never be pulled in by another project.
enum Declaration {
    Owner,
    Style(Option<Identity>),
}

fn declaration(path: &Path) -> Result<Declaration> {
    let text = project_text(path)?;
    let doc = xml::parse(&text)?;
    let root = doc.root_element();
    if root
        .attributes()
        .any(|a| a.namespace() == Some(THEME_NAMESPACE) && a.name() != "canvas")
        || themes::inline(root)
    {
        Ok(Declaration::Owner)
    } else {
        Ok(Declaration::Style(identity(root)))
    }
}

fn names(path: &Path, root: Node<'_, '_>) -> Result<Vec<String>> {
    if let Some(list) = root.attribute((THEME_NAMESPACE, "themes")) {
        return Ok(if list.trim() == "none" {
            vec![]
        } else {
            list.split('|')
                .take(255)
                .map(|n| n.trim().to_owned())
                .collect()
        });
    }
    let Some(key) = identity(root) else {
        return Ok(vec![]);
    };
    let mut names = Vec::new();
    let primary = path.canonicalize()?;
    for entry in fs::read_dir(files::parent(path))? {
        let entry = entry?;
        let file = entry.path();
        if file == path || !is_fprj(&file) || !entry.file_type()?.is_file() {
            continue;
        }
        // Unrelated drafts may not be well-formed XML. A matching declaration
        // still goes through full parsing and errors in its controls propagate.
        let declaration = match declaration(&file) {
            Ok(item) => item,
            Err(e) if e.is::<std::io::Error>() => return Err(e),
            Err(_) => continue,
        };
        if let Declaration::Style(Some(other)) = declaration
            && other == key
            && file.canonicalize()? != primary
        {
            ensure!(names.len() < 254, "包含主屏和 AOD 在内最多支持 255 页");
            names.push(
                entry
                    .file_name()
                    .into_string()
                    .ok()
                    .context("样式文件名不是 UTF-8")?,
            );
        }
    }
    names.sort_by_cached_key(|name| name.to_lowercase());
    Ok(names)
}

pub(super) fn styles(path: &Path, root: Node<'_, '_>) -> Result<Vec<PathBuf>> {
    let mut used = HashSet::from([path
        .file_name()
        .context("工程文件名无效")?
        .to_string_lossy()
        .to_lowercase()]);
    let names = names(path, root)?;
    ensure!(names.len() < 255, "包含主屏和 AOD 在内最多支持 255 页");
    let mut styles = Vec::new();
    for name in names {
        files::relative_name(&name)?;
        ensure!(
            !name.contains('/') && name.to_ascii_lowercase().ends_with(".fprj"),
            "附加主题须为同目录下的 .fprj 文件名，收到 {name:?}"
        );
        ensure!(
            used.insert(name.to_lowercase()),
            "主题 {name:?} 重复或指向主工程"
        );
        let other = files::parent(path).join(&name);
        let meta = other
            .symlink_metadata()
            .with_context(|| format!("缺少主题 {}", other.display()))?;
        ensure!(meta.is_file(), "主题 {name:?} 必须是普通文件");
        styles.push(other);
    }
    Ok(styles)
}

/// A directory can stand for a single FPRJ bundle only when the chosen entry
/// consumes every other candidate. Keep explicit file selection independent.
pub fn fprj_directory_entry<'a>(entries: &[&'a Path]) -> Result<Option<&'a Path>> {
    let mut owner = None;
    for &entry in entries {
        if matches!(declaration(entry)?, Declaration::Owner) && owner.replace(entry).is_some() {
            return Ok(None);
        }
    }
    let Some(main) = owner.or_else(|| {
        entries.iter().copied().min_by_key(|p| {
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase()
        })
    }) else {
        return Ok(None);
    };
    let text = project_text(main)?;
    let doc = xml::parse(&text)?;
    let mut group: HashSet<_> = styles(main, doc.root_element())?.into_iter().collect();
    group.insert(main.to_owned());
    Ok(
        (entries.len() == group.len() && entries.iter().all(|entry| group.contains(*entry)))
            .then_some(main),
    )
}

// A nested project can live under a directory named AOD. Its own project
// file takes precedence over the EasyFace directory convention.
pub(super) fn aod_directory(root: &Path) -> Result<Option<PathBuf>> {
    let Some(dir) = super::subdirectory(root, "AOD")? else {
        return Ok(None);
    };
    Ok((!dir.join("velalab.json").is_file()).then_some(dir))
}

fn is_fprj(path: &Path) -> bool {
    crate::EntryFormat::detect(path) == Some(crate::EntryFormat::Fprj)
}

fn aod_source(dir: &Path) -> Result<Option<PathBuf>> {
    let mut source = None;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if is_fprj(&path) {
            ensure!(entry.file_type()?.is_file(), "AOD 工程必须是普通文件");
            if source.replace(path).is_some() {
                return Ok(None);
            }
        }
    }
    Ok(source)
}

/// Whether a discovered entry is the separate always-on page of a main
/// EasyFace project. An ambiguous folder stays visible for manual selection.
pub fn is_aod_page(main: &Path, candidate: &Path) -> Result<bool> {
    if !is_fprj(main) || !is_fprj(candidate) {
        return Ok(false);
    }
    let Some(dir) = aod_directory(files::parent(main))? else {
        return Ok(false);
    };
    if candidate.parent() != Some(dir.as_path()) || aod_source(&dir)?.as_deref() != Some(candidate)
    {
        return Ok(false);
    }
    let text = project_text(main)?;
    let doc = xml::parse(&text)?;
    Ok(!themes::inline(doc.root_element()))
}

pub(super) fn aod(dir: &Path) -> Result<Option<PathBuf>> {
    let Some(aod) = aod_directory(dir)? else {
        return Ok(None);
    };
    ensure!(aod_directory(&aod)?.is_none(), "不支持嵌套 AOD 工程");
    let source =
        aod_source(&aod)?.with_context(|| format!("{} 中应有唯一的 .fprj", aod.display()))?;
    Ok(Some(source))
}
