//! Instantiate the SDK's four module templates without running its host CLI.
use super::{Plan, catalog, source};
use crate::{Module, sdk::selected_sdk};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{
    fs,
    io::Write,
    path::{Component, Path},
};
use velalab_toolchain::paths;
use walkdir::WalkDir;

#[derive(Deserialize)]
struct Template {
    language: String,
    sources: Vec<String>,
}

// A project made outside the SDK should survive a checkout on a different
// machine. Use the same exact-version Cargo path patches as a normal build.
fn rust_manifest(text: &str, sdk: &Path) -> Result<String> {
    let mut cargo: toml::Value = text.parse()?;
    let deps = cargo
        .get_mut("dependencies")
        .and_then(toml::Value::as_table_mut)
        .context("Rust 模板缺少 [dependencies]")?;
    for (name, value) in deps {
        let Some(path) = value.get("path").and_then(toml::Value::as_str) else {
            continue;
        };
        ensure!(
            source::SDK_CRATES.contains(&name.as_str())
                && path.strip_prefix("{{sdk}}/") == Some(name),
            "Rust 模板依赖 {name} 的 SDK 路径无效 {path}"
        );
        let file = sdk.join("sdk/rust").join(name).join("Cargo.toml");
        let version = source::sdk_crate_version(sdk, &file)?;
        let dep = value.as_table_mut().context("Rust 模板依赖无效")?;
        dep.remove("path");
        let version = toml::Value::String(format!("={version}"));
        if dep.is_empty() {
            *value = version;
        } else {
            dep.insert("version".into(), version);
        }
    }
    Ok(toml::to_string_pretty(&cargo)?)
}

fn write_file(file: &Path, text: &str) -> Result<()> {
    fs::File::create_new(file)
        .and_then(|mut out| out.write_all(text.as_bytes()))
        .with_context(|| format!("写入新工程文件 {}", file.display()))
}

fn render(sdk: &Path, template: &str, stage: &Path, id: &str, targets: Option<&str>) -> Result<()> {
    let dir = sdk.join("templates").join(template);
    let meta = dir.join("template.toml");
    let meta: Template = toml::from_str(
        &fs::read_to_string(&meta).with_context(|| format!("读取 SDK 模板 {}", meta.display()))?,
    )?;
    let language = template.trim_end_matches("-ui");
    ensure!(
        meta.language == language,
        "模板 {template} 的语言与声明不符"
    );
    let (kind, descriptor) = match targets {
        Some(_) => ("target", "CANOPUS_TARGET_ID"),
        None => ("portable", "\"portable-thumbv8m\""),
    };
    let fill = |s: &str| {
        s.replace("{{id}}", id)
            .replace("{{descriptor_target}}", descriptor)
    };
    for entry in WalkDir::new(&dir).follow_root_links(false) {
        let entry = entry?;
        if entry.depth() == 0 && entry.file_type().is_dir() {
            continue;
        }
        let rel = entry.path().strip_prefix(&dir)?;
        ensure!(
            entry.file_type().is_file() || entry.file_type().is_dir(),
            "SDK 模板只允许普通文件和目录 {}",
            rel.display()
        );
        if rel == Path::new("template.toml") {
            continue;
        }
        let output = rel
            .to_str()
            .context("SDK 模板文件名不是 UTF-8")?
            .replace("{{id}}", id);
        ensure!(
            Path::new(&output)
                .components()
                .all(|c| matches!(c, Component::Normal(_))),
            "SDK 模板文件路径无效 {output}"
        );
        if entry.file_type().is_dir() {
            fs::create_dir(stage.join(output))?;
            continue;
        }
        let mut text = fill(&fs::read_to_string(entry.path())?);
        if rel == Path::new("Cargo.toml") {
            text = rust_manifest(&text, sdk)?;
        }
        ensure!(
            !text.contains("{{sdk}}"),
            "无法解析模板 {} 中的 SDK 引用",
            rel.display()
        );
        write_file(&stage.join(output), &text)?;
    }

    let sources: Vec<_> = meta.sources.iter().map(|s| fill(s)).collect();
    for source in &sources {
        ensure!(
            Path::new(source)
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
                && stage.join(source).is_file(),
            "模板缺少源文件 {source}"
        );
    }
    let sources = serde_json::to_string(&sources)?;
    let mut manifest = format!(
        "schema = 1\n\n[module]\nid = \"{id}\"\nversion = \"0.1.0\"\nversion_code = 1\nkind = \"{kind}\"\nlanguage = \"{language}\"\nlifecycle = \"removable\"\ncanopus_abi = \"2\"\n\n[build]\nsources = {sources}\n"
    );
    if let Some(ids) = targets {
        let ids = ids.split(',').map(str::trim).collect::<Vec<_>>();
        manifest.push_str(&format!(
            "\n[targets]\ninclude = {}\n",
            serde_json::to_string(&ids)?
        ));
    }
    write_file(&stage.join("Canopus.toml"), &manifest)?;
    write_file(
        &stage.join(".gitignore"),
        ".velalab/\nbuild/\ndist/\ntarget/\n",
    )
}

/// Create an independent module in a new directory. Does not provision tools,
/// run any code from the project or write to the SDK.
pub fn create(
    id: &str,
    directory: &Path,
    template: &str,
    target: Option<&str>,
    version: Option<&str>,
    path: Option<&Path>,
) -> Result<Module> {
    ensure!(
        artifacts::valid_module_id(id),
        "模块 ID {id:?} 必须匹配 ^[a-z][a-z0-9_]{{0,15}}$"
    );
    ensure!(
        matches!(template, "c" | "c-ui" | "rust" | "rust-ui"),
        "未知 Canopus 模板 {template:?}"
    );
    // The C templates use <id>.c as their source file. Windows treats a
    // reserved device name as special even with an extension.
    ensure!(
        !matches!(id, "con" | "prn" | "aux" | "nul")
            && !matches!(
                id.as_bytes(),
                [b'c', b'o', b'm', b'1'..=b'9'] | [b'l', b'p', b't', b'1'..=b'9']
            ),
        "模块 ID {id:?} 是 Windows 保留文件名"
    );
    let directory = std::path::absolute(directory)?;
    let parent = paths::absolute(directory.parent().context("需要新的工程目录")?)?;
    let root = parent.join(directory.file_name().context("需要新的工程目录")?);
    ensure!(!root.try_exists()?, "工程目录已存在 {}", root.display());
    ensure!(
        !paths::excluded_dir(&root),
        "该名称用于依赖或构建缓存，请另选工程目录 {}",
        root.display()
    );
    let (sdk, commit) = selected_sdk(&parent, version, path)?;
    let stage = tempfile::tempdir_in(&parent)
        .with_context(|| format!("在 {} 中暂存新工程", parent.display()))?;
    render(&sdk, template, stage.path(), id, target)
        .with_context(|| format!("用模板 {template} 创建 Canopus 模块 {id}"))?;
    let project = Module::from_entry(&stage.path().join("Canopus.toml"))?;
    let plan = Plan::load(project, sdk, commit)?;
    if let Some(ids) = target {
        plan.selection(ids)?;
    }
    plan.check_sources()?;
    ensure!(
        !template.starts_with("rust") || stage.path().join("src/lib.rs").is_file(),
        "Rust 模板 {template} 缺少 src/lib.rs"
    );
    // Pre-i18n SDKs ship UI templates with literal labels and no catalog.
    catalog::read(stage.path())?;
    let _lock = paths::writer(&parent)?;
    ensure!(!root.try_exists()?, "工程目录已存在 {}", root.display());
    fs::rename(stage.path(), &root).with_context(|| format!("发布新工程 {}", root.display()))?;
    let _ = stage.keep();
    Ok(Module {
        entry: root.join("Canopus.toml"),
        root,
    })
}
