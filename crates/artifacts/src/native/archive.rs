// SPDX-License-Identifier: AGPL-3.0-only
//! Index the TAR once. Bytes stay borrowed from the input for all targets.
use super::{NativeManifest, NativeTarget, RESOURCE_MAX, Resource, catalog, valid_module_id};
use crate::check_resource_name;
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Cursor};

type Files<'a> = BTreeMap<String, &'a [u8]>;

pub(super) struct Package<'a> {
    files: Files<'a>,
    resources: BTreeMap<String, String>,
    lifecycle: u32,
}

#[derive(Deserialize)]
struct Manifest {
    schema: u32,
    resources: Option<Vec<Declaration>>,
    #[serde(flatten)]
    info: NativeManifest,
}

#[derive(Debug, Deserialize)]
pub(super) struct Declaration {
    path: String,
    sha256: String,
    media_type: String,
    target_backend: Option<String>,
}

fn index(data: &[u8]) -> Result<Files<'_>> {
    let mut files = Files::new();
    for entry in tar::Archive::new(Cursor::new(data)).entries_with_seek()? {
        let entry = entry?;
        let name = String::from_utf8(entry.path_bytes().into_owned())?;
        ensure!(
            entry.header().entry_type() == tar::EntryType::Regular
                && !name.contains(['\\', '\0'])
                && !name.split('/').any(|s| matches!(s, "" | "." | "..")),
            "Canopus 条目无效 {name:?}"
        );
        let start = usize::try_from(entry.raw_file_position())?;
        let size = usize::try_from(entry.size())?;
        let bytes = data
            .get(start..)
            .and_then(|s| s.get(..size))
            .with_context(|| format!("Canopus 条目被截断 {name}"))?;
        ensure!(files.insert(name, bytes).is_none(), "Canopus 包路径重复");
    }
    Ok(files)
}

fn verified<'a>(files: &Files<'a>, path: &str, expected: &str) -> Result<&'a [u8]> {
    let bytes = *files
        .get(path)
        .with_context(|| format!("Canopus 缺少 {path}"))?;
    ensure!(
        format!("{:x}", Sha256::digest(bytes)).eq_ignore_ascii_case(expected),
        "Canopus 文件 SHA-256 不符 {path}"
    );
    Ok(bytes)
}

// Flat resources and resources/common are shared. A target-specific file
// overrides a shared basename, never a second file from the same layer.
fn scope(path: &str) -> Result<(Option<&str>, &str)> {
    let rel = path
        .strip_prefix("resources/")
        .context("Canopus 资源不在 resources 目录")?;
    let name = rel.rsplit('/').next().unwrap();
    ensure!(
        (1..=255).contains(&name.len()),
        "Canopus 资源名长度无效 {path}"
    );
    let target = rel
        .split_once('/')
        .map(|(s, _)| s)
        .filter(|s| *s != "common");
    Ok((target, name))
}

pub(super) fn open(data: &[u8]) -> Result<(NativeManifest, Package<'_>)> {
    if !super::native_header(data) {
        return Err(super::unsupported_container());
    }
    let files = index(data)?;
    let json = files
        .get("manifest.json")
        .context("原生 .canopus 缺少 manifest.json")?;
    ensure!(json.len() <= 4 * 1024 * 1024, "Canopus 清单过大");
    let Manifest {
        schema,
        resources,
        mut info,
    } = serde_json::from_slice(json)?;
    ensure!(
        schema == 1 && valid_module_id(&info.module_id),
        "Canopus 清单版本或模块 ID 无效"
    );
    ensure!(
        info.canopus_abi == super::ABI_MAJOR.to_string(),
        "不支持 Canopus ABI {}",
        info.canopus_abi
    );
    let lifecycle = match info.lifecycle.as_str() {
        "removable" => 0,
        "resident-after-activation" => 1,
        "always-resident" => 2,
        "patch-reboot-required" => 3,
        other => bail!("未知 Canopus 生命周期 {other}"),
    };

    let mut declarations = resources.unwrap_or_default();
    let mut hashes = BTreeMap::new();
    if let Some(app) = &mut info.native_app {
        declarations.extend(app.resources.take().into_iter().flatten());
        if let Some(extra) = app.resource_hashes.take() {
            hashes = extra;
        }
    }
    ensure!(
        declarations.len() + hashes.len() <= 256,
        "Canopus 资源数量过多"
    );
    for entry in declarations {
        let (target, _) = scope(&entry.path)?;
        ensure!(
            !entry.media_type.is_empty()
                && entry
                    .target_backend
                    .as_deref()
                    .is_none_or(|t| Some(t) == target),
            "Canopus 资源类型或目标无效 {}",
            entry.path
        );
        if let Some(other) = hashes.get(&entry.path) {
            ensure!(
                entry.sha256.eq_ignore_ascii_case(other),
                "资源摘要声明冲突 {}",
                entry.path
            );
        } else {
            hashes.insert(entry.path, entry.sha256);
        }
    }
    for (path, hash) in &hashes {
        scope(path)?;
        ensure!(
            verified(&files, path, hash)?.len() <= RESOURCE_MAX,
            "Canopus 资源过大 {path}"
        );
    }
    for path in files.keys() {
        if path == "resources" || path.starts_with("resources/") {
            ensure!(hashes.contains_key(path), "Canopus 资源未声明 {path}");
        }
    }
    Ok((
        info,
        Package {
            files,
            resources: hashes,
            lifecycle,
        },
    ))
}

fn matches_id(field: &[u8], id: &str) -> bool {
    !id.contains('\0')
        && field
            .strip_prefix(id.as_bytes())
            .is_some_and(|pad| !pad.is_empty() && pad.iter().all(|&b| b == 0))
}

impl<'a> Package<'a> {
    pub(super) fn verify(&self, target: &NativeTarget, module: &str) -> Result<(&'a [u8], u32)> {
        let elf = verified(&self.files, &target.path, &target.sha256)?;
        ensure!(
            elf.starts_with(b"\x7fELF") && elf.len() <= 4 * 1024 * 1024,
            "Canopus ELF 无效或过大"
        );
        let receipt = verified(&self.files, &target.receipt_path, &target.receipt_sha256)?;
        ensure!(
            receipt.len() == 176 && receipt.starts_with(b"CMI2"),
            "CMI2 收据无效"
        );
        let version = u32::from_le_bytes(receipt[20..24].try_into()?);
        let words = [2, 176, 0, self.lifecycle, version, elf.len() as u32, 0];
        ensure!(
            receipt[4..32]
                .chunks_exact(4)
                .zip(words)
                .all(|(b, w)| b == w.to_le_bytes())
                && matches_id(&receipt[32..64], module)
                && matches_id(&receipt[64..112], &target.target_id)
                && receipt[112..144] == hex::decode(&target.firmware_sha256)?
                && receipt[144..176] == hex::decode(&target.sha256)?,
            "CMI2 收据与清单或 ELF 不符"
        );
        Ok((elf, version))
    }

    pub(super) fn resources(&self, target: &str) -> Result<Vec<Resource>> {
        let mut common = BTreeMap::new();
        let mut specific = BTreeMap::new();
        for (path, hash) in &self.resources {
            let (layer, name) = scope(path)?;
            let selected = match layer {
                None => &mut common,
                Some(t) if t == target => &mut specific,
                Some(_) => continue,
            };
            ensure!(
                selected.insert(name, (self.files[path], hash)).is_none(),
                "同一层的资源文件名冲突 {name}"
            );
        }
        common.extend(specific);
        common
            .into_iter()
            .map(|(name, (data, hash))| {
                check_resource_name(name)?;
                Ok(Resource {
                    name: name.to_owned(),
                    bytes: data.len(),
                    sha256: hash.to_ascii_lowercase(),
                    catalog: (name == "i18n.bin")
                        .then(|| catalog(data))
                        .transpose()
                        .context("检查 i18n.bin")?,
                })
            })
            .collect()
    }
}
