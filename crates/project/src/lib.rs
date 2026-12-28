//! Discovery only reads metadata. In particular it never evaluates quickapp.config.js,
//! runs npm scripts or follows dependency symlinks.

pub mod build;
pub mod init;
pub mod toolchain;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
};
use velalab_toolchain::{
    aiot::{dependency, json},
    paths::{absolute, excluded_dir, writer},
};
use velalab_watchface::project_device_type as device_type;
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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
}

fn is_aiot(package: &Value) -> bool {
    dependency(package, "aiot-toolkit").is_some()
        || package["scripts"].as_object().is_some_and(|scripts| {
            scripts
                .values()
                .filter_map(Value::as_str)
                .any(|s| s.split_whitespace().any(|word| word == "aiot"))
        })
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
    let ux = src.join("app.ux").is_file();
    // Do not turn every JSON object with a "router" under the same npm
    // workspace into another project. Require an actual local UX entry.
    ensure!(ux, "manifest.json 同目录没有 app.ux");
    // The nearest package owns custom sourceRoot values as well as the default src/.
    // A monorepo may also contain unrelated Android UX packages.
    for parent in src.ancestors() {
        let pkg = parent.join("package.json");
        if pkg.is_file() {
            let aiot = is_aiot(&json(&pkg)?);
            ensure!(
                wearable || (aiot && manifest["deviceTypeList"].is_null()),
                "manifest 的设备类型不是 Vela 穿戴设备"
            );
            if aiot
                || parent.join("quickapp.config.js").is_file()
                || parent == src
                || (src.ends_with("src") && src.parent() == Some(parent))
            {
                return Ok(parent.to_owned());
            }
            break;
        }
        if parent.join("quickapp.config.js").is_file() && wearable {
            return Ok(parent.to_owned());
        }
    }
    ensure!(wearable, "缺少 Vela 穿戴设备类型");
    Ok(if src.ends_with("src") {
        src.parent().context("缺少工程根目录")?
    } else {
        src
    }
    .to_owned())
}

/// An AOD/*.fprj file is the always-on page of the enclosing watchface.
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
        name if name.eq_ignore_ascii_case("manifest.xml")
            || name.eq_ignore_ascii_case("wfDef.json") =>
        {
            Some(ProjectKind::Watchface)
        }
        _ if entry.extension()?.eq_ignore_ascii_case("fprj") => Some(ProjectKind::Watchface),
        _ => None,
    }
}

pub(crate) fn from_entry(entry: &Path) -> Result<Project> {
    ensure!(!in_dependency(entry), "不能将依赖中的文件作为工程入口");
    let kind = entry_kind(entry)
        .context("请指定 manifest.json、Canopus.toml、.fprj、表盘 manifest.xml 或 wfDef.json")?;
    let parent = entry.parent().context("工程文件没有父目录")?;
    let root = match kind {
        ProjectKind::QuickApp => quick_root(entry)?,
        ProjectKind::Canopus => {
            velalab_canopus::read_manifest(entry)?;
            parent.to_owned()
        }
        ProjectKind::Watchface => {
            velalab_watchface::validate_project(entry)?;
            parent.to_owned()
        }
    };
    Ok(Project {
        kind,
        root,
        entry: entry.to_owned(),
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
            let item =
                from_entry(&path).with_context(|| format!("无效的工程入口 {}", path.display()))?;
            found.insert(path, item);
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
    let face_roots: HashSet<_> = found
        .values()
        .filter(|project| project.kind == ProjectKind::Watchface)
        .map(|project| project.root.clone())
        .collect();
    found.retain(|entry, project| {
        project.kind != ProjectKind::Watchface
            || aod_owner(entry).is_none_or(|root| !face_roots.contains(root))
    });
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
            Self::MissingWatchfaceId => f.write_str("请用 id 指定十进制表盘 ID"),
            Self::MultipleTargets(ids) => write!(
                f,
                "请用 target 指定完整固件目标。可选目标为 {}",
                ids.join("、")
            ),
        }
    }
}

impl std::error::Error for SelectionError {}

pub fn select_project(path: &Path) -> Result<Project> {
    let mut projects = detect_projects(path)?;
    // Named Canopus manifests are explicit variants of the same project.
    // A directory still means its canonical Canopus.toml. Multiple project
    // roots or kinds must never be collapsed into one.
    if projects.len() > 1 && path.is_dir() {
        let root = absolute(path)?;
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

/// Open either a raw watchface or a distribution ZIP in a new directory.
pub fn unpack_watchface(path: &Path, output: Option<PathBuf>) -> Result<PathBuf> {
    use std::io::Read;
    let out = output.unwrap_or_else(|| path.with_extension(""));
    let mut header = [0; 4];
    fs::File::open(path)
        .with_context(|| format!("无法读取 {}", path.display()))?
        .read_exact(&mut header)?;
    velalab_watchface::unpack(path, &out, header == *b"PK\x03\x04")?;
    Ok(out)
}

#[cfg(test)]
mod tests;
