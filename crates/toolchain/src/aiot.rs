use super::{ToolchainStatus, paths, process, status};
use anyhow::{Context, Result, bail, ensure};
use node_semver::{Range, Version};
use serde_json::Value;
use std::{
    env,
    path::{Path, PathBuf},
};

pub mod managed;

const TOOL: &str = "aiot-toolkit";
const JSC: &str = "@aiot-toolkit/jsc";

pub fn json(path: &Path) -> Result<Value> {
    let bytes = paths::read(path)?;
    serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))
        .with_context(|| format!("JSON 无效 {}", path.display()))
}

pub fn dependency<'a>(package: &'a Value, name: &str) -> Option<&'a str> {
    ["dependencies", "devDependencies", "optionalDependencies"]
        .iter()
        .find_map(|key| package[*key][name].as_str())
}

pub fn package(root: &Path) -> Result<Value> {
    let path = root.join("package.json");
    if path.try_exists()? {
        json(&path)
    } else {
        Ok(Value::Null)
    }
}

fn node_module(root: &Path, name: &str) -> Option<PathBuf> {
    root.ancestors()
        .map(|p| p.join("node_modules").join(name))
        .find(|p| p.join("package.json").is_file())
}

fn launcher(root: &Path) -> Option<PathBuf> {
    root.ancestors()
        .map(|p| {
            p.join("node_modules/.bin")
                .join(if cfg!(windows) { "aiot.cmd" } else { "aiot" })
        })
        .find(|p| p.is_file())
}

struct Toolkit {
    executable: PathBuf,
    version: String,
    node: Option<String>,
}

fn read_toolkit(selected: &Path) -> Result<Toolkit> {
    let selected = paths::absolute(selected)?;
    // npm on Windows installs a .cmd shim, not a symlink. Use the package
    // adjacent to that shim and launch its real JS entry with Node.
    let dir = if selected.is_dir() {
        selected.clone()
    } else if selected.parent().is_some_and(|p| p.ends_with(".bin"))
        && selected.file_stem().is_some_and(|s| s == "aiot")
    {
        selected
            .parent()
            .and_then(Path::parent)
            .context("无效的 npm 路径")?
            .join(TOOL)
    } else {
        selected
            .ancestors()
            .skip(1)
            .find(|p| p.join("package.json").is_file())
            .context("找不到 aiot-toolkit/package.json")?
            .to_owned()
    };
    let metadata = json(&dir.join("package.json"))?;
    ensure!(metadata["name"] == TOOL, "所选文件不属于 aiot-toolkit");
    let js = metadata["bin"]["aiot"]
        .as_str()
        .or_else(|| metadata["bin"].as_str())
        .context("aiot-toolkit 缺少 bin.aiot")?;
    let executable = paths::absolute(&dir.join(js))?;
    ensure!(
        executable.is_file() && executable.starts_with(paths::absolute(&dir)?),
        "aiot-toolkit 的入口无效"
    );
    if selected.is_file() && !selected.parent().is_some_and(|p| p.ends_with(".bin")) {
        ensure!(
            selected == executable,
            "请指定实际 aiot 入口 {}",
            executable.display()
        );
    }
    Ok(Toolkit {
        executable,
        version: metadata["version"]
            .as_str()
            .context("aiot-toolkit 缺少版本")?
            .into(),
        node: metadata["engines"]["node"].as_str().map(str::to_owned),
    })
}

fn compatible(actual: &str, spec: &str) -> Result<()> {
    let parsed = Version::parse(actual).with_context(|| format!("版本无效 {actual}"))?;
    let range = Range::parse(spec).with_context(|| format!("无法核对 npm 版本约束 {spec}"))?;
    ensure!(range.satisfies(&parsed), "版本 {actual} 不符合 {spec}");
    Ok(())
}

/// Import the real Toolkit with --version, never via npm run or npx. This
/// checks its transitive dependencies and runtime checks (2.0.5 declares
/// Node >=18 in bin.js, not in package.json). It must not run a build.
async fn probe_toolkit(node: &Path, root: &Path, toolkit: &Toolkit) -> Result<()> {
    let mut cmd = process::command(node, root);
    cmd.arg(&toolkit.executable)
        .arg("--version")
        .env("npm_config_offline", "true")
        .env("npm_config_yes", "false");
    // 2.0.5 imports the build dependencies even for --version. On a cold
    // filesystem under parallel builds this can take more than 45 seconds.
    let result = process::run(cmd, "读取 AIoT Toolkit 版本", 120).await?;
    ensure!(
        result.stdout.trim() == toolkit.version,
        "aiot --version 与安装包声明的 {} 不一致，请检查 Node.js 和本地依赖。{}",
        toolkit.version,
        result.diagnostic()
    );
    Ok(())
}

fn locked(root: &Path, name: &str) -> Result<Option<String>> {
    for file in ["npm-shrinkwrap.json", "package-lock.json"] {
        let path = root.join(file);
        if path.try_exists()? {
            let lock = json(&path)?;
            return Ok(lock["packages"][format!("node_modules/{name}")]["version"]
                .as_str()
                .or_else(|| lock["dependencies"][name]["version"].as_str())
                .map(str::to_owned));
        }
    }
    Ok(None)
}

fn check_version(root: &Path, pkg: &Value, name: &str, actual: &str) -> Result<()> {
    let pin = locked(root, name)?;
    if let Some(spec) = dependency(pkg, name)
        && !spec.starts_with("file:")
        && !spec.starts_with("workspace:")
    {
        compatible(actual, spec)?;
    }
    if let Some(pin) = pin {
        ensure!(actual == pin, "已安装 {actual}，项目锁定 {pin}");
    }
    Ok(())
}

fn uses_jsc(pkg: &Value) -> bool {
    dependency(pkg, JSC).is_some()
        || pkg["scripts"].as_object().is_some_and(|scripts| {
            scripts
                .values()
                .filter_map(Value::as_str)
                .any(|s| s.contains("--enable-jsc"))
        })
}

fn check_jsc(root: &Path, pkg: &Value) -> Result<()> {
    // shared-utils resolves this package directly below the project, even
    // if npm would normally have hoisted it into the workspace.
    let dir = root.join("node_modules").join(JSC);
    let meta = json(&dir.join("package.json"))?;
    ensure!(meta["name"] == JSC, "JSC 包名不匹配");
    check_version(
        root,
        pkg,
        JSC,
        meta["version"].as_str().context("缺少版本")?,
    )?;
    let program = match (env::consts::OS, env::consts::ARCH) {
        ("linux", "x86_64") => "linux_aiotjsc",
        ("windows", "x86_64") => "win32_aiotjsc.exe",
        ("macos", "aarch64") => "darwin_arm64_aiotjsc",
        ("macos", "x86_64") => "darwin_aiotjsc",
        _ => bail!("当前系统没有匹配的 JSC 二进制文件"),
    };
    ensure!(
        process::executable(&dir.join("lib/jsc").join(program)),
        "缺少可执行的 {program}"
    );
    Ok(())
}

fn check_deps(root: &Path, pkg: &Value) -> Vec<String> {
    let mut missing = Vec::new();
    for key in ["dependencies", "devDependencies"] {
        if let Some(deps) = pkg[key].as_object() {
            for name in deps.keys() {
                if !matches!(name.as_str(), TOOL | JSC)
                    && pkg["optionalDependencies"][name].is_null()
                    && node_module(root, name).is_none()
                {
                    missing.push(format!(
                        "缺少工程依赖 {name}，请在工程目录执行 npm install --include=dev"
                    ));
                }
            }
        }
    }
    if uses_jsc(pkg)
        && let Err(e) = check_jsc(root, pkg)
    {
        let install = if dependency(pkg, JSC).is_some() {
            "npm install --include=dev"
        } else {
            "npm install --no-save @aiot-toolkit/jsc"
        };
        missing.push(format!(
            "{JSC} 不可用，{e:#}。请在工程目录执行 {install} 安装本地 JSC 依赖"
        ));
    }
    missing
}

pub async fn check(
    root: &Path,
    version: Option<&str>,
    path: Option<&Path>,
) -> Result<ToolchainStatus> {
    check_toolkit(Some(root), version, path).await
}

/// Without a project, inspect the shared Toolkit only. A package.json in the
/// current directory need not belong to a Vela application.
pub async fn check_toolkit(
    project: Option<&Path>,
    version: Option<&str>,
    path: Option<&Path>,
) -> Result<ToolchainStatus> {
    let cwd = env::current_dir()?;
    let root = project.unwrap_or(&cwd);
    let pkg = project.map(package).transpose()?.unwrap_or_default();
    let mut missing = vec![];
    let node = if let Some(path) = process::find("node") {
        match process::probe(&path, root, &["--version"]).await {
            Ok(out) if out.starts_with('v') => Some((path, out[1..].to_string())),
            _ => {
                missing.push(format!("无法确认 Node.js 版本 {}", path.display()));
                None
            }
        }
    } else {
        missing.push("未在 PATH 找到 Node.js".into());
        None
    };

    if pkg["scripts"].is_object() && process::find("npm").is_none() {
        missing.push("运行项目脚本需要 npm".into());
    }
    missing.extend(check_deps(root, &pkg));
    let selected = match path
        .map(Path::to_owned)
        .or_else(|| project.and_then(|root| node_module(root, TOOL)))
    {
        Some(path) => Some(path),
        None => managed::resolve(project, version)?,
    };
    let Some(selected) = selected else {
        let spec = version
            .or_else(|| dependency(&pkg, TOOL))
            .map(|s| format!("@{s}"))
            .unwrap_or_default();
        missing.push(format!(
            "缺少 {TOOL}{spec}，请安装匹配的共享 AIoT Toolkit 或指定已有工具路径"
        ));
        return Ok(status(None, None, missing));
    };
    let toolkit = match read_toolkit(&selected) {
        Ok(toolkit) => toolkit,
        Err(e) => {
            missing.push(format!("{} 无效，{e:#}", selected.display()));
            return Ok(status(None, None, missing));
        }
    };
    if project.is_some()
        && let Err(e) = check_version(root, &pkg, TOOL, &toolkit.version)
    {
        missing.push(format!("{TOOL} {e:#}"));
    }
    if let Some(want) = version
        && let Err(e) = compatible(&toolkit.version, want)
    {
        missing.push(format!("指定的 {TOOL} {e:#}"));
    }
    if let Some((path, node)) = node {
        for spec in [pkg["engines"]["node"].as_str(), toolkit.node.as_deref()]
            .into_iter()
            .flatten()
        {
            if let Err(e) = compatible(&node, spec) {
                missing.push(format!("Node.js {e:#}"));
            }
        }
        if let Err(e) = probe_toolkit(&path, root, &toolkit).await {
            missing.push(format!("AIoT Toolkit 启动检查失败，{e:#}"));
        }
    }
    if pkg["scripts"].is_object() {
        if let Some(shim) = launcher(root) {
            if !process::executable(&shim)
                || !read_toolkit(&shim).is_ok_and(|t| t.executable == toolkit.executable)
            {
                missing.push(format!(
                    "npm 脚本实际使用的 {} 与所选工具不一致或不可执行",
                    shim.display()
                ));
            }
        } else if toolkit_bin_dir(&toolkit.executable).is_err() {
            missing.push("npm 脚本找不到所选 Toolkit 的 .bin/aiot 入口".into());
        }
    }
    Ok(status(
        Some(toolkit.executable),
        Some(toolkit.version),
        missing,
    ))
}

pub fn toolkit_bin_dir(exe: &Path) -> Result<PathBuf> {
    for dir in exe.ancestors().filter(|p| p.ends_with("node_modules")) {
        let bin = dir.join(".bin");
        let shim = bin.join(if cfg!(windows) { "aiot.cmd" } else { "aiot" });
        if process::executable(&shim) && read_toolkit(&shim).is_ok_and(|t| t.executable == exe) {
            return Ok(bin);
        }
    }
    bail!("没有与 {} 匹配的 npm aiot 入口", exe.display())
}
