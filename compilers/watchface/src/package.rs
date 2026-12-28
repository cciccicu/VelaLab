//! Read only the metadata and one identified runtime entry. Never extract arbitrary
//! ZIP members or imply that an unsigned archive can be submitted to a store.
use crate::{files, xml};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::io::{Cursor, Read};
use zip::ZipArchive;

#[derive(Serialize)]
pub struct Package {
    bytes: usize,
    entries: usize,
    runtime_path: String,
    description_id: Option<String>,
    manifest_id: Option<String>,
}

impl Package {
    pub fn check_id(&self, id: &str) -> Result<()> {
        if let Some(named) = numbered_bin(&self.runtime_path) {
            ensure!(
                named == id,
                "分发包文件名中的 ID {named:?} 与运行时 ID {id:?} 不符"
            );
        }
        for (name, value) in [
            ("description.xml", &self.description_id),
            ("manifest.xml", &self.manifest_id),
        ] {
            if let Some(value) = value {
                ensure!(
                    value == id,
                    "分发包 {name} 的 ID {value:?} 与运行时 ID {id:?} 不符"
                );
            }
        }
        Ok(())
    }
}

// AstroBox MWZ packages use a root-level decimal file name and manifest.xml.
// Some authoring tools call the payload face.bin or resource.bin instead.
fn numbered_bin(name: &str) -> Option<&str> {
    let (id, ext) = name.rsplit_once('.')?;
    (ext.eq_ignore_ascii_case("bin") && !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
        .then_some(id)
}

fn accept_id(slot: &mut Option<String>, value: &str, name: &str) -> Result<()> {
    let value = value.trim();
    ensure!(
        !value.is_empty() && value.bytes().all(|c| c.is_ascii_digit()),
        "{name} 中的 ID 为空或不是十进制数字"
    );
    ensure!(
        slot.as_deref().is_none_or(|previous| previous == value),
        "{name} 中有相互矛盾的 ID"
    );
    *slot = Some(value.to_owned());
    Ok(())
}

pub fn load(data: &[u8]) -> Result<(Vec<u8>, Package)> {
    ensure!(
        data.starts_with(b"PK\x03\x04"),
        "分发包应为 ZIP，原始运行时文件请去掉 --package"
    );
    let mut archive = ZipArchive::new(Cursor::new(data)).context("ZIP 目录损坏")?;
    ensure!(archive.len() <= 4096, "分发包条目过多");
    let mut meta = Package {
        bytes: data.len(),
        entries: archive.len(),
        runtime_path: String::new(),
        description_id: None,
        manifest_id: None,
    };
    let mut binary = None;
    let mut seen = std::collections::HashSet::new();
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .with_context(|| format!("ZIP 条目 {i} 无法读取"))?;
        let folder = entry.is_dir();
        let name = entry
            .name()
            .strip_suffix('/')
            .unwrap_or(entry.name())
            .to_owned();
        files::relative_name(&name)?;
        ensure!(
            entry
                .unix_mode()
                .is_none_or(|mode| mode & 0o170000 != 0o120000),
            "分发包不允许符号链接 {name}"
        );
        if folder {
            continue;
        }
        let key = name.to_lowercase();
        ensure!(seen.insert(key.clone()), "ZIP 同名条目 {name}");
        ensure!(
            !matches!(key.as_str(), "manifest.json" | "manifest-watch.json"),
            "检测到快应用清单，不能当作表盘分发包"
        );
        let limit = match key.as_str() {
            "resource.bin" | "face.bin" | "resources/resource.bin" => files::MAX_FACE,
            s if numbered_bin(s).is_some() => files::MAX_FACE,
            "description.xml" | "manifest.xml" | "resources/manifest.xml" => 1024 * 1024,
            _ => continue,
        };
        let size = entry.size();
        ensure!(size <= limit as u64, "ZIP 条目 {name} 过大");
        let mut bytes = vec![];
        entry
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)
            .with_context(|| format!("读取 ZIP 条目 {name} 失败"))?;
        ensure!(bytes.len() as u64 == size, "ZIP 条目 {name} 长度不符");
        if key.ends_with(".bin") {
            ensure!(binary.is_none(), "分发包含多个候选运行时文件");
            meta.runtime_path = name;
            binary = Some(bytes);
        } else {
            let text = xml::decode(&bytes).with_context(|| name.clone())?;
            let doc = xml::parse(&text).with_context(|| name.clone())?;
            let root = doc.root_element();
            if key == "description.xml" {
                for node in root
                    .children()
                    .filter(|n| n.has_tag_name("_id") || n.has_tag_name("id"))
                {
                    ensure!(
                        node.children().all(|n| n.is_text()),
                        "description.xml 的 ID 应为纯文本"
                    );
                    accept_id(&mut meta.description_id, node.text().unwrap_or(""), &name)?;
                }
            } else if let Some(id) = root.attribute("id") {
                accept_id(&mut meta.manifest_id, id, &name)?;
            }
        }
    }
    ensure!(
        seen.contains("description.xml")
            || seen.contains("manifest.xml")
            || seen.contains("resources/manifest.xml"),
        "缺少可识别的分发元数据"
    );
    Ok((binary.context("分发包缺少可识别的 .bin 运行时文件")?, meta))
}
