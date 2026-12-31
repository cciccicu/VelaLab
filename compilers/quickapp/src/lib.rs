//! Toolkit selection is independent of the project's npm environment.
use anyhow::{Context, Result, ensure};
use node_semver::{Range, Version};
use serde_json::Value;
use std::path::{Path, PathBuf};
use velalab_toolchain::{Source, ToolchainStatus, paths, process, status};

pub mod managed;

const TOOL: &str = "aiot-toolkit";
const JSC: &str = "@aiot-toolkit/jsc";

pub fn json(path: &Path) -> Result<Value> {
    let bytes = paths::read(path)?;
    serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))
        .with_context(|| format!("JSON 无效 {}", path.display()))
}

fn jsc_binary(package: &Path) -> PathBuf {
    let name = match std::env::consts::OS {
        "windows" => "win32_aiotjsc.exe",
        "macos" => "darwin_aiotjsc",
        os => return package.join("lib/jsc").join(format!("{os}_aiotjsc")),
    };
    package.join("lib/jsc").join(name)
}

/// Accept the package directory, its CLI or npm's Windows shim. The bridge
/// imports the package itself and never executes the CLI.
fn read_toolkit(selected: &Path) -> Result<(PathBuf, String)> {
    let selected = paths::absolute(selected)?;
    let shim = selected.parent().is_some_and(|p| p.ends_with(".bin"))
        && selected.file_stem().is_some_and(|s| s == "aiot");
    let root = if selected.is_dir() {
        selected.clone()
    } else if shim {
        let modules = selected
            .parent()
            .and_then(Path::parent)
            .context("无效的 npm 路径")?;
        paths::absolute(&modules.join(TOOL))?
    } else {
        selected
            .ancestors()
            .skip(1)
            .find(|p| p.join("package.json").is_file())
            .context("找不到 aiot-toolkit/package.json")?
            .to_owned()
    };
    let metadata = json(&root.join("package.json"))?;
    ensure!(metadata["name"] == TOOL, "所选路径不属于 aiot-toolkit");
    // The Toolkit declares its CommonJS entry without a .js suffix.
    let main = root.join(metadata["main"].as_str().unwrap_or("index.js"));
    ensure!(
        main.is_file()
            || main.with_added_extension("js").is_file()
            || main.join("index.js").is_file(),
        "aiot-toolkit 缺少模块入口 {}",
        main.display()
    );
    if selected.is_file() && !shim {
        let bin = metadata["bin"]["aiot"]
            .as_str()
            .or_else(|| metadata["bin"].as_str())
            .context("aiot-toolkit 缺少 bin.aiot")?;
        ensure!(
            selected == paths::absolute(&root.join(bin))?,
            "请指定 aiot-toolkit 包目录或实际 aiot 入口"
        );
    }
    let version = metadata["version"]
        .as_str()
        .context("aiot-toolkit 缺少版本")?;
    Ok((root, version.to_owned()))
}

/// Builds need a package path only. Do not probe Node or evaluate any project
/// files just to select the tool.
pub fn resolve(version: Option<&str>, path: Option<&Path>) -> Result<ToolchainStatus> {
    let source = if path.is_some() {
        Source::External
    } else {
        Source::Managed
    };
    let selected = if let Some(path) = path {
        path.to_owned()
    } else if let Some(path) = managed::resolve(version)? {
        path
    } else {
        let spec = version.map(|v| format!("@{v}")).unwrap_or_default();
        let message = format!("未安装受管 {TOOL}{spec}");
        return Ok(status(source, None, None, vec![message]));
    };
    let (root, actual) = match read_toolkit(&selected) {
        Ok(toolkit) => toolkit,
        Err(e) => {
            return Ok(status(
                source,
                None,
                None,
                vec![format!("{} 无效，{e:#}", selected.display())],
            ));
        }
    };
    let mut missing = Vec::new();
    if let Some(want) = version
        && want != actual
    {
        missing.push(format!("所选 {TOOL} 为 {actual}，要求 {want}"));
    }
    Ok(status(source, Some(root), Some(actual), missing))
}

/// Keeps the Toolkit's private directories alive until the caller finishes
/// checking and publishing the package.
pub struct StagedRpk {
    pub path: PathBuf,
    _workspace: tempfile::TempDir,
}

/// Run a single official Vela build without publishing into the source tree.
pub async fn build(
    root: &Path,
    entry: &Path,
    profile: &str,
    version: Option<&str>,
    path: Option<&Path>,
) -> Result<StagedRpk> {
    let toolkit = resolve(version, path)?;
    ensure!(toolkit.ready, "{}", toolkit.missing.join("；"));
    let node = process::find("node").context("未在 PATH 找到 Node.js")?;
    // FileLane requires the project and its staging area on the same volume.
    let temp = tempfile::Builder::new()
        .prefix(".velalab-build-")
        .tempdir_in(root)
        .map_err(|e| paths::write_error(root, e))?;
    let script = temp.path().join("builder.cjs");
    std::fs::write(&script, include_str!("builder.cjs"))?;
    std::fs::write(temp.path().join("adapter.cjs"), include_str!("adapter.cjs"))?;
    let toolkit = toolkit.path.context("缺少 AIoT Toolkit")?;
    let _pin = if path.is_none() {
        let dir = toolkit
            .parent()
            .and_then(Path::parent)
            .context("无效的受管 Toolkit 路径")?;
        let file = paths::version_reader(dir)?;
        ensure!(toolkit.is_dir(), "所选 Toolkit 已移除");
        Some(file)
    } else {
        None
    };
    let mut cmd = process::command(&node, root);
    cmd.arg(script)
        .arg(&toolkit)
        .arg(entry)
        .arg(profile)
        .arg(process::verbose().to_string());
    if path.is_none() {
        cmd.arg(jsc_binary(&toolkit.with_file_name(JSC)));
    }
    let output = process::run_build(cmd, "VelaUxBuilder 构建", 900).await;
    let diagnostics = temp.path().join("diagnostics.jsonl");
    if diagnostics.try_exists()? {
        for line in std::fs::read_to_string(&diagnostics)?.lines() {
            process::diagnostic(serde_json::from_str(line).context("解析编译诊断")?);
        }
    }
    let output = output?;
    let result = std::fs::read_to_string(temp.path().join("rpk"))
        .with_context(|| format!("未收到构建成功事件\n{}", output.diagnostic()))?;
    let file = PathBuf::from(result);
    ensure!(
        file.parent() == Some(temp.path().join("dist").as_path()),
        "Toolkit 未在本次构建的临时目录生成 RPK"
    );
    Ok(StagedRpk {
        path: file,
        _workspace: temp,
    })
}

async fn probe_toolkit(root: &Path, toolkit: &Path, project: &Value, managed: bool) -> Result<()> {
    let node = process::find("node").context("未在 PATH 找到 Node.js")?;
    let mut cmd = process::command(&node, root);
    cmd.arg("-e")
        .arg(concat!(include_str!("adapter.cjs"), "\nprobe(process.argv[1], process.argv[2] === 'true'); console.log(process.versions.node)"))
        .arg(toolkit)
        .arg(managed.to_string());
    let out = process::query(cmd, "加载 AIoT Toolkit", 120).await?;
    let actual = Version::parse(out.trim()).context("无法确认 Node.js 版本")?;
    // Toolkit 2.0.5 declares its minimum in bin.js, outside the module entry.
    let metadata = json(&toolkit.join("package.json"))?;
    let engine = metadata["engines"]["node"].as_str().unwrap_or(">=18");
    for spec in [Some(engine), project["engines"]["node"].as_str()]
        .into_iter()
        .flatten()
    {
        let range =
            Range::parse(spec).with_context(|| format!("无效的 Node.js 版本约束 {spec}"))?;
        ensure!(range.satisfies(&actual), "Node.js {actual} 不符合 {spec}");
    }
    Ok(())
}

fn check_deps(root: &Path, pkg: &Value, managed: bool, missing: &mut Vec<String>) -> Result<()> {
    for key in ["dependencies", "devDependencies"] {
        let Some(deps) = pkg[key].as_object() else {
            continue;
        };
        for (name, spec) in deps {
            if name == TOOL
                || (managed && name == JSC)
                || !pkg["optionalDependencies"][name].is_null()
            {
                continue;
            }
            // External Toolkit loads JSC directly from the project's node_modules.
            let module = Path::new("node_modules").join(name);
            let Some(dir) = root
                .ancestors()
                .take_while(|p| name != JSC || *p == root)
                .map(|p| p.join(&module))
                .find(|dir| dir.join("package.json").is_file())
            else {
                missing.push(format!("缺少工程依赖 {name}，请在工程目录安装依赖"));
                continue;
            };
            if name == JSC && !process::executable(&jsc_binary(&dir)) {
                missing.push(format!("工程依赖 {JSC} 缺少当前系统的编译程序"));
            }
            // Leave npm tags, URLs and workspace references to the package manager.
            if let Some(spec) = spec.as_str()
                && let Ok(range) = Range::parse(spec)
            {
                let metadata = json(&dir.join("package.json"))?;
                let actual = metadata["version"].as_str().unwrap_or("");
                if !Version::parse(actual).is_ok_and(|v| range.satisfies(&v)) {
                    missing.push(format!("工程依赖 {name} 版本 {actual:?} 不符合 {spec}"));
                }
            }
        }
    }
    Ok(())
}

/// Only explicit diagnostics check project dependencies and load the builder.
pub async fn check_toolkit(
    project: Option<&Path>,
    version: Option<&str>,
    path: Option<&Path>,
) -> Result<ToolchainStatus> {
    let mut result = resolve(version, path)?;
    let mut pkg = Value::Null;
    if let Some(root) = project
        && root.join("package.json").try_exists()?
    {
        pkg = json(&root.join("package.json"))?;
        check_deps(root, &pkg, path.is_none(), &mut result.missing)?;
    }
    if path.is_none()
        && let Some(toolkit) = &result.path
        && !process::executable(&jsc_binary(&toolkit.with_file_name(JSC)))
    {
        result.missing.push(format!(
            "共享 {JSC} 缺少当前系统的编译程序，请重新安装共享工具链"
        ));
    }
    if let Some(toolkit) = &result.path
        && let Err(e) =
            probe_toolkit(project.unwrap_or(toolkit), toolkit, &pkg, path.is_none()).await
    {
        result.missing.push(format!("{e:#}"));
    }
    result.ready = result.missing.is_empty();
    Ok(result)
}
