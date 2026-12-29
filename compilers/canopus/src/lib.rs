//! One validated module/SDK snapshot for target discovery and native builds.
//! The published libraries have the same schemas, planner, verifier and CMI2
//! writer as the SDK snapshots. No shell, CLI subcommands or SDK update checks.
use anyhow::{Context, Result, ensure};
use canopus_core::{
    model::{ModuleManifest, TargetPack},
    planner,
    registry::{discover_target_dir, load_target_pack},
    schema::{self, SchemaKind},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};
use velalab_toolchain::paths;

mod aeris;
mod build;
pub mod sdk;
pub use build::{Artifact, compile};
mod create;
pub use create::create;
pub(crate) mod catalog;
pub(crate) mod compile;
mod images;
pub(crate) mod package;
pub(crate) mod source;

pub(crate) const TRIPLE: &str = "thumbv8m.main-none-eabi";
pub(crate) const API_VERSION: &str = "0.2.1";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Target {
    pub target_id: String,
    pub target_pack_revision: u32,
    pub firmware_sha256: String,
    pub firmware_version: String,
    pub firmware_build: String,
    pub board_revision: Option<String>,
    pub module_abi: u32,
    pub loader: String,
    pub static_test_abi: bool,
    pub module_id: String,
    pub module_version: String,
    pub module_version_code: u32,
    pub language: String,
    pub portable: bool,
    pub canopus_abi: String,
    pub sdk_commit: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Module {
    pub root: PathBuf,
    pub entry: PathBuf,
}

impl Module {
    fn from_entry(entry: &Path) -> Result<Self> {
        let entry = paths::absolute(entry)?;
        let root = entry
            .parent()
            .context("Canopus 清单缺少工程目录")?
            .to_owned();
        Ok(Self { root, entry })
    }
}

pub fn read_manifest(entry: &Path) -> Result<toml::Value> {
    let data: toml::Value = std::str::from_utf8(&paths::read(entry)?)?
        .trim_start_matches('\u{feff}')
        .parse()?;
    let module = data
        .get("module")
        .and_then(|m| m.as_table())
        .context("缺少 [module]")?;
    let id = module
        .get("id")
        .and_then(|id| id.as_str())
        .context("缺少 module.id")?;
    ensure!(artifacts::valid_module_id(id), "无效的 module.id {id}");
    ensure!(
        module.contains_key("version") || data.get("build").is_some(),
        "缺少模块版本和构建配置"
    );
    Ok(data)
}

pub(crate) struct Plan {
    pub project: Module,
    pub sdk: PathBuf,
    pub commit: Option<String>,
    pub manifest: ModuleManifest,
    pub packs: Vec<TargetPack>,
    pub targets: Vec<Target>,
    _sdk_lock: Option<fs::File>,
}

pub(crate) fn manifest(entry: &Path) -> Result<ModuleManifest> {
    let value = serde_json::to_value(read_manifest(entry)?)?;
    schema::validate(SchemaKind::Module, &value)
        .with_context(|| format!("Canopus 工程声明不符合 SDK 规范 {}", entry.display()))?;
    let manifest: ModuleManifest = serde_json::from_value(value)?;
    if manifest.module.language == "rust" {
        let src = &manifest.build.sources;
        ensure!(
            src.len() == 1 && Path::new(&src[0]).ends_with("Cargo.toml"),
            "Rust 模块的 build.sources 必须只指定一份 Cargo.toml"
        );
    }
    Ok(manifest)
}

pub(crate) fn packs(root: &Path, selected: Option<&[String]>) -> Result<Vec<TargetPack>> {
    let dir = root.join("targets");
    let mut packs = Vec::new();
    for item in
        fs::read_dir(&dir).with_context(|| format!("读取 SDK 目标目录 {}", dir.display()))?
    {
        let item = item?;
        let name = item.file_name();
        if selected.is_some_and(|ids| !ids.iter().any(|id| name == id.as_str())) {
            continue;
        }
        if !item.file_type()?.is_dir() || name.to_string_lossy().starts_with(['_', '.']) {
            continue;
        }
        // The upstream list function warns and skips malformed packs. Surface
        // those errors here instead of reporting a smaller compatibility set.
        let path = discover_target_dir(&item.path())?.manifest;
        let pack =
            load_target_pack(&path).with_context(|| format!("无效 SDK 目标 {}", path.display()))?;
        let id = &pack.target_id;
        ensure!(
            name.to_str() == Some(id)
                && !id.is_empty()
                && id.len() < 32
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
            "SDK 目标 ID {id:?} 与目录或 ABI 不符 {}",
            path.display()
        );
        ensure!(
            pack.revision > 0
                && pack.firmware_sha256.len() == 64
                && pack.firmware_sha256.bytes().all(|b| b.is_ascii_hexdigit()),
            "SDK 目标 {id} 缺少有效修订号或固件 SHA-256"
        );
        packs.push(pack);
    }
    packs.sort_by(|a, b| a.target_id.cmp(&b.target_id));
    ensure!(
        !packs.is_empty(),
        "SDK 中找不到任何固件目标 {}",
        dir.display()
    );
    Ok(packs)
}

fn check_header(sdk: &Path, id: &str) -> Result<()> {
    let header = sdk
        .join("targets")
        .join(id)
        .join("generated/canopus_target_config.h");
    ensure!(
        header.is_file(),
        "SDK 目标 {id} 缺少生成头文件 {}",
        header.display()
    );
    Ok(())
}

impl Plan {
    pub fn load(project: Module, sdk: PathBuf, commit: Option<String>) -> Result<Self> {
        let manifest = manifest(&project.entry)?;
        let packs = packs(&sdk, None)?;
        Self::from_manifest(project, manifest, sdk, commit, packs)
    }

    fn from_manifest(
        project: Module,
        manifest: ModuleManifest,
        sdk: PathBuf,
        commit: Option<String>,
        packs: Vec<TargetPack>,
    ) -> Result<Self> {
        let rows = planner::expand(&manifest, &packs)
            .map_err(anyhow::Error::msg)
            .with_context(|| format!("计算模块 {} 的 Canopus 构建计划", manifest.module.id))?;
        let mut seen = HashSet::new();
        let mut targets = Vec::new();
        for row in rows {
            let pack = packs
                .iter()
                .find(|p| p.target_id == row.target_id)
                .context("SDK 目标缺失")?;
            if pack.status.as_deref() == Some("frozen") {
                continue;
            }
            if !manifest.is_portable() {
                check_header(&sdk, &pack.target_id)?;
            }
            ensure!(
                seen.insert(&pack.target_id),
                "重复的构建目标 {}",
                pack.target_id
            );
            // target.toml module_abi is the target pack's module interface;
            // it is distinct from the public Canopus ABI and CQD1 revision.
            ensure!(
                pack.module_abi == 1,
                "SDK 目标 {} 声明 module_abi={}，内置目标接口仅支持 1",
                pack.target_id,
                pack.module_abi
            );
            ensure!(
                pack.architecture == "armv8-m.main"
                    && pack.cpu == "cortex-m33"
                    && pack.instruction_set == "thumb2"
                    && pack.endianness == "little"
                    && pack.float_abi == "soft"
                    && pack
                        .loader_profile
                        .as_ref()
                        .is_none_or(|p| p.elf_class == 32
                            && p.elf_machine == "ARM"
                            && p.elf_type == "ET_REL"
                            && p.endianness.as_deref().is_none_or(|s| s == "little")
                            && p.constructor_discovery == "init_array"),
                "目标 {} 与 Cortex-M33 Thumb 软浮点 ELF32 ET_REL 构建不兼容",
                pack.target_id
            );
            targets.push(Target {
                target_id: row.target_id,
                target_pack_revision: row.target_pack_revision,
                firmware_sha256: row.firmware_sha256,
                firmware_version: pack.firmware_version.clone(),
                firmware_build: pack.firmware_build.clone(),
                board_revision: pack.board_revision.clone(),
                module_abi: pack.module_abi,
                loader: pack.loader.clone(),
                static_test_abi: pack.static_test_abi.unwrap_or(false),
                module_id: row.module_id,
                module_version: row.module_version,
                module_version_code: row.module_version_code,
                language: manifest.module.language.clone(),
                portable: manifest.is_portable(),
                canopus_abi: manifest.module.canopus_abi.clone(),
                sdk_commit: commit.clone(),
            });
        }
        ensure!(
            !targets.is_empty(),
            "模块 {} 与 SDK 没有可用的非冻结固件目标",
            manifest.module.id
        );
        if let Some(map) = manifest.resources.as_ref().and_then(|r| r.targets.as_ref()) {
            for id in map.keys() {
                ensure!(
                    packs.iter().any(|p| p.target_id == *id),
                    "资源引用了未注册的 target_id {id:?}"
                );
            }
        }
        Ok(Self {
            project,
            sdk,
            commit,
            manifest,
            packs,
            targets,
            _sdk_lock: None,
        })
    }

    pub fn select(&self, id: &str) -> Result<&TargetPack> {
        let pack = self
            .packs
            .iter()
            .find(|p| p.target_id == id)
            .with_context(|| {
                format!("SDK 未登记 {id:?}，请从当前 SDK 的编译目标中选择完整固件 ID")
            })?;
        ensure!(
            pack.status.as_deref() != Some("frozen"),
            "SDK 目标 {id} 已冻结"
        );
        ensure!(
            !self.manifest.is_portable() || pack.loads_portable(),
            "目标 {id} 的加载器 {} 不支持 portable 模块，请在工程中使用 kind = \"target\" 和 [targets].include 指定精确目标后重新构建",
            pack.loader
        );
        ensure!(
            self.targets.iter().any(|row| row.target_id == id),
            "目标 {id:?} 不在工程与 SDK 的构建计划中，请查询工程支持的完整固件 ID"
        );
        Ok(pack)
    }

    /// Resolve the entire selection before invoking even the first compiler.
    /// The archive and its name should not depend on command-line order.
    pub fn selection(&self, ids: &str) -> Result<Vec<&TargetPack>> {
        let mut packs = std::collections::BTreeMap::new();
        for id in ids.split(',').map(str::trim) {
            ensure!(!id.is_empty(), "构建目标列表中不能有空 target_id");
            ensure!(
                packs.insert(id, self.select(id)?).is_none(),
                "构建目标重复 {id}"
            );
        }
        Ok(packs.into_values().collect())
    }

    pub fn source(&self, path: &str) -> PathBuf {
        self.project
            .root
            .join(path.replace("${CANOPUS_ROOT}", &self.sdk.to_string_lossy()))
    }
}

#[cfg(test)]
mod tests;
