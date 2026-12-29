//! Detect once by filename. Each frontend decides which declarations a
//! directory scan needs and when to read target constraints and resources.
use super::{
    model::Project,
    profiles::{self, Selection, TargetCapabilities},
    project::{self, fprj, gmf, manifest, source},
    xml,
};
use crate::catalog::Target;
use anyhow::{Context, Result, ensure};
use roxmltree::Document;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryFormat {
    Native,
    Fprj,
    Manifest,
    Gmf,
}

impl EntryFormat {
    pub fn detect(path: &Path) -> Option<Self> {
        let name = path.file_name()?;
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("vwf"))
        {
            Some(Self::Native)
        } else if name.eq_ignore_ascii_case("manifest.xml") {
            Some(Self::Manifest)
        } else if name.eq_ignore_ascii_case("wfDef.json") {
            Some(Self::Gmf)
        } else if path.extension()?.eq_ignore_ascii_case("fprj") {
            Some(Self::Fprj)
        } else {
            None
        }
    }
}

struct Entry {
    format: EntryFormat,
    text: String,
}

enum Input<'a> {
    Native(Document<'a>),
    Fprj(Document<'a>, u32),
    Manifest(Document<'a>),
    Gmf(&'a str),
}

impl Entry {
    fn open(path: &Path) -> Result<Self> {
        let format = EntryFormat::detect(path)
            .context("工程路径应指向 .vwf、.fprj、表盘 manifest.xml 或 wfDef.json")?;
        let text = if format == EntryFormat::Native {
            let bytes = super::files::read(path, 4 * 1024 * 1024)?;
            let text = String::from_utf8(bytes).context("VWF 应为 UTF-8 文件")?;
            ensure!(!text.contains('\0'), "VWF 包含 NUL，请使用 UTF-8 编码");
            text
        } else {
            project::project_text(path)?
        };
        Ok(Self { format, text })
    }

    fn parse(&self) -> Result<Input<'_>> {
        Ok(match self.format {
            EntryFormat::Native => {
                let doc = xml::parse(self.text.strip_prefix('\u{feff}').unwrap_or(&self.text))?;
                source::check(doc.root_element())?;
                Input::Native(doc)
            }
            EntryFormat::Gmf => Input::Gmf(&self.text),
            EntryFormat::Manifest => {
                let doc = xml::parse(&self.text)?;
                manifest::check(doc.root_element())?;
                Input::Manifest(doc)
            }
            EntryFormat::Fprj => {
                let doc = xml::parse(&self.text)?;
                let device = fprj::device_type(doc.root_element())?;
                Input::Fprj(doc, device)
            }
        })
    }
}

/// Read the EasyFace DeviceType without interpreting controls.
pub fn project_device_type(path: &Path) -> Result<u32> {
    match Entry::open(path)?.parse()? {
        Input::Fprj(_, device) => Ok(device),
        _ => anyhow::bail!("只有 .fprj 提供 DeviceType"),
    }
}

/// Identify a watchface and return the directory that owns project
/// settings and build outputs. Scanning does not evaluate controls or art.
pub fn validate_project(path: &Path) -> Result<&Path> {
    Ok(project_header(path)?.0)
}

/// Project discovery reads the root and the optional VWF identity in one pass.
pub fn project_header(path: &Path) -> Result<(&Path, Option<String>)> {
    let entry = Entry::open(path)?;
    let dir = super::files::parent(path);
    Ok(match entry.parse()? {
        Input::Native(doc) => (dir, doc.root_element().attribute("id").map(str::to_owned)),
        Input::Gmf(text) => {
            gmf::device_type(text)?;
            (dir, None)
        }
        Input::Manifest(_) => (manifest::owner(path).unwrap_or(dir), None),
        Input::Fprj(..) => (dir, None),
    })
}

/// Only layout and product declarations constrain this list. Per-control
/// availability is checked on the active pages during a build.
pub fn project_targets(path: &Path) -> Result<Vec<TargetCapabilities>> {
    let mut matching = profiles::targets()?;
    let product = match Entry::open(path)?.parse()? {
        Input::Native(doc) => {
            let mut enabled = Vec::new();
            for target in matching {
                if source::matches(doc.root_element(), &target)? {
                    enabled.push(target);
                }
            }
            matching = enabled;
            None
        }
        Input::Gmf(text) => gmf::device_type(text)?,
        Input::Manifest(doc) => {
            let info = manifest::info(path, doc.root_element())?;
            if let Some(canvas) = info.canvas {
                matching.retain(|t| t.profile.canvas == canvas);
            }
            info.device_type
        }
        Input::Fprj(doc, device) => {
            let source = profiles::profile(device)?;
            let canvas = fprj::canvas(doc.root_element())?;
            matching.retain(|t| profiles::target_layout(source, canvas, t).is_ok());
            None
        }
    };
    if let Some(code) = product {
        let variants = profiles::product_targets(&code)?;
        matching.retain(|t| variants.contains(&t.id));
    }
    ensure!(
        !matching.is_empty(),
        "当前表盘尺寸和设备类型没有匹配的编译目标"
    );
    Ok(matching)
}

pub(super) fn load(
    path: &Path,
    target: Option<&Target>,
) -> Result<(Project, Selection, Option<u32>)> {
    let select = |name: &str| {
        profiles::target_capabilities(
            target.with_context(|| format!("{name} 需要用 --target 明确指定资源目标"))?,
        )
    };
    match Entry::open(path)?.parse()? {
        Input::Native(doc) => {
            let view = select("VWF")?;
            let selection = view.selection();
            Ok((
                source::load(path, doc.root_element(), view)?,
                selection,
                None,
            ))
        }
        Input::Gmf(text) => {
            let selection = select("wfDef.json")?.selection();
            Ok((
                gmf::load(path, text, selection).context("读取表盘 wfDef.json")?,
                selection,
                None,
            ))
        }
        Input::Manifest(doc) => {
            let selection = select("manifest.xml")?.selection();
            Ok((
                manifest::load(path, doc.root_element(), selection)
                    .context("读取表盘 manifest.xml")?,
                selection,
                None,
            ))
        }
        Input::Fprj(doc, device) => {
            let root = doc.root_element();
            let selection = profiles::select(device, fprj::canvas(root)?, target)?;
            Ok((fprj::load(path, root, selection)?, selection, Some(device)))
        }
    }
}
