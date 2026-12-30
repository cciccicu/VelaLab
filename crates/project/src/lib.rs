//! Discovery only reads metadata. In particular it never evaluates quickapp.config.js,
//! runs npm scripts or follows dependency symlinks.

pub mod build;
pub(crate) mod config;
pub mod init;
pub mod toolchain;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
};
use velalab_quickapp::json;
use velalab_toolchain::paths::{absolute, excluded_dir, writer};
use velalab_watchface::{EntryFormat, project_device_type as device_type};
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectKind {
    QuickApp,
    Canopus,
    Watchface,
}

impl ProjectKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::QuickApp => "quickapp",
            Self::Canopus => "canopus",
            Self::Watchface => "watchface",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub kind: ProjectKind,
    pub root: PathBuf,
    /// Concrete manifest or project file, not just a project directory.
    pub entry: PathBuf,
    #[serde(skip)]
    pub(crate) config: Option<config::Config>,
    #[serde(skip)]
    watchface_id: Option<String>,
}

fn quick_root(entry: &Path) -> Result<PathBuf> {
    let src = entry.parent().context("缺少源目录")?;
    let manifest = json(entry)?;
    ensure!(
        manifest["package"]
            .as_str()
            .is_some_and(|s| !s.trim().is_empty())
            && manifest["packageInfo"]["toolkit"].is_null(),
        "不是源工程 manifest.json"
    );
    let wearable = manifest["deviceTypeList"].as_array().is_some_and(|types| {
        types
            .iter()
            .any(|t| matches!(t.as_str(), Some("watch" | "band")))
    });
    ensure!(wearable, "缺少 Vela 穿戴设备类型");
    ensure!(
        src.join("app.ux").is_file(),
        "manifest.json 同目录没有 app.ux"
    );
    let root = if src.ends_with("src") {
        src.parent().context("缺少工程根目录")?
    } else {
        src
    };
    // Only a Vela project marker can own nested sources. An npm workspace
    // is a boundary, never a destination for the Toolkit's directory swap.
    for dir in root.ancestors() {
        if dir.join("quickapp.config.js").is_file() {
            return Ok(dir.to_owned());
        }
        if dir.join("velalab.json").is_file() {
            if dir == root || config::read(dir)?.is_some_and(|c| c.kind == ProjectKind::QuickApp) {
                return Ok(dir.to_owned());
            }
            break;
        }
        if dir.join("package.json").is_file() {
            break;
        }
    }
    Ok(root.to_owned())
}

fn aod_owner(entry: &Path) -> Option<&Path> {
    let dir = entry.parent()?;
    if dir.file_name()?.eq_ignore_ascii_case("AOD") {
        dir.parent()
    } else {
        None
    }
}

pub fn entry_kind(entry: &Path) -> Option<ProjectKind> {
    match entry.file_name()?.to_str()? {
        "Canopus.toml" => Some(ProjectKind::Canopus),
        // Upstream projects such as Aeris ship one manifest per device
        // variant. Keep each entry selectable and the project lock shared.
        name if name
            .strip_prefix("Canopus.")
            .and_then(|s| s.strip_suffix(".toml"))
            .is_some_and(|s| {
                !s.is_empty()
                    && s.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
            }) =>
        {
            Some(ProjectKind::Canopus)
        }
        "manifest.json" => Some(ProjectKind::QuickApp),
        _ if EntryFormat::detect(entry).is_some() => Some(ProjectKind::Watchface),
        _ => None,
    }
}

pub(crate) fn from_entry(entry: &Path) -> Result<Project> {
    ensure!(!in_dependency(entry), "不能将依赖中的文件作为工程入口");
    let parent = entry.parent().context("工程文件没有父目录")?;
    if entry.ends_with("velalab.json") {
        return select_project(parent);
    }
    let kind = entry_kind(entry).context(
        "请指定 velalab.json、manifest.json、Canopus.toml、.vwf、.fprj、表盘 manifest.xml 或 wfDef.json",
    )?;
    let (root, mut watchface_id) = match kind {
        ProjectKind::QuickApp => (quick_root(entry)?, None),
        ProjectKind::Canopus => {
            velalab_canopus::read_manifest(entry)?;
            (parent.to_owned(), None)
        }
        ProjectKind::Watchface => {
            let (root, id) = velalab_watchface::project_header(entry)?;
            (root.to_owned(), id)
        }
    };
    let config = config::read(&root)?;
    if let Some(config) = &config {
        ensure!(
            config.kind == kind,
            "{} 中声明的类型 {} 与入口 {} 不符",
            root.join("velalab.json").display(),
            config.kind.as_str(),
            entry.display()
        );
        // Imported formats take their installation ID from the project.
        // Two VWF files in the same directory must never inherit a shared ID.
        if kind == ProjectKind::Watchface && EntryFormat::detect(entry) != Some(EntryFormat::Native)
        {
            watchface_id = config.id.clone();
        }
    }
    Ok(Project {
        kind,
        root,
        entry: entry.to_owned(),
        watchface_id,
        config,
    })
}

fn in_dependency(path: &Path) -> bool {
    path.ancestors().filter_map(Path::file_name).any(|name| {
        name.eq_ignore_ascii_case("node_modules") || name.eq_ignore_ascii_case(".velalab")
    })
}

#[derive(Deserialize)]
struct Workspace {
    folders: Vec<Folder>,
}
#[derive(Deserialize)]
struct Folder {
    path: PathBuf,
}

/// Multiple roots may overlap. Canonical concrete entries are unique and sorted.
pub fn detect_projects_in(roots: &[PathBuf]) -> Result<Vec<Project>> {
    discover(roots, None)
}

fn discover(roots: &[PathBuf], face_dir: Option<&Path>) -> Result<Vec<Project>> {
    ensure!(
        !roots.is_empty(),
        "至少指定一个工程、目录或 .code-workspace"
    );
    let mut queue = roots.to_vec();
    let mut seen = HashSet::new();
    let mut found = BTreeMap::new();
    while let Some(path) = queue.pop() {
        let path = absolute(&path)?;
        if !seen.insert(path.clone()) {
            continue;
        }
        if path.is_file() && path.extension().is_some_and(|s| s == "code-workspace") {
            let text = fs::read_to_string(&path)?;
            let workspace: Workspace = jsonc_parser::parse_to_serde_value(
                text.trim_start_matches('\u{feff}'),
                &Default::default(),
            )
            .with_context(|| format!("无法解析本地多根工作区 {}", path.display()))?;
            for folder in workspace.folders {
                queue.push(path.parent().context("无效的工作区路径")?.join(folder.path));
            }
        } else if path.is_file() {
            let item = select_entry(&path)?;
            found.insert(item.entry.clone(), item);
        } else {
            ensure!(path.is_dir(), "请输入普通文件或目录 {}", path.display());
            if in_dependency(&path) {
                continue;
            }
            for item in WalkDir::new(&path)
                .into_iter()
                .filter_entry(|item| !item.file_type().is_dir() || !excluded_dir(item.path()))
            {
                let item = item.with_context(|| format!("遍历 {}", path.display()))?;
                let entry = item.path();
                if !item.file_type().is_file() || entry_kind(entry).is_none() {
                    continue;
                }
                match from_entry(entry) {
                    Ok(project) => {
                        found.insert(entry.to_owned(), project);
                    }
                    // A broken VWF in the selected directory must not silently
                    // redirect the build to a different, valid sibling.
                    Err(e)
                        if entry.parent() == face_dir
                            && EntryFormat::detect(entry) == Some(EntryFormat::Native) =>
                    {
                        return Err(e.context(format!("无效的工程入口 {}", entry.display())));
                    }
                    Err(e) if e.is::<io::Error>() => {
                        return Err(e.context(format!("读取 {}", entry.display())));
                    }
                    // A scan can encounter unrelated JSON and incomplete projects. A direct
                    // entry selection above returns the original diagnostic instead.
                    Err(_) => {}
                }
            }
        }
    }
    // Resolve after discovery so the order of entries and workspace roots is irrelevant.
    let mut faces = HashMap::<&Path, Vec<&Path>>::new();
    for face in found
        .values()
        .filter(|p| EntryFormat::detect(&p.entry) == Some(EntryFormat::Fprj))
    {
        faces.entry(&face.root).or_default().push(&face.entry);
    }
    let mut pages = Vec::new();
    for candidate in faces.values().flatten() {
        let Some(parents) = aod_owner(candidate).and_then(|p| faces.get(p)) else {
            continue;
        };
        for main in parents {
            if velalab_watchface::is_aod_page(main, candidate)? {
                pages.push(candidate.to_path_buf());
                break;
            }
        }
    }
    for page in pages {
        found.remove(&page);
    }
    Ok(found.into_values().collect())
}

pub fn detect_projects(root: &Path) -> Result<Vec<Project>> {
    detect_projects_in(&[root.to_owned()])
}

/// Selection failures retain the available choices for non-interactive clients.
#[derive(Debug)]
pub enum SelectionError {
    MissingKind,
    NoProject(PathBuf),
    MultipleProjects(Vec<PathBuf>),
    MissingWatchfaceId,
    MultipleTargets(Vec<String>),
}

impl std::fmt::Display for SelectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingKind => f.write_str("请指定工程 project 或类型 kind"),
            Self::NoProject(path) => write!(f, "未识别到工程 {}", path.display()),
            Self::MultipleProjects(entries) => write!(
                f,
                "发现多个工程，请指定具体入口 {}",
                entries
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join("、")
            ),
            Self::MissingWatchfaceId => f.write_str(
                "缺少表盘 ID，请在构建时指定，或在 VWF 根元素中设置 id（导入工程用 velalab.json）",
            ),
            Self::MultipleTargets(ids) => write!(
                f,
                "请用 target 指定完整固件目标。可选目标为 {}",
                ids.join("、")
            ),
        }
    }
}

impl std::error::Error for SelectionError {}

fn primary_entry(root: &Path, kind: ProjectKind) -> Result<Option<PathBuf>> {
    let entry = root.join(match kind {
        ProjectKind::QuickApp => "src/manifest.json",
        ProjectKind::Canopus => "Canopus.toml",
        ProjectKind::Watchface => return Ok(None),
    });
    let present =
        entry.try_exists()? || (kind == ProjectKind::QuickApp && root.join("src/app.ux").is_file());
    Ok(present.then_some(entry))
}

fn select_entry(entry: &Path) -> Result<Project> {
    from_entry(entry).with_context(|| format!("无效的工程入口 {}", entry.display()))
}

pub fn select_project(path: &Path) -> Result<Project> {
    let root = absolute(path)?;
    if root.is_file() && !root.extension().is_some_and(|ext| ext == "code-workspace") {
        return select_entry(&root);
    }
    let config = if root.is_dir() {
        config::read(&root)?
    } else {
        None
    };
    if let Some(config) = &config
        && let Some(entry) = primary_entry(&root, config.kind)?
    {
        return select_entry(&entry);
    }
    let face_dir = config
        .as_ref()
        .is_none_or(|c| c.kind == ProjectKind::Watchface)
        .then_some(root.as_path());
    let mut projects = discover(std::slice::from_ref(&root), face_dir)?;
    if root.is_dir() {
        if let Some(config) = config {
            projects.retain(|p| p.root == root);
            ensure!(
                !projects.is_empty(),
                "{} 未找到声明的 {} 工程入口",
                root.join("velalab.json").display(),
                config.kind.as_str()
            );
        } else if let [only] = projects.as_slice()
            && let Some(primary) = primary_entry(&root, only.kind)?
            && primary != only.entry
        {
            // Discovery can skip broken inputs. Building an imported project
            // must surface the original error instead of selecting its sibling.
            return select_entry(&primary);
        }
        if projects.len() > 1
            && projects
                .iter()
                .all(|p| p.root == root && EntryFormat::detect(&p.entry) == Some(EntryFormat::Fprj))
        {
            let paths: Vec<_> = projects.iter().map(|p| p.entry.as_path()).collect();
            if let Some(main) = velalab_watchface::fprj_directory_entry(&paths)?
                && let Some(i) = paths.iter().position(|&entry| entry == main)
            {
                return Ok(projects.remove(i));
            }
        }
        // Named Canopus manifests are explicit variants of the same project.
        if projects
            .iter()
            .all(|p| p.kind == ProjectKind::Canopus && p.root == root)
            && let Some(i) = projects
                .iter()
                .position(|p| p.entry.ends_with("Canopus.toml"))
        {
            return Ok(projects.remove(i));
        }
    }
    match projects.len() {
        1 => Ok(projects.remove(0)),
        0 => bail!(SelectionError::NoProject(path.to_owned())),
        _ => bail!(SelectionError::MultipleProjects(
            projects.into_iter().map(|p| p.entry).collect()
        )),
    }
}

pub async fn select_project_async(path: PathBuf) -> Result<Project> {
    tokio::task::spawn_blocking(move || select_project(&path)).await?
}

fn watchface_package(path: &Path) -> Result<bool> {
    use std::io::Read;
    let mut header = [0; 4];
    fs::File::open(path)
        .with_context(|| format!("无法读取 {}", path.display()))?
        .read_exact(&mut header)?;
    Ok(header == *b"PK\x03\x04")
}

/// Read a raw or packaged watchface manifest without extracting its resources.
pub fn inspect_watchface(path: &Path) -> Result<serde_json::Value> {
    velalab_watchface::inspect_details(path, watchface_package(path)?)
}

/// Open either a raw watchface or a distribution ZIP in a new directory.
pub fn unpack_watchface(path: &Path, output: Option<PathBuf>) -> Result<PathBuf> {
    let out = output.unwrap_or_else(|| path.with_extension(""));
    velalab_watchface::unpack(path, &out, watchface_package(path)?)?;
    Ok(out)
}

#[cfg(test)]
mod tests;
