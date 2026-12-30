//! Native Canopus. Detection never invokes the upstream CLI, a package
//! manager, a project build script or a command that updates the SDK.
use crate::{
    API_VERSION, Module, ModuleManifest, Plan, TRIPLE, Target, compile::Sources, manifest, packs,
};
use anyhow::{Context, Result, ensure};
use node_semver::Version;
use std::{
    env, fs,
    path::{Path, PathBuf},
};
use velalab_toolchain::{Source, ToolchainStatus, paths, process, status};
mod details;
pub use details::{Details, Tool};

mod install;

const LLVM: &str = "23.1.0";
const RUST: &str = "1.97.1";

// A package version alone does not identify an SDK. These snapshots
// all accompany canopus-cli 0.2.1 but have different target sets.
struct Snapshot {
    id: &'static str,
    commit: &'static str,
    sha256: &'static str,
}

const SNAPSHOTS: [Snapshot; 3] = [
    Snapshot {
        id: "0.2.1+cc4eb43",
        commit: "cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2",
        sha256: "0f3ad33f1aba1f019ed04d6bbf4e0e77d7f87cda9ac346a158d006adb86fb524",
    },
    Snapshot {
        id: "0.2.1+e311190",
        commit: "e311190358104c6ae051d7ae0fe5ace09bfcbeed",
        sha256: "8dbdf78ca2c36d80fc0c7c9c239c8783f68bffc0846c4c36fa65aa4efe1f67e6",
    },
    // Aeris UI Gallery c98ca1e pins this SDK for its Rust dependencies.
    Snapshot {
        id: "0.2.1+b12b70d",
        commit: "b12b70d35b74f7bfabb447517aa77afbc4dd2746",
        sha256: "929f13c4be0d027825890d66e2aa6fbec5a864756b48fc0ad44c23888d53228a",
    },
];

fn snapshot(version: Option<&str>) -> Result<&'static Snapshot> {
    match version {
        None | Some(API_VERSION) => Ok(&SNAPSHOTS[0]),
        Some(name) => SNAPSHOTS.iter().find(|s| s.id == name).with_context(|| {
            format!(
                "Canopus 工具版本 {name:?} 不匹配，可用 {API_VERSION}、{}",
                SNAPSHOTS
                    .iter()
                    .map(|s| s.id)
                    .collect::<Vec<_>>()
                    .join("、")
            )
        }),
    }
}

// Shared, versioned installs stay outside member workspaces. Nesting
// sdk/rust under a module's Cargo.toml makes Cargo resolve workspace.*
// against the module, even though the SDK has its own workspace.
fn home() -> Result<PathBuf> {
    Ok(velalab_paths::toolchains()?.join("canopus"))
}

fn tool_dir(name: &str, version: &str) -> Result<PathBuf> {
    let host = format!("{}-{}", env::consts::OS, env::consts::ARCH);
    Ok(home()?.join(name).join(version).join(host))
}

fn is_sdk(path: &Path) -> bool {
    path.join("sdk/c/canopus_abi.h").is_file() && path.join("targets").is_dir()
}

fn managed(version: Option<&str>) -> Result<PathBuf> {
    Ok(home()?.join("sdk").join(snapshot(version)?.id))
}

/// Only SDKs published by the installer carry the matching commit stamp.
pub fn managed_versions() -> Result<Vec<&'static str>> {
    let mut versions = Vec::new();
    for snap in &SNAPSHOTS {
        let path = managed(Some(snap.id))?;
        let stamp = path.join(".canopus-commit");
        if stamp.try_exists()? && fs::read_to_string(stamp)?.trim() == snap.commit {
            versions.push(snap.id);
        }
    }
    Ok(versions)
}

// Keep the lock alongside the SDK so it survives removal on both Windows and Unix.
fn version_lock(dir: &Path) -> Result<fs::File> {
    let path = dir.with_added_extension("lock");
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .with_context(|| format!("打开 SDK 锁 {}", path.display()))
}

fn pin_build(dir: &Path) -> Result<Option<fs::File>> {
    let Some(id) = dir.file_name().and_then(|s| s.to_str()) else {
        return Ok(None);
    };
    if !SNAPSHOTS.iter().any(|s| s.id == id) {
        return Ok(None);
    }
    let managed = managed(Some(id))?;
    if !managed.try_exists()? || dir != paths::absolute(&managed)? {
        return Ok(None);
    }
    let lock = version_lock(dir)?;
    lock.try_lock_shared()
        .with_context(|| format!("SDK {id} 正在移除"))?;
    Ok(Some(lock))
}

pub fn remove_managed(version: &str) -> Result<()> {
    let _lock = paths::writer(&paths::absolute(&home()?)?)?;
    let id = snapshot(Some(version))?.id;
    ensure!(
        managed_versions()?.contains(&id),
        "未安装受管 Canopus SDK {id}"
    );
    let dir = managed(Some(id))?;
    let lock = version_lock(&dir)?;
    lock.try_lock()
        .with_context(|| format!("SDK {id} 正在构建中，无法移除"))?;
    ensure!(dir.symlink_metadata()?.is_dir(), "SDK 目录无效");
    fs::remove_dir_all(&dir).with_context(|| format!("移除 {}", dir.display()))
}

/// Install the bundled SDK revision alongside older ones. External SDKs and
/// user-supplied compiler paths are never replaced.
pub async fn update_managed(
    version: Option<&str>,
    entry: Option<&Path>,
    language: &str,
) -> Result<Report> {
    let module = entry.map(Module::from_entry).transpose()?;
    let (root, input) = match &module {
        Some(module) => (module.root.clone(), Input::Module(module, None)),
        None => (env::current_dir()?, Input::language(language)?),
    };
    let installed = managed_versions()?;
    ensure!(
        !installed.is_empty(),
        "尚无受管 Canopus SDK，请先安装 Canopus 工具链"
    );
    let snap = snapshot(version)?;
    {
        let _lock = paths::writer(&paths::absolute(&home()?)?)?;
        if !installed.contains(&snap.id) {
            install::sdk(version, snap).await?;
        }
    }
    // Report the revision just updated, even if normal builds use CANOPUS_ROOT.
    Ok(inspect(&root, input, version, None).await?.report)
}

fn sdk(version: Option<&str>, path: Option<&Path>) -> Result<Option<PathBuf>> {
    let root = external_root(path);
    locate_sdk(version, root.as_deref())
}

fn external_root(path: Option<&Path>) -> Option<PathBuf> {
    path.map(PathBuf::from)
        .or_else(|| env::var_os("CANOPUS_ROOT").map(PathBuf::from))
}

fn locate_sdk(version: Option<&str>, root: Option<&Path>) -> Result<Option<PathBuf>> {
    let managed = managed(version)?;
    if let Some(dir) = root {
        ensure!(
            is_sdk(dir),
            "{} 不是有效 Canopus SDK，请指定包含 sdk/c 与 targets 的 SDK 根目录",
            dir.display()
        );
        return paths::absolute(dir).map(Some);
    }
    if !managed.try_exists()? {
        return Ok(None);
    }
    ensure!(
        is_sdk(&managed),
        "受管 SDK 不完整，请检查 {}",
        managed.display()
    );
    paths::absolute(&managed).map(Some)
}

fn sdk_commit(dir: &Path) -> Result<Option<String>> {
    let stamp = dir.join(".canopus-commit");
    let hash = if stamp.try_exists()? {
        fs::read_to_string(&stamp).with_context(|| format!("读取 {}", stamp.display()))?
    } else if dir.join(".git").try_exists()? {
        // Git resolves linked worktrees and packed refs. Do not walk into a
        // parent repository when the SDK is just an unpacked source archive.
        let git = process::find(executable("git")).context("读取 SDK 提交需要 Git")?;
        let mut command = std::process::Command::new(git);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let output = command
            .current_dir(dir)
            .args(["--git-dir=.git", "rev-parse", "--verify", "HEAD"])
            .output()?;
        ensure!(
            output.status.success(),
            "读取 SDK 的 Git 提交失败，{}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
        String::from_utf8(output.stdout)?
    } else {
        return Ok(None);
    };
    let hash = hash.trim();
    ensure!(
        hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
        "SDK 提交标记无效 {}",
        dir.display()
    );
    Ok(Some(hash.to_ascii_lowercase()))
}

fn validate_sdk(version: Option<&str>, dir: &Path, commit: Option<&str>) -> Result<()> {
    let selected = snapshot(version)?;
    if version == Some(selected.id) || dir == managed(version)? {
        ensure!(
            commit == Some(selected.commit),
            "需要 SDK {}，{} 实际提交为 {}",
            selected.id,
            dir.display(),
            commit.unwrap_or("未知")
        );
    }
    let path = dir.join("sdk/sdk.toml");
    let config: toml::Value = fs::read_to_string(&path)
        .with_context(|| format!("读取 {}", path.display()))?
        .parse()?;
    let min = config
        .get("min_cli")
        .and_then(|v| v.as_str())
        .context("SDK 未声明 min_cli")?;
    ensure!(
        Version::parse(API_VERSION)? >= Version::parse(min)?,
        "SDK 要求 canopus-cli >= {min}，内置构建库为 {API_VERSION}"
    );
    let header = fs::read_to_string(dir.join("sdk/c/canopus_abi.h"))?;
    for (key, expected) in [
        ("CANOPUS_ABI_MAJOR", artifacts::ABI_MAJOR),
        ("CANOPUS_ABI_MINOR", artifacts::ABI_MINOR),
    ] {
        let value = header.lines().find_map(|line| {
            let mut words = line.split_whitespace();
            if words.next()? != "#define" || words.next()? != key {
                return None;
            }
            words
                .next()?
                .trim_end_matches(['u', 'U'])
                .parse::<u16>()
                .ok()
        });
        ensure!(
            value == Some(expected),
            "SDK {key} 为 {value:?}，当前构建与 CPC2 需要 {expected}"
        );
    }
    Ok(())
}

fn executable(name: &str) -> String {
    format!("{name}{}", env::consts::EXE_SUFFIX)
}

fn find(var: &str, name: &str) -> Result<PathBuf> {
    let file = executable(name);
    let path = if let Some(value) = env::var_os(var) {
        process::find(&value)
            .or_else(|| {
                if !cfg!(windows) {
                    return None;
                }
                let mut with_ext = value.clone();
                with_ext.push(".exe");
                process::find(with_ext)
            })
            .with_context(|| format!("显式指定的 {var}={value:?} 不可执行"))?
    } else {
        let distribution = if matches!(var, "CC" | "LD" | "AR") {
            tool_dir("llvm", LLVM)?
        } else {
            tool_dir("rust", RUST)?
        };
        let managed = distribution.join("bin").join(&file);
        if distribution.try_exists()? {
            ensure!(
                process::executable(&managed),
                "{} 不可执行",
                managed.display()
            );
            managed
        } else {
            process::find(&file).with_context(|| format!("找不到 {file}（{var}）"))?
        }
    };
    #[cfg(windows)]
    ensure!(
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe")),
        "{var} 需要原生 Windows 可执行文件 {}",
        path.display()
    );
    // Resolving a symlink would turn ld.lld into the generic lld driver
    // and can turn a rustup proxy into rustup itself.
    Ok(path)
}

async fn probe(cwd: &Path, key: &str, name: &str, marker: &str) -> Result<Tool> {
    let path = find(key, name)?;
    let version = process::probe(&path, cwd, &["--version"]).await?;
    let version = version
        .lines()
        .find(|line| line.to_ascii_lowercase().contains(marker))
        .with_context(|| format!("{key}={} 不是可用的 {name}", path.display()))?
        .trim()
        .to_string();
    if matches!(key, "CARGO" | "RUSTC") {
        let v = version
            .split_whitespace()
            .nth(1)
            .context("缺少 Rust 版本")?;
        ensure!(
            Version::parse(v)? >= Version::parse("1.85.0")?,
            "{name} 版本 {v} 太旧，SDK 需要至少 1.85.0"
        );
    }
    if key == "CC" {
        let targets = process::probe(&path, cwd, &["--print-targets"]).await?;
        ensure!(
            targets
                .lines()
                .any(|l| l.split_whitespace().next() == Some("thumb")),
            "CC={} 不支持 ARM Thumb，请使用含 ARM 后端的 clang",
            path.display()
        );
        process::probe(
            &path,
            cwd,
            &[
                "--target=arm-none-eabi",
                "-mcpu=cortex-m33",
                "-mthumb",
                "-mfloat-abi=soft",
                "-ffreestanding",
                "-fsyntax-only",
                "-include",
                "stdint.h",
                "-x",
                "c",
                "-",
            ],
        )
        .await
        .context("Clang 无法使用 Cortex-M33 软浮点目标或缺少内置头文件")?;
    }
    Ok(Tool { path, version })
}

async fn rust_target(rustc: &Path, dir: &Path) -> Result<bool> {
    let lib = process::probe(
        rustc,
        dir,
        &["--print", "target-libdir", "--target", TRIPLE],
    )
    .await?;
    let path = Path::new(&lib);
    if !path.is_dir() {
        return Ok(false);
    }
    let files = fs::read_dir(path)?.collect::<std::io::Result<Vec<_>>>()?;
    Ok(["libcore-", "libcompiler_builtins-"].iter().all(|prefix| {
        files.iter().any(|f| {
            let file = f.file_name();
            let file = file.to_string_lossy();
            file.starts_with(prefix) && file.ends_with(".rlib")
        })
    }))
}

async fn host(cwd: &Path, rust: bool, details: &mut Details, missing: &mut Vec<String>) {
    for (key, name, marker) in [
        ("CC", "clang", "clang version"),
        ("LD", "ld.lld", "compatible with gnu linkers"),
        ("AR", "llvm-ar", "llvm version"),
        ("CARGO", "cargo", "cargo "),
        ("RUSTC", "rustc", "rustc "),
    ] {
        if !rust && !matches!(key, "CC" | "LD") {
            continue;
        }
        match probe(cwd, key, name, marker).await {
            Ok(tool) => {
                details.tools.insert(key.into(), tool);
            }
            Err(e) => missing.push(format!("{name} 检查失败，{e:#}")),
        }
    }
    // GNU binutils from rust-mingw can lose non-ANSI characters in the
    // host build-script path. The official compiler includes Unicode-aware
    // rust-lld. Use it only with our own Windows GNU distribution.
    #[cfg(all(windows, target_arch = "x86_64"))]
    if let Some(tool) = details.tools.get("RUSTC")
        && let Ok(dir) = tool_dir("rust", RUST)
        && tool.path.starts_with(&dir)
        && env::var_os("CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER").is_none()
    {
        let path = dir.join("lib/rustlib/x86_64-pc-windows-gnu/bin/rust-lld.exe");
        match process::probe(&path, cwd, &["-flavor", "gnu", "--version"]).await {
            Ok(version) if version.starts_with("LLD ") => {
                details
                    .tools
                    .insert("HOST_LD".into(), Tool { path, version });
            }
            _ => missing.push(format!("受管 Rust 缺少可用的宿主链接器 {}", path.display())),
        }
    }
    if let Some(tool) = details.tools.get("RUSTC") {
        match rust_target(&tool.path, cwd).await {
            Ok(true) => details.rust_target = Some(TRIPLE.into()),
            Ok(false) => missing.push(format!(
                "缺少 Rust 目标库 {TRIPLE}，请显式安装或运行 rustup target add {TRIPLE}"
            )),
            Err(e) => missing.push(format!("检查 Rust 目标 {TRIPLE} 失败，{e:#}")),
        }
    }
}

pub(crate) fn selected_sdk(
    version: Option<&str>,
    path: Option<&Path>,
) -> Result<(PathBuf, Option<String>)> {
    let dir =
        sdk(version, path)?.context("缺少 Canopus SDK，请安装 Canopus 工具链或指定 SDK 根目录")?;
    let commit = sdk_commit(&dir)?;
    validate_sdk(version, &dir, commit.as_deref())?;
    Ok((dir, commit))
}

/// An explicit manifest and optional SDK selection. No project scan or installation.
#[derive(Clone, Copy)]
pub struct Request<'a> {
    pub entry: &'a Path,
    pub version: Option<&'a str>,
    pub path: Option<&'a Path>,
}

pub async fn targets(req: Request<'_>) -> Result<Vec<Target>> {
    let project = Module::from_entry(req.entry)?;
    let version = req.version.map(str::to_owned);
    let path = req.path.map(Path::to_owned);
    tokio::task::spawn_blocking(move || {
        let (path, commit) = selected_sdk(version.as_deref(), path.as_deref())?;
        Ok(Plan::load(project, path, commit)?.targets)
    })
    .await?
}

// A developer may be starting with an empty directory. Resolve identical
// SDKs, tools and versions for both entry points, without a fictitious module.
#[derive(Clone, Copy)]
enum Input<'a> {
    Module(&'a Module, Option<&'a str>),
    Language(bool),
}

struct Parsed {
    rust: bool,
    module: Option<(Module, ModuleManifest)>,
}

impl Parsed {
    // Only an explicit target build narrows the SDK. Portable ELF verification
    // needs the firmware address ranges from every SDK pack.
    fn build_targets(&self) -> Option<&[String]> {
        let (_, manifest) = self.module.as_ref()?;
        if manifest.is_portable() {
            return None;
        }
        manifest.targets.as_ref()?.include.as_deref()
    }

    fn prepare(
        self,
        dir: PathBuf,
        commit: Option<String>,
        packs: Vec<crate::TargetPack>,
    ) -> Result<Option<(Plan, Sources)>> {
        let Some((project, manifest)) = self.module else {
            return Ok(None);
        };
        let plan = Plan::from_manifest(project, manifest, dir, commit, packs)?;
        let sources = plan.check_sources()?;
        Ok(Some((plan, sources)))
    }
}

impl Input<'_> {
    fn language(language: &str) -> Result<Self> {
        match language {
            "rust" => Ok(Self::Language(true)),
            "c" => Ok(Self::Language(false)),
            other => anyhow::bail!("Canopus 工具语言必须为 c 或 rust，收到 {other:?}"),
        }
    }

    fn parse(self) -> Result<Parsed> {
        match self {
            Self::Module(project, selection) => {
                let mut manifest = manifest(&project.entry)?;
                if let Some(ids) = selection {
                    let selected = |id: &str| ids.split(',').any(|s| s.trim() == id);
                    if !manifest.is_portable() {
                        let include = manifest
                            .targets
                            .as_mut()
                            .and_then(|t| t.include.as_mut())
                            .context("目标模块需要在 targets.include 中声明固件 ID")?;
                        include.retain(|id| selected(id));
                        ensure!(!include.is_empty(), "目标 {ids:?} 不在工程声明的固件目标中");
                    }
                    if let Some(map) = manifest.resources.as_mut().and_then(|r| r.targets.as_mut())
                    {
                        map.retain(|id, _| selected(id));
                    }
                }
                Ok(Parsed {
                    rust: manifest.module.language == "rust",
                    module: Some((project.clone(), manifest)),
                })
            }
            Self::Language(rust) => Ok(Parsed { rust, module: None }),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Report {
    #[serde(flatten)]
    pub status: ToolchainStatus,
    pub details: Details,
}

struct Inspection {
    report: Report,
    build: Option<(Plan, Sources)>,
}

async fn inspect(
    root: &Path,
    input: Input<'_>,
    version: Option<&str>,
    external: Option<&Path>,
) -> Result<Inspection> {
    let mut missing = vec![];
    let mut details = Details {
        sdk_versions: SNAPSHOTS.iter().map(|s| s.id.to_owned()).collect(),
        canopus_abi: format!("{}.{}", artifacts::ABI_MAJOR, artifacts::ABI_MINOR),
        ..Default::default()
    };
    let source = if external.is_some() {
        Source::External
    } else {
        Source::Managed
    };
    let dir = match locate_sdk(version, external) {
        Ok(Some(dir)) => Some(dir),
        Ok(None) => {
            missing.push("缺少 Canopus SDK，请安装 Canopus 工具链或指定 SDK 根目录".into());
            None
        }
        Err(e) => {
            missing.push(format!("{e:#}"));
            None
        }
    };
    let building = matches!(input, Input::Module(_, Some(_)));
    let parsed = input.parse();
    let rust = parsed.as_ref().is_ok_and(|p| p.rust);
    let version = version.map(str::to_owned);
    let (dir, mut details, build) = tokio::task::spawn_blocking(move || {
        let build = parsed.and_then(|parsed| {
            let Some(dir) = dir.as_ref() else {
                return Ok(None);
            };
            let lock = if building { pin_build(dir)? } else { None };
            details.sdk_commit = sdk_commit(dir)?;
            validate_sdk(version.as_deref(), dir, details.sdk_commit.as_deref())?;
            let selected = if building {
                parsed.build_targets()
            } else {
                None
            };
            let packs = packs(dir, selected)?;
            details.sdk_target_ids = packs
                .iter()
                .filter(|pack| pack.status.as_deref() != Some("frozen"))
                .map(|pack| {
                    if parsed.module.is_none() {
                        crate::check_header(dir, &pack.target_id)?;
                    }
                    Ok(pack.target_id.clone())
                })
                .collect::<Result<_>>()?;
            let mut build = parsed.prepare(dir.clone(), details.sdk_commit.clone(), packs)?;
            if let Some((plan, _)) = &mut build {
                plan._sdk_lock = lock;
            }
            Ok(build)
        });
        (dir, details, build)
    })
    .await?;
    let build = match build {
        Ok(build) => build,
        Err(e) => {
            missing.push(format!("{e:#}"));
            None
        }
    };
    host(root, rust, &mut details, &mut missing).await;
    Ok(Inspection {
        report: Report {
            status: status(source, dir, Some(API_VERSION.to_owned()), missing),
            details,
        },
        build,
    })
}

async fn provision(
    root: &Path,
    input: Input<'_>,
    version: Option<&str>,
    path: Option<&Path>,
) -> Result<()> {
    let parsed = input.parse()?;
    let snap = snapshot(version)?;
    let base = home()?;
    fs::create_dir_all(&base)
        .with_context(|| format!("创建 Canopus 安装目录 {}", base.display()))?;
    let _lock = paths::writer(&paths::absolute(&base)?)?;
    if sdk(version, path)?.is_none() {
        install::sdk(version, snap).await?;
    }
    let (dir, commit) = selected_sdk(version, path)?;
    let rust = parsed.rust;
    let packs = packs(&dir, None)?;
    parsed.prepare(dir, commit, packs)?;
    install::host(root, rust).await
}

async fn inspect_module(req: Request<'_>, selection: Option<&str>) -> Result<Inspection> {
    let module = Module::from_entry(req.entry)?;
    inspect(
        &module.root,
        Input::Module(&module, selection),
        req.version,
        external_root(req.path).as_deref(),
    )
    .await
}

pub async fn check(req: Request<'_>) -> Result<Report> {
    Ok(inspect_module(req, None).await?.report)
}

pub(crate) async fn prepare(req: Request<'_>, selection: &str) -> Result<(Plan, Sources, Details)> {
    let Inspection {
        report: Report { status, details },
        build,
    } = inspect_module(req, Some(selection)).await?;
    ensure!(
        status.ready,
        "工具链未就绪，请先检查或显式安装。{}",
        status.missing.join("；")
    );
    let (plan, sources) = build.context("缺少 Canopus 构建计划")?;
    Ok((plan, sources, details))
}

pub async fn install(req: Request<'_>) -> Result<()> {
    let module = Module::from_entry(req.entry)?;
    provision(
        &module.root,
        Input::Module(&module, None),
        req.version,
        req.path,
    )
    .await
}

/// Probe a complete SDK before creating a project. No project files are read
/// or created in the current directory.
pub async fn check_canopus_sdk(
    language: &str,
    version: Option<&str>,
    path: Option<&Path>,
) -> Result<Report> {
    let input = Input::language(language)?;
    Ok(inspect(
        &env::current_dir()?,
        input,
        version,
        external_root(path).as_deref(),
    )
    .await?
    .report)
}

/// Explicit installation for an empty workspace. Uses the same per-user lock
/// and validation as installing from an existing project.
pub async fn install_canopus_sdk(
    language: &str,
    version: Option<&str>,
    path: Option<&Path>,
) -> Result<Report> {
    let cwd = env::current_dir()?;
    let input = Input::language(language)?;
    let external = external_root(path);
    let current = inspect(&cwd, input, version, external.as_deref())
        .await?
        .report;
    if current.status.ready {
        return Ok(current);
    }
    provision(&cwd, input, version, path).await?;
    Ok(inspect(&cwd, input, version, external.as_deref())
        .await?
        .report)
}
