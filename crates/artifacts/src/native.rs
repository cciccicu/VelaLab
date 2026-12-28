// SPDX-License-Identifier: AGPL-3.0-only
//! Project- and SDK-independent inspection. Use AstroBox's actual selection
//! and flattening rules, then validate the selected bytes as the loader will.
use super::{check_resource_name, elf};
use anyhow::{Context, Result, ensure};
use corelib::device::canopus::package;
use serde::{Deserialize, Serialize};
use std::{fmt::Write, io::Read};

#[derive(Debug, Serialize, Deserialize)]
pub struct NativeTarget {
    pub target_id: String,
    pub firmware_sha256: String,
    pub target_pack_revision: Option<u32>,
    pub path: String,
    pub sha256: String,
    pub receipt_path: String,
    pub receipt_sha256: String,
    // Only host observations may populate these fields.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub elf: Option<elf::Elf>,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub resources: Option<Vec<Resource>>,
}

#[derive(Debug, Serialize)]
pub struct Resource {
    pub name: String,
    pub bytes: usize,
    pub sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog: Option<Languages>,
}

#[derive(Debug, Serialize)]
pub struct Languages {
    pub keys: u32,
    pub locales: Vec<String>,
}

// runtime/i18n/canopus_catalog.c accepts <=16 pools, each with exactly
// 'count' NUL-terminated UTF-8 strings at 16-bit offsets.
fn catalog(data: &[u8]) -> Result<Languages> {
    let word = |i: usize| -> Result<u32> {
        Ok(u32::from_le_bytes(
            data.get(i..i + 4).context("CI18 索引被截断")?.try_into()?,
        ))
    };
    ensure!(data.starts_with(b"CI18"), "缺少 CI18 文件头");
    let keys = word(4)?;
    let count = word(8)? as usize;
    ensure!(
        (1..=4096).contains(&keys) && (1..=16).contains(&count),
        "CI18 语言或词条数量无效"
    );
    let header = 12 * (count + 1);
    let mut locales = Vec::new();
    for slot in 1..=count {
        let record = 12 * slot;
        let id = word(record)?;
        let offset = word(record + 4)? as usize;
        let length = word(record + 8)? as usize;
        ensure!(
            (header..=header + (count - 1) * 65535).contains(&offset)
                && (keys as usize..=65535).contains(&length),
            "CI18 语言 {id} 的偏移或长度无效"
        );
        let pool = data
            .get(offset..offset + length)
            .context("CI18 语言数据被截断")?;
        std::str::from_utf8(pool).context("CI18 翻译不是 UTF-8")?;
        ensure!(
            pool.last() == Some(&0) && pool.iter().filter(|&&b| b == 0).count() == keys as usize,
            "CI18 语言 {id} 的词条数量或结束符无效"
        );
        let locale = match id {
            1 => "en-US".to_owned(),
            2 => "zh-CN".to_owned(),
            3 => "zh-TW".to_owned(),
            4 => "ja-JP".to_owned(),
            _ => format!("locale-{id}"),
        };
        ensure!(
            id > 0 && !locales.contains(&locale),
            "CI18 语言 ID {id} 重复或无效"
        );
        locales.push(locale);
    }
    ensure!(
        locales.iter().any(|l| l == "en-US"),
        "CI18 缺少默认语言 en-US"
    );
    Ok(Languages { keys, locales })
}

fn summarize(resource: package::InstallResource) -> Result<Resource> {
    let package::InstallResource { name, data, sha256 } = resource;
    check_resource_name(&name)?;
    let mut digest = String::with_capacity(64);
    for byte in sha256 {
        write!(digest, "{byte:02x}")?;
    }
    Ok(Resource {
        catalog: (name == "i18n.bin")
            .then(|| catalog(&data))
            .transpose()
            .context("检查 i18n.bin")?,
        name,
        bytes: data.len(),
        sha256: digest,
    })
}

#[derive(Debug, Serialize, Deserialize)]
pub struct NativeManifest {
    pub module_id: String,
    pub version: Option<String>,
    pub version_code: Option<u32>,
    pub lifecycle: String,
    pub canopus_abi: String,
    pub artifacts: Vec<NativeTarget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_manager_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_app: Option<NativeApp>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct NativeApp {
    pub app_id: Option<String>,
    pub name: Option<String>,
    pub entry: Option<String>,
    pub icon: Option<String>,
    pub role: Option<String>,
}

pub fn native_header(data: &[u8]) -> bool {
    data.get(257..262) == Some(b"ustar") && !data.starts_with(b"PK\x03\x04")
}

pub fn unsupported_container() -> anyhow::Error {
    anyhow::anyhow!(
        "无法识别原生 Canopus TAR，请检查文件是否完整，并使用 SDK 直接生成的 .canopus 包。其他分发封装不支持本地安装"
    )
}

fn manifest(data: &[u8]) -> Result<NativeManifest> {
    if !native_header(data) {
        return Err(unsupported_container());
    }
    let mut archive = tar::Archive::new(data);
    for entry in archive.entries()? {
        let entry = entry.context("原生 .canopus 需要 TAR 容器")?;
        if entry.path_bytes().as_ref() == b"manifest.json" {
            ensure!(entry.size() <= 4 * 1024 * 1024, "Canopus 清单过大");
            return Ok(serde_json::from_reader(entry.take(4 * 1024 * 1024))?);
        }
    }
    anyhow::bail!("原生 .canopus 缺少 manifest.json")
}

pub fn prepare_native(data: &[u8], target: &str) -> Result<(String, u32)> {
    let info = native(data, Some(target))?;
    Ok((
        info.module_id,
        info.version_code.context("缺少 CMI2 版本号")?,
    ))
}

/// Without a target, validate every declared choice without selecting a device.
pub fn native(data: &[u8], target: Option<&str>) -> Result<NativeManifest> {
    let mut info = manifest(data).context("无法读取 Canopus 清单")?;
    ensure!(!info.artifacts.is_empty(), "Canopus 包没有构建目标");
    if let Some(id) = target {
        ensure!(
            info.artifacts.iter().any(|a| a.target_id == id),
            "Canopus 包 {} 没有精确目标 {id:?}，包内目标为 {:?}",
            info.module_id,
            info.artifacts
                .iter()
                .map(|a| &a.target_id)
                .collect::<Vec<_>>()
        );
    }
    for artifact in &mut info.artifacts {
        let id = &artifact.target_id;
        if target.is_some_and(|t| t != id) {
            continue;
        }
        ensure!(
            artifact.target_pack_revision != Some(0),
            "Canopus 目标 {id:?} 的目标包修订号为零"
        );
        let selected = package::prepare_install(data, id)
            .map_err(anyhow::Error::msg)
            .with_context(|| format!("Canopus 包校验失败，目标 {id:?}"))?;
        // Core has checked CMI2 length, lifecycle, identity, firmware and
        // artifact hashes. Older manifests omit version_code, CMI2 never does.
        let version = u32::from_le_bytes(selected.receipt[20..24].try_into()?);
        ensure!(
            version != 0
                && selected.module_id == info.module_id
                && info.version_code.is_none_or(|v| v == version),
            "Canopus 收据中的模块或版本不一致"
        );
        info.version_code = Some(version);
        artifact.elf = Some(
            elf::inspect(
                &selected.artifact,
                &info.module_id,
                id,
                info.version.as_deref(),
            )
            .with_context(|| format!("检查 {} 的 ELF，目标 {id}", info.module_id))?,
        );
        let mut files = selected
            .resources
            .into_iter()
            .map(summarize)
            .collect::<Result<Vec<_>>>()
            .with_context(|| format!("检查 {} 的资源，目标 {id}", info.module_id))?;
        files.sort_by(|a, b| a.name.cmp(&b.name));
        artifact.resources = Some(files);
    }
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_flat_and_match_supervisor_limits() {
        for name in [
            "",
            ".",
            ".hidden",
            "你好.png",
            "folder/name",
            "space name",
            &"a".repeat(64),
        ] {
            assert!(check_resource_name(name).is_err(), "{name}");
        }
        for name in ["goal.txt", "A-1_b.png", &"a".repeat(63)] {
            check_resource_name(name).unwrap();
        }
    }

    #[test]
    fn ci18_all_pools_must_load() {
        let mut bytes = b"CI18".to_vec();
        bytes.extend(
            [2u32, 2, 1, 36, 4, 2, 40, 6]
                .into_iter()
                .flat_map(u32::to_le_bytes),
        );
        bytes.extend("A\0B\0好\0!\0".as_bytes());
        assert_eq!(catalog(&bytes).unwrap().locales, ["en-US", "zh-CN"]);
        for n in 0..bytes.len() {
            assert!(catalog(&bytes[..n]).is_err());
        }
        for (idx, b) in [
            (0, 1),
            (4, 3),
            (8, 0),
            (12, 2),
            (16, 35),
            (20, 3),
            (32, 255),
            (40, 255),
            (45, 1),
        ] {
            let mut bad = bytes.clone();
            bad[idx] = b;
            assert!(catalog(&bad).is_err(), "{idx}");
        }
    }
}
