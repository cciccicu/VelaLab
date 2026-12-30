//! GMF's editable wfDef.json. Resource indices and cached property bytes
//! belong to the previous build. Resolve the named artwork and typed fields
//! afresh, never transplant opaque binary records into a different layout.
use super::{
    super::{
        assets::{self, InputImage, Inputs},
        images::Codec,
    },
    Action, Binding, Format, GroupStyle, ImageMode, Kind, NumberOrigin, Page, Panel, Pointer,
    Project, Theme, Widget, files,
    profiles::{Encoding, Selection},
    resource, source, validate_id,
};
use crate::{
    engine::model::{Align, DigitRun, FrameMap, Geometry, ImageRef, Location, Progress},
    scale::{Limit, Scale},
};
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::path::{Path, PathBuf};

mod controls;
mod groups;
mod lists;
mod options;
mod records;
mod screens;
mod tables;

use tables::Tables;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Extra {
    idx: u32,
    raw: String,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ChildRef {
    #[serde(deserialize_with = "signed_word")]
    x: i16,
    #[serde(deserialize_with = "signed_word")]
    y: i16,
    group_index: u32,
    group_id: u8,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Editable {
    idx: u32,
    raw: String,
    kind: Option<String>,
    target_pairs: Option<Vec<ChildRef>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Definition {
    name: String,
    id: String,
    preview_img: String,
    version: Option<u32>,
    device_type: Option<String>,
    #[serde(default)]
    force_index256: bool,
    #[serde(default)]
    elements_normal: Vec<Element>,
    #[serde(default)]
    elements_aod: Vec<Element>,
    #[serde(default)]
    faces: Vec<Face>,
    face_style_count: Option<usize>,
    #[serde(default)]
    face_names: Vec<String>,
    #[serde(rename = "namedFaceRecords")]
    _named: Option<bool>,
    #[serde(default)]
    extra_prop7_normal: Vec<Extra>,
    #[serde(default)]
    extra_prop7_aod: Vec<Extra>,
    #[serde(default)]
    extra_prop8_normal: Vec<Extra>,
    #[serde(default)]
    extra_prop8_aod: Vec<Extra>,
    #[serde(default)]
    extra_prop9_normal: Vec<Extra>,
    #[serde(default)]
    extra_prop9_aod: Vec<Extra>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Face {
    name: String,
    image_dir: String,
    preview_img: Option<String>,
    elements: Vec<Element>,
    #[serde(default)]
    extra_prop7: Vec<Extra>,
    #[serde(default)]
    extra_prop8: Vec<Extra>,
    #[serde(default)]
    extra_prop9: Vec<Extra>,
    image_defs: Option<Vec<u32>>,
    image_list_defs: Option<Vec<u32>>,
}

// The Java exporter reads coordinates, pivots and sweep angles as
// unsigned 16-bit words. Editors can also write signed decimal values.
fn signed_word<'de, D: serde::Deserializer<'de>>(de: D) -> Result<i16, D::Error> {
    let n = i32::deserialize(de)?;
    if !(-32768..=65535).contains(&n) {
        return Err(serde::de::Error::custom("GMF 坐标或角度超出 16 位范围"));
    }
    Ok(n as i16)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Element {
    #[serde(deserialize_with = "signed_word")]
    x: i16,
    #[serde(deserialize_with = "signed_word")]
    y: i16,
    jump_name: Option<String>,
    jump_code: Option<String>,
    jump_raw: Option<String>,
    prop9_raw: Option<String>,
    target_pairs: Option<Vec<ChildRef>>,
    prop9_length: Option<usize>,
    prop9_index: Option<u32>,
    prop7_raw: Option<String>,
    prop7_length: Option<usize>,
    prop7_index: Option<u32>,
    #[serde(flatten)]
    control: Control,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all_fields = "camelCase", deny_unknown_fields)]
enum Control {
    #[serde(rename = "element_editable")]
    Editable {
        prop8_index: Option<u32>,
        prop8_length: Option<usize>,
        prop8_raw: Option<String>,
        prop8_refs: Option<Vec<u32>>,
        #[serde(default)]
        editable_configs: Vec<Editable>,
    },
    #[serde(rename = "element")]
    Image { image: Option<String> },
    #[serde(rename = "widge_pointer")]
    Pointer {
        data_src: String,
        image: String,
        interval: u16,
        max_value: i32,
        #[serde(deserialize_with = "signed_word")]
        image_rotate_x: i16,
        #[serde(deserialize_with = "signed_word")]
        image_rotate_y: i16,
        #[serde(default)]
        pointer_unknow25: u8,
        #[serde(default)]
        pointer_unknow26: u8,
        #[serde(deserialize_with = "signed_word")]
        all_angle: i16,
    },
    #[serde(rename = "element_anim")]
    Animation {
        image_list: Vec<String>,
        anim_interval: u16,
        #[serde(default)]
        anim_repeat: u16,
    },
    #[serde(rename = "widge_dignum")]
    Number(lists::Number),
    #[serde(rename = "widge_imagelist")]
    List(lists::List),
    #[serde(rename = "widge_process")]
    Bar {
        data_src: String,
        image: Option<String>,
        maximum: Option<i32>,
    },
}

fn identity(id: &str, name: &str, preview: &str) -> Result<()> {
    validate_id(id).context("wfDef.json 的 id 无效")?;
    ensure!(
        !name.trim().is_empty() && name.len() <= 64 && !name.contains('\0'),
        "表盘名称需要 1..64 个 UTF-8 字节"
    );
    ensure!(!preview.is_empty(), "缺少 previewImg");
    Ok(())
}

fn read(text: &str) -> Result<Definition> {
    let d: Definition = serde_json::from_str(text).context("wfDef.json 格式或控件字段错误")?;
    identity(&d.id, &d.name, &d.preview_img)?;
    if d.faces.is_empty() {
        ensure!(
            !d.elements_normal.is_empty(),
            "wfDef.json 缺少 elementsNormal 或 faces"
        );
        ensure!(
            d.face_names.len() <= 1 + usize::from(!d.elements_aod.is_empty()),
            "faceNames 与明暗页数不符"
        );
    } else {
        ensure!(
            d.elements_normal.is_empty()
                && d.elements_aod.is_empty()
                && d.face_names.is_empty()
                && d.extra_prop7_normal.is_empty()
                && d.extra_prop7_aod.is_empty()
                && d.extra_prop8_normal.is_empty()
                && d.extra_prop8_aod.is_empty()
                && d.extra_prop9_normal.is_empty()
                && d.extra_prop9_aod.is_empty(),
            "faces 的控件、名称与 extraProp 需要放在各自样式内"
        );
    }
    Ok(d)
}

/// IgnoredAny is zero-sized. Scanning checks the shape of the arrays
/// without materializing a tree or depending on the set of known controls.
pub(in crate::engine) fn device_type(text: &str) -> Result<Option<String>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Header {
        id: String,
        name: String,
        preview_img: String,
        device_type: Option<String>,
        #[serde(default)]
        elements_normal: Vec<serde::de::IgnoredAny>,
        #[serde(default)]
        faces: Vec<serde::de::IgnoredAny>,
    }
    let h: Header = serde_json::from_str(text).context("wfDef.json 工程声明错误")?;
    identity(&h.id, &h.name, &h.preview_img)?;
    ensure!(
        h.faces.is_empty() != h.elements_normal.is_empty(),
        "wfDef.json 需要非空的 elementsNormal 或 faces，二者仅选一种"
    );
    Ok(h.device_type)
}

struct Resources<'a> {
    root: &'a Path,
    selection: Selection,
    codec: Codec,
    declared: Inputs,
}

impl Resources<'_> {
    // An exported raw record only carries a numeric image ID. Keep the
    // exporter's PNG convention, then allow a unique replacement by stem.
    fn image_path(&self, key: &str) -> Result<Option<PathBuf>> {
        if crate::picture::is_image_path(Path::new(key)) {
            return assets::resolve_optional(self.root, key);
        }
        let mut replacement = None;
        for ext in crate::picture::EXTENSIONS {
            if let Some(path) = assets::resolve_optional(self.root, &format!("{key}.{ext}"))? {
                if *ext == "png" {
                    return Ok(Some(path));
                }
                ensure!(
                    replacement.is_none(),
                    "图片 {key:?} 对应多个文件，请指定扩展名"
                );
                replacement = Some(path);
            }
        }
        Ok(replacement)
    }
    fn image(&mut self, dir: &str, name: &str) -> Result<ImageRef> {
        let key = format!("{dir}/{}", resource(name)?);
        let name = ImageRef::File(key.clone());
        if !self.declared.images.contains_key(&name) {
            let path = self
                .image_path(&key)?
                .with_context(|| format!("缺少资源 {key}"))?;
            self.declared.images.insert(
                name.clone(),
                InputImage {
                    path,
                    codec: self.codec,
                    tint: None,
                },
            );
        }
        Ok(name)
    }
    fn frames(&mut self, dir: &str, names: &[String]) -> Result<Vec<ImageRef>> {
        ensure!((1..=255).contains(&names.len()), "imageList 应有 1..255 帧");
        names.iter().map(|name| self.image(dir, name)).collect()
    }
}

pub(in crate::engine) fn load(path: &Path, text: &str, selection: Selection) -> Result<Project> {
    let d = read(text)?;
    if let Some(code) = d.device_type.as_deref() {
        selection.check_product(code)?;
    }
    let profile = selection.profile;
    let mut res = Resources {
        root: files::parent(path),
        selection,
        codec: if d.force_index256 {
            Codec::new(Encoding::I8Rle)
        } else {
            Codec::adaptive(profile.default_encoding)
        },
        declared: Inputs::default(),
    };
    let pages = d
        .screens()?
        .into_iter()
        .map(|screen| screen.lower(path, &mut res))
        .collect::<Result<_>>()?;
    Ok(Project {
        profile,
        version: d.version.unwrap_or(0x10000),
        inputs: res.declared,
        editable: None,
        title: d.name,
        localized_title: None,
        format: Format::Indexed(ImageMode::Adaptive),
        colors: vec![],
        pages,
    })
}
