//! Freestanding Cortex-M33 compilation, following the SDK's module ABI.
//! Each link consumes named outputs of this invocation only. Cargo controls
//! its own incremental cache; unrelated files there never enter the link.
use super::{
    Plan, TRIPLE, aeris, catalog,
    images::Images,
    source::{self, SDK_CRATES, official_repo, sdk_crate_version},
};
use anyhow::{Context, Result, ensure};
use canopus_core::model::TargetPack;
use std::{
    env, fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};
use tokio::process::Command;
use velalab_toolchain::{CanopusDetails, process};

const ARM: [&str; 4] = [
    "--target=arm-none-eabi",
    "-mcpu=cortex-m33",
    "-mthumb",
    "-mfloat-abi=soft",
];

#[derive(Clone)]
pub(crate) struct Compiled {
    pub elf: PathBuf,
    pub assets: Vec<PathBuf>,
}

/// Inputs shared by all targets and the final archive.
#[derive(Debug)]
pub(crate) struct Sources {
    pub catalog: Option<catalog::Catalog>,
    pub images: Images,
    rust: Option<RustManifest>,
}

#[derive(Debug)]
struct RustManifest {
    path: PathBuf,
    cargo: toml::Value,
    patches: Vec<String>,
}

pub(super) async fn cargo_command(
    plan: &Plan,
    tools: &CanopusDetails,
    root: &Path,
    manifest: &Path,
) -> Result<Command> {
    let cargo = tools.tool("CARGO")?;
    let mut cmd = process::command(cargo, root);
    if let Some(commit) = plan.commit.as_deref()
        && source::indexed(&plan.sdk)
    {
        let workspace = velalab_toolchain::cargo::workspace_manifest(cargo, root, manifest).await?;
        source::configure(&mut cmd, &plan.sdk, commit, &workspace)?;
    }
    cmd.env("RUSTC", tools.tool("RUSTC")?);
    if let Some(linker) = tools.tools.get("HOST_LD") {
        cmd.env("CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER", &linker.path);
    }
    Ok(cmd)
}

// Separate Cargo's JSON from human diagnostics. A metadata graph or a
// compiler-artifact stream may be larger than the process log tail.
pub(super) async fn cargo_json(
    mut cmd: Command,
    path: &Path,
    step: &str,
    timeout: u64,
) -> Result<BufReader<fs::File>> {
    cmd.stdout(fs::File::create_new(path)?);
    process::run(cmd, step, timeout).await?;
    Ok(BufReader::new(fs::File::open(path)?))
}

fn dependency_tables(cargo: &toml::Value) -> impl Iterator<Item = &toml::Table> {
    std::iter::once(cargo)
        .chain(
            cargo
                .get("target")
                .and_then(|v| v.as_table())
                .into_iter()
                .flat_map(|t| t.values()),
        )
        .filter_map(|t| t.get("dependencies").and_then(|v| v.as_table()))
}

fn dep_name<'a>(key: &'a str, dep: &'a toml::Value) -> &'a str {
    dep.get("package").and_then(|p| p.as_str()).unwrap_or(key)
}

fn firmware_bindings(name: &str) -> bool {
    matches!(name, "canopus-target-generated" | "canopus-target-private")
}

// Cargo unifies features across the dependency graph, including transitive
// and renamed dependencies. An ELF descriptor alone cannot tell which
// firmware bindings were actually compiled, even on a Cargo cache hit.
fn check_binding(
    name: &str,
    msg: &serde_json::Value,
    cache: &Path,
    expected: Option<&str>,
) -> Result<()> {
    let files = msg["filenames"]
        .as_array()
        .context("Cargo 未报告绑定文件")?;
    // With --target, Cargo places host-only build dependencies in release/
    // and device libraries in <triple>/release/. Only exempt known host files.
    let host = cache.join("release");
    if !files.is_empty()
        && files
            .iter()
            .all(|p| p.as_str().is_some_and(|s| Path::new(s).starts_with(&host)))
    {
        return Ok(());
    }
    let actual = msg["features"]
        .as_array()
        .context("Cargo 未报告固件绑定 features")?
        .iter()
        .filter_map(|v| v.as_str())
        .filter(|s| s.starts_with("target-"))
        .collect::<Vec<_>>();
    let feature = expected
        .with_context(|| format!("portable 模块不能使用设备专用绑定 {name}，实际 {actual:?}"))?;
    ensure!(
        actual == [feature],
        "Cargo 为 {name} 选择了 {actual:?}，当前固件只允许 {feature}。请检查直接和间接依赖的 default-features = false 及目标 feature"
    );
    Ok(())
}

// Expand inherited dependency *sources* for validation, transient patches,
// feature names and path remapping. Cargo reads the original manifests and
// remains responsible for feature unification and the dependency graph.
fn inherit_sources(path: &Path, cargo: &mut toml::Value) -> Result<()> {
    let inherited = |v: &toml::Value| v.get("workspace").and_then(|w| w.as_bool()) == Some(true);
    if !dependency_tables(cargo).any(|deps| deps.values().any(inherited)) {
        return Ok(());
    }
    let dir = path.parent().context("Rust 清单目录无效")?;
    let explicit = cargo
        .get("package")
        .and_then(|p| p.get("workspace"))
        .and_then(|p| p.as_str())
        .map(|p| dir.join(p));
    let mut root = None;
    for parent in explicit
        .as_deref()
        .into_iter()
        .chain(dir.ancestors().take_while(|_| explicit.is_none()))
    {
        let file = parent.join("Cargo.toml");
        if !file.try_exists()? {
            continue;
        }
        let manifest: toml::Value = fs::read_to_string(&file)?
            .parse()
            .with_context(|| format!("解析 Cargo 工作区 {}", file.display()))?;
        if let Some(ws) = manifest.get("workspace") {
            root = Some((
                parent,
                ws.get("dependencies")
                    .cloned()
                    .with_context(|| format!("{} 缺少 [workspace.dependencies]", file.display()))?,
            ));
            break;
        }
    }
    let (root, shared) =
        root.with_context(|| format!("找不到 {} 所属的 Cargo 工作区", path.display()))?;
    let resolve = |table: &mut toml::Value| -> Result<()> {
        if let Some(deps) = table.get_mut("dependencies").and_then(|d| d.as_table_mut()) {
            for (key, value) in deps {
                if !inherited(value) {
                    continue;
                }
                let optional = value.get("optional").and_then(|v| v.as_bool()) == Some(true);
                *value = shared
                    .get(key)
                    .cloned()
                    .with_context(|| format!("Cargo 工作区没有声明依赖 {key}"))?;
                if optional {
                    if let Some(version) = value.as_str() {
                        *value = toml::Value::Table(toml::Table::from_iter([(
                            "version".to_owned(),
                            toml::Value::String(version.to_owned()),
                        )]));
                    }
                    value
                        .as_table_mut()
                        .context("工作区依赖格式无效")?
                        .insert("optional".into(), toml::Value::Boolean(true));
                }
                if let Some(src) = value.get_mut("path") {
                    let rel = src.as_str().context("工作区依赖的 path 必须是字符串")?;
                    *src = toml::Value::String(root.join(rel).to_string_lossy().into_owned());
                }
            }
        }
        Ok(())
    };
    resolve(cargo)?;
    if let Some(targets) = cargo.get_mut("target").and_then(|v| v.as_table_mut()) {
        for (_, table) in targets {
            resolve(table)?;
        }
    }
    Ok(())
}

impl Plan {
    pub fn check_sources(&self) -> Result<Sources> {
        let build = &self.manifest.build;
        for src in &build.sources {
            let path = self.source(src);
            ensure!(path.is_file(), "找不到模块源文件 {}", path.display());
        }
        for dir in build.include_dirs.iter().flatten() {
            let path = self.source(dir);
            ensure!(path.is_dir(), "找不到头文件目录 {}", path.display());
        }
        let images = if let Some(resources) = &self.manifest.resources {
            let images = Images::read(&self.project.root)?;
            let specific = self
                .targets
                .iter()
                .filter_map(|target| resources.targets.as_ref()?.get(&target.target_id))
                .flatten();
            for file in resources.files.iter().flatten().chain(specific) {
                let path = self.source(images.input(file).unwrap_or(file));
                ensure!(path.is_file(), "找不到模块资源 {}", path.display());
            }
            images
        } else {
            Images::default()
        };
        let catalog = catalog::read(&self.project.root).context("Canopus 翻译错误")?;
        let rust = self.manifest.module.language == "rust";
        if catalog.is_some() {
            let header = self.sdk.join("sdk/c/canopus_abi.h");
            let abi = fs::read_to_string(&header)
                .with_context(|| format!("读取 {}", header.display()))?;
            ensure!(
                abi.split_whitespace().any(|s| s == "CANOPUS_LOCALE_EN_US")
                    && (!rust
                        || self
                            .sdk
                            .join("sdk/rust/canopus-runtime/src/i18n.rs")
                            .is_file()),
                "当前 SDK {} 缺少 {} 的 CI18 翻译接口，请为包含 i18n 的工程选择 0.2.1+cc4eb43 或 0.2.1+e311190，并核对依赖提交",
                self.sdk.display(),
                self.manifest.module.language
            );
        }
        let inputs: &[_] = if rust {
            &[
                "sdk/rust/c_shim/canopus_ctor.c",
                "sdk/rust/canopus-abi/src/lib.rs",
            ]
        } else {
            &["sdk/c/canopus_aeabi_mem.c"]
        };
        for file in inputs.iter().chain(
            [
                "sdk/c/canopus_module_entry.h",
                "sdk/c/canopus_services.h",
                "sdk/rust/c_shim/module.ld",
            ]
            .iter(),
        ) {
            let file = self.sdk.join(file);
            ensure!(file.is_file(), "SDK 缺少 {}", file.display());
        }
        Ok(Sources {
            catalog,
            images,
            rust: rust.then(|| self.rust_manifest()).transpose()?,
        })
    }

    fn rust_manifest(&self) -> Result<RustManifest> {
        let path = self.source(&self.manifest.build.sources[0]);
        let mut cargo: toml::Value = fs::read_to_string(&path)
            .with_context(|| format!("读取 Rust 清单 {}", path.display()))?
            .parse()
            .with_context(|| format!("无效的 Rust 清单 {}", path.display()))?;
        ensure!(
            cargo
                .get("lib")
                .and_then(|t| t.get("crate-type"))
                .and_then(|v| v.as_array())
                .is_some_and(|items| items.iter().any(|v| v.as_str() == Some("staticlib"))),
            "{} 需要 [lib] crate-type = [\"staticlib\"]",
            path.display()
        );
        inherit_sources(&path, &mut cargo)?;
        // A copied project can use ordinary registry syntax with an exact
        // SDK version. Supply Cargo's path patches only to this invocation.
        // Existing upstream projects use path deps, which must resolve to the
        // same SDK as the C constructor. Never edit a user's Cargo.toml.
        let mut patches = Vec::new();
        for deps in dependency_tables(&cargo) {
            for (key, dep) in deps {
                let name = dep_name(key, dep);
                if !SDK_CRATES.contains(&name) {
                    continue;
                }
                let expected = self.sdk.join("sdk/rust").join(name);
                ensure!(
                    expected.join("Cargo.toml").is_file(),
                    "SDK 缺少 Rust 库 {name}"
                );
                let version = sdk_crate_version(&self.sdk, &expected.join("Cargo.toml"))?;
                if let Some(url) = dep.get("git").and_then(|v| v.as_str()) {
                    let rev = dep.get("rev").and_then(|v| v.as_str()).unwrap_or_default();
                    ensure!(
                        official_repo(url)
                            && rev.len() == 40
                            && rev.bytes().all(|b| b.is_ascii_hexdigit()),
                        "Rust 依赖 {name} 需要 Canopus 官方仓库与完整 rev，或使用与 SDK 一致的路径"
                    );
                    ensure!(
                        self.commit
                            .as_ref()
                            .is_some_and(|c| rev.eq_ignore_ascii_case(c)),
                        "Rust 依赖 {name} 指定 {rev}，SDK 提交为 {}。请选择同提交的 SDK（内置快照版本 {}+{}）",
                        self.commit.as_deref().unwrap_or("未知"),
                        super::API_VERSION,
                        &rev[..7]
                    );
                } else if let Some(src) = dep.get("path").and_then(|p| p.as_str()) {
                    let actual = path.parent().context("Rust 清单目录无效")?.join(src);
                    ensure!(
                        velalab_toolchain::paths::absolute(&actual).ok().as_ref()
                            == Some(&velalab_toolchain::paths::absolute(&expected)?),
                        "Rust 依赖 {name} 的路径 {} 与所选 SDK 不一致，请指向 {} 或使用 ={}",
                        actual.display(),
                        expected.display(),
                        version
                    );
                } else {
                    let ver = dep
                        .as_str()
                        .or_else(|| dep.get("version").and_then(|p| p.as_str()));
                    ensure!(
                        ver.is_some_and(|v| v.strip_prefix('=') == Some(version.as_str()))
                            && dep.get("registry").is_none(),
                        "Rust 依赖 {name} 请指定所选 SDK 的路径或精确版本 ={}",
                        version
                    );
                    patches.push(format!(
                        "patch.crates-io.{name}.path={}",
                        serde_json::to_string(&expected)?
                    ));
                }
            }
        }
        patches.sort();
        patches.dedup();
        Ok(RustManifest {
            path,
            cargo,
            patches,
        })
    }

    // Keep __FILE__ and Rust panic locations independent of the developer's
    // private SDK/project paths. Longest prefix wins for nested layouts.
    fn path_maps(&self) -> [(&Path, &str); 2] {
        let mut maps = [
            (self.project.root.as_path(), "module"),
            (self.sdk.as_path(), "canopus"),
        ];
        maps.sort_by_key(|(p, _)| p.as_os_str().len());
        maps
    }

    fn cc(&self, tools: &CanopusDetails, target: &TargetPack) -> Result<Command> {
        let mut cmd = process::command(tools.tool("CC")?, &self.project.root);
        cmd.args(ARM).args([
            "-ffreestanding",
            "-fno-common",
            "-fno-builtin",
            "-fno-stack-protector",
            "-fno-unwind-tables",
            "-fno-asynchronous-unwind-tables",
            "-fdata-sections",
            "-ffunction-sections",
            "-Os",
            "-Wall",
            "-Wextra",
        ]);
        if env::var_os("CANOPUS_WERROR").is_some_and(|v| v == "1") {
            cmd.arg("-Werror");
        }
        for (path, label) in self.path_maps() {
            cmd.arg(format!("-ffile-prefix-map={}={label}", path.display()));
        }
        cmd.arg("-I").arg(self.sdk.join("sdk/c"));
        if !self.manifest.is_portable() {
            let generated = self
                .sdk
                .join("targets")
                .join(&target.target_id)
                .join("generated");
            cmd.args(["-DCANOPUS_TARGET=1", "-I"]).arg(generated);
        }
        Ok(cmd)
    }

    pub async fn compile(
        &self,
        tools: &CanopusDetails,
        target: &TargetPack,
        stage: &Path,
        sources: &Sources,
    ) -> Result<Compiled> {
        let mut assets = Vec::new();
        let elf = stage.join("module.elf");
        let catalog = sources.catalog.as_ref();
        if let Some(catalog) = catalog {
            fs::write(stage.join("canopus_strings.h"), &catalog.c)?;
            fs::write(stage.join("canopus_strings.rs"), &catalog.rust)?;
        }
        let mut ld = process::command(tools.tool("LD")?, stage);
        // The SDK's compact ET_REL layout is language-neutral. Applying it
        // to C as well avoids thousands of sections (and loader scratch
        // allocations) in multi-file UI modules. C keeps all constructors.
        ld.arg("-r")
            .arg("-o")
            .arg(&elf)
            .arg("-T")
            .arg(self.sdk.join("sdk/rust/c_shim/module.ld"));
        if let Some(rust) = &sources.rust {
            let (archive, files) = self
                .staticlib(tools, target, stage, rust, catalog.is_some())
                .await?;
            assets = files;
            let shim = stage.join("ctor.o");
            let mut cc = self.cc(tools, target)?;
            cc.arg("-c")
                .arg(self.sdk.join("sdk/rust/c_shim/canopus_ctor.c"))
                .arg("-o")
                .arg(&shim);
            process::run(cc, "编译 Rust 构造器", 120).await?;
            ld.args([
                "--gc-sections",
                "-u",
                "canopus_module_descriptor",
                "-u",
                "canopus_mod_stop",
            ])
            .arg(&shim)
            .arg(archive);
        } else {
            let build = &self.manifest.build;
            let mut list = String::new();
            for (i, src) in build
                .sources
                .iter()
                .map(|src| self.source(src))
                .chain([self.sdk.join("sdk/c/canopus_aeabi_mem.c")])
                .enumerate()
            {
                let mut cc = self.cc(tools, target)?;
                if i < build.sources.len() {
                    if catalog.is_some() {
                        cc.arg("-I").arg(stage);
                    }
                    for dir in build.include_dirs.iter().flatten() {
                        cc.arg("-I").arg(self.source(dir));
                    }
                    for define in build.defines.iter().flatten() {
                        cc.arg(format!("-D{define}"));
                    }
                }
                let obj = format!("unit{i}.o");
                cc.arg("-c").arg(&src).arg("-o").arg(stage.join(&obj));
                process::run(cc, &format!("编译 {}", src.display()), 180).await?;
                list.push_str(&obj);
                list.push('\n');
            }
            // Only ASCII basenames go in the response file, so neither long
            // projects nor the host's quoting rules affect the link.
            fs::write(stage.join("objects.rsp"), list)?;
            ld.arg("@objects.rsp");
        }
        process::run(ld, "链接 ARM 可重定位模块", 180).await?;
        Ok(Compiled { elf, assets })
    }

    async fn staticlib(
        &self,
        tools: &CanopusDetails,
        pack: &TargetPack,
        stage: &Path,
        rust: &RustManifest,
        strings: bool,
    ) -> Result<(PathBuf, Vec<PathBuf>)> {
        let manifest = rust.path.as_path();
        let crate_info = &rust.cargo;
        let name = crate_info
            .get("lib")
            .and_then(|lib| lib.get("name"))
            .or_else(|| crate_info.get("package").and_then(|p| p.get("name")))
            .and_then(|v| v.as_str())
            .context("缺少 Rust crate 名称")?
            .replace('-', "_");
        let cache = self.project.root.join(".velalab/canopus/cargo");
        let mut features = self.manifest.features.clone().unwrap_or_default();
        let declares =
            |table: &str, key: &str| crate_info.get(table).and_then(|t| t.get(key)).is_some();
        if declares("features", "device") {
            features.push("device".into());
        }
        let binding = (!self.manifest.is_portable())
            .then(|| format!("target-{}", pack.target_id.replace('.', "-")));
        let id = if let Some(feature) = binding.as_deref() {
            for deps in dependency_tables(crate_info) {
                for (key, dep) in deps {
                    let name = dep_name(key, dep);
                    if !firmware_bindings(name) {
                        continue;
                    }
                    let optional = dep.get("optional").and_then(|v| v.as_bool()) == Some(true);
                    // Some UI projects enable different crates per display.
                    // Cargo validates even weak feature names on inactive
                    // dependencies. Never activate a dormant binding or
                    // request a feature missing from its SDK manifest.
                    let path = self.sdk.join("sdk/rust").join(name).join("Cargo.toml");
                    let package: toml::Value = fs::read_to_string(path)?.parse()?;
                    if package
                        .get("features")
                        .and_then(|v| v.get(feature))
                        .is_some()
                    {
                        let weak = if optional { "?" } else { "" };
                        features.push(format!("{key}{weak}/{feature}"));
                    }
                }
            }
            if declares("features", feature) {
                features.push(feature.to_owned());
            }
            pack.target_id.as_str()
        } else {
            "portable-thumbv8m"
        };
        let mut cmd = cargo_command(self, tools, &self.project.root, manifest).await?;
        cmd.env_remove("AERIS_COMPILED_THEME");
        let mut assets = Vec::new();
        let mut theme_root = None;
        if dependency_tables(crate_info).any(|deps| {
            deps.iter()
                .any(|(key, dep)| dep_name(key, dep) == "aeris-ui")
        }) && self.project.root.join("aeris.config.toml").is_file()
        {
            let theme =
                aeris::prepare(self, tools, &pack.target_id, stage, manifest, &rust.patches)
                    .await
                    .context("生成 Aeris UI 主题和位图")?;
            cmd.env("AERIS_COMPILED_THEME", theme.code);
            assets = theme.assets;
            theme_root = Some(theme.workspace);
        }
        cmd.args([
            "build",
            "--lib",
            "--release",
            "--no-default-features",
            "--target",
            TRIPLE,
            "--message-format=json-render-diagnostics",
            "--manifest-path",
        ])
        .arg(manifest)
        .arg("--target-dir")
        .arg(&cache);
        for patch in &rust.patches {
            cmd.arg("--config").arg(patch);
        }
        if !features.is_empty() {
            cmd.arg("--features").arg(features.join(","));
        }
        cmd.env("CANOPUS_ROOT", &self.sdk)
            .env("CANOPUS_TARGET_ID", id)
            .env_remove("CANOPUS_STRINGS_RS")
            .env("CC_thumbv8m_main_none_eabi", tools.tool("CC")?)
            .env("AR_thumbv8m_main_none_eabi", tools.tool("AR")?)
            .env("CFLAGS_thumbv8m_main_none_eabi", ARM.join(" "))
            .env("CARGO_PROFILE_RELEASE_PANIC", "abort")
            .env("CARGO_PROFILE_RELEASE_OPT_LEVEL", "z")
            .env("CARGO_PROFILE_RELEASE_LTO", "thin")
            .env("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "1");
        if strings {
            cmd.env("CANOPUS_STRINGS_RS", stage.join("canopus_strings.rs"));
        }
        // Cargo's encoded form preserves a single argument with spaces.
        let mut flags = env::var_os("CARGO_ENCODED_RUSTFLAGS").unwrap_or_else(|| {
            env::var("RUSTFLAGS")
                .unwrap_or_default()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join("\x1f")
                .into()
        });
        if !flags.is_empty() {
            flags.push("\x1f");
        }
        flags.push("-Ctarget-cpu=cortex-m33");
        // file!() and panic sites in dependencies otherwise retain the
        // developer's Cargo cache and neighbouring source checkout paths.
        let mut maps = self
            .path_maps()
            .map(|(p, l)| (p.to_owned(), l.to_owned()))
            .to_vec();
        if let Some(home) = env::var_os("CARGO_HOME")
            .map(PathBuf::from)
            .or_else(|| env::home_dir().map(|dir| dir.join(".cargo")))
        {
            maps.push((home, "cargo".into()));
        }
        if let Some(root) = theme_root {
            maps.push((root, "aeris".into()));
        }
        for deps in dependency_tables(crate_info) {
            for (key, dep) in deps {
                if let Some(p) = dep.get("path").and_then(|v| v.as_str())
                    && let Some(dir) = manifest.parent()
                    && let Ok(src) = velalab_toolchain::paths::absolute(&dir.join(p))
                    && !src.starts_with(&self.sdk)
                    && !src.starts_with(&self.project.root)
                {
                    maps.push((src, format!("dep/{key}")));
                }
            }
        }
        maps.sort_by_key(|(p, _)| p.as_os_str().len());
        maps.dedup();
        for (path, label) in maps {
            flags.push("\x1f--remap-path-prefix=");
            flags.push(path);
            flags.push(format!("={label}"));
        }
        cmd.env("CARGO_ENCODED_RUSTFLAGS", flags);
        let records = cargo_json(
            cmd,
            &stage.join("cargo.jsonl"),
            &format!("构建 Rust 静态库 {name}（{TRIPLE}）"),
            1200,
        )
        .await?;
        // Cargo emits compiler-artifact even on a cache hit. Match the
        // current manifest as well as the crate name. Check indirect or
        // workspace-inherited SDK crates after Cargo resolves all patches.
        let expected = format!("lib{name}.a");
        let manifest = velalab_toolchain::paths::absolute(manifest)?;
        let mut archive = None;
        for line in records.lines() {
            let msg: serde_json::Value =
                serde_json::from_str(&line?).context("Cargo 构建消息格式无效")?;
            if msg["reason"] != "compiler-artifact" {
                continue;
            }
            let source = Path::new(
                msg["manifest_path"]
                    .as_str()
                    .context("Cargo 未报告产物来源")?,
            );
            let Some(lib) = msg["target"]["name"].as_str() else {
                continue;
            };
            let dep = lib.replace('_', "-");
            if SDK_CRATES.contains(&dep.as_str())
                && velalab_toolchain::paths::absolute(source)? != manifest
            {
                let package = msg["package_id"]
                    .as_str()
                    .context("缺少 Cargo package_id")?;
                let git = package
                    .strip_prefix("git+")
                    .and_then(|p| p.split_once("?rev="))
                    .is_some_and(|(repo, r)| {
                        official_repo(repo)
                            && self.commit.as_ref().is_some_and(|c| {
                                r.split('#')
                                    .next()
                                    .is_some_and(|rev| rev.eq_ignore_ascii_case(c))
                            })
                    });
                let sdk = self.sdk.join("sdk/rust").join(&dep).join("Cargo.toml");
                ensure!(
                    git || velalab_toolchain::paths::absolute(source)?
                        == velalab_toolchain::paths::absolute(&sdk)?,
                    "Cargo 解析到的 {dep} 与 SDK 不符，实际为 {package}，预期 {} 或对应的 Git 提交",
                    sdk.display()
                );
                if firmware_bindings(&dep) {
                    check_binding(&dep, &msg, &cache, binding.as_deref())?;
                }
            }
            if lib != name
                || !msg["target"]["crate_types"]
                    .as_array()
                    .is_some_and(|types| types.iter().any(|t| t == "staticlib"))
                || velalab_toolchain::paths::absolute(source)? != manifest
            {
                continue;
            }
            archive = msg["filenames"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| p.as_str().map(PathBuf::from))
                .find(|p| p.ends_with(&expected) && p.is_file());
        }
        let archive =
            archive.with_context(|| format!("Cargo 未报告当前模块的静态库 {expected}"))?;
        ensure!(
            velalab_toolchain::paths::absolute(&archive)?
                .starts_with(velalab_toolchain::paths::absolute(&cache)?),
            "Cargo 返回的库不在指定构建目录 {}",
            archive.display()
        );
        Ok((archive, assets))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_requested_device_binding_may_reach_the_linker() -> Result<()> {
        let name = "canopus-target-generated";
        let cache = Path::new("cache");
        let expected = "target-xiaomi-band-11-4-100-179";
        let other = "target-xiaomi-band-10-pro-3-101-036";
        let file = cache.join(TRIPLE).join("release/deps/libbinding.rlib");
        let mut msg =
            serde_json::json!({"features":["default", expected], "filenames":[file], "fresh":true});
        check_binding(name, &msg, cache, Some(expected))?;
        assert!(check_binding(name, &msg, cache, None).is_err());
        for wrong in [vec![], vec![other], vec![expected, other]] {
            msg["features"] = serde_json::json!(wrong);
            assert!(check_binding(name, &msg, cache, Some(expected)).is_err());
        }
        msg["filenames"] = serde_json::json!([cache.join("release/deps/libhost.rlib")]);
        check_binding(name, &msg, cache, None)?;
        Ok(())
    }
}
