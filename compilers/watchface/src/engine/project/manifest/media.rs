//! Bind filenames exactly once. A named image is a declaration (including
//! pixel encoding), not just a path. Keep the uncolored declaration available
//! for widgets that opt out of a tint.
use super::*;
use crate::{
    engine::{
        assets::{AppAssets, InputImage, resolve},
        images::Codec,
    },
    profiles::Encoding,
};
use std::path::PathBuf;

pub(super) struct Texture {
    array: bool,
    files: Vec<String>,
    tint: bool,
    groups: HashSet<u32>,
}

fn compressed(raw: &str) -> Result<bool> {
    match raw {
        "RLEReversed" => Ok(true),
        "none" => Ok(false),
        _ => bail!("图片压缩方式 {raw:?} 应为 RLEReversed 或 none"),
    }
}

fn codec(element: Element<'_>, default: Encoding, rle: bool) -> Result<Codec> {
    use Encoding::*;
    let rle = element
        .attribute("compressMethod")
        .map(compressed)
        .transpose()?
        .unwrap_or(rle);
    let native = default.native(rle);
    let expected = if matches!(native, Rgb565a8Raw | Rgb565a8Rle) {
        "RGB565A8"
    } else {
        "RGBA32"
    };
    let encoding = match element.attribute("format") {
        None if rle && !element.has_attribute("compressMethod") => {
            return Ok(Codec::adaptive(default));
        }
        None => native,
        Some(key) if key == expected => native,
        Some("indexed8") if rle => I8Rle,
        Some("indexed8") => I8Raw,
        Some(key) => bail!("图片 format={key:?} 不适用于该目标，请用 {expected} 或 indexed8"),
    };
    Ok(Codec::new(encoding))
}

fn input(dir: &Path, name: &str) -> Result<PathBuf> {
    let name = resource(name)?;
    ensure!(name.len() <= 1024, "资源路径过长");
    let path = resolve(dir, &name)?;
    ensure!(path.is_file(), "资源 {name:?} 不是普通文件");
    Ok(path)
}

impl<'a> Resources<'a> {
    pub(super) fn read(
        root: Element<'a>,
        dir: &Path,
        selection: Selection,
        app: AppAssets,
    ) -> Result<Self> {
        let tint = root.attribute("recolorTable");
        let grouped = root.attribute("colorGroupTable");
        ensure!(
            tint.is_none() || grouped.is_none(),
            "recolorTable 和 colorGroupTable 不能同时出现"
        );
        let mut colors = Vec::new();
        if let Some(value) = tint.or(grouped) {
            for item in value.split(',') {
                let c = rgb(item.trim())?;
                ensure!(
                    !colors.contains(&c) && colors.len() < 32,
                    "配色应为 2..32 种不同颜色"
                );
                colors.push(c);
            }
            ensure!(colors.len() >= 2, "至少需要两种配色");
        }
        let rle = compressed(root.attribute("compressMethod").unwrap_or("RLEReversed"))?;
        let mut res = Self {
            nodes: HashMap::new(),
            images: HashMap::new(),
            colors,
            stack: vec![],
            count: 0,
            selection,
            declared: Declared {
                editable: Some(flag(root, "editable")?),
                ..Declared::default()
            },
        };
        let pool = children(root, "Resources")
            .next()
            .context("缺少 Resources")?;
        validate(
            pool,
            &[],
            &[
                "Image",
                "ImageArray",
                "Sprite",
                "File",
                "Translation",
                "Widget",
                "Slot",
                "DataItemImageNumber",
                "DataItemImageValues",
                "DataItemPointer",
                "DataItemArcProgressBar",
                "DataItemLineProgressBar",
                "DataItemText",
            ],
        )?;
        let mut paths = HashSet::new();
        for n in pool.children().filter(Node::is_element) {
            let name = required(n, "name").with_context(|| location(n))?;
            ensure!(
                !name.starts_with('@') && name.len() <= 255,
                "{} 的名称无效或超过 255 个 UTF-8 字节",
                location(n)
            );
            if let Some(previous) = res.nodes.get(name) {
                ensure!(
                    n.has_attribute("colorGroup")
                        && previous.has_attribute("colorGroup")
                        && n.tag_name() == previous.tag_name(),
                    "资源 {name:?} 重名，{} 和 {}",
                    location(*previous),
                    location(n)
                );
            } else {
                res.nodes.insert(name, n);
            }
            match n.tag_name().name() {
                "Image" | "ImageArray" => res
                    .bind(n, name, dir, tint.is_some(), rle)
                    .with_context(|| location(n))?,
                "File" => {
                    validate(n, &["name", "filename"], &[])?;
                    let file = resource(required(n, "filename")?)?;
                    let path = input(dir, &file)?;
                    let installed = app.name(file);
                    ensure!(
                        installed.len() <= 255 && paths.insert(installed.to_lowercase()),
                        "File 路径 {installed:?} 过长、重复或转换后重名"
                    );
                    res.declared.files.push((installed, path));
                }
                "Translation" => {
                    validate(n, &["name"], &["Item"])?;
                    for item in children(n, "Item") {
                        validate(item, &["language", "str"], &[])?;
                    }
                }
                _ => (),
            }
            ensure!(
                res.nodes.len() + res.declared.images.len() <= 65535,
                "声明的资源总量超限"
            );
        }
        // A converted icon.png must not become a file named like the
        // directory of another resource, e.g. icon.bin/label.lua.
        for path in &paths {
            for (i, _) in path.match_indices('/') {
                ensure!(!paths.contains(&path[..i]), "File 的目录与文件同名：{path}");
            }
        }
        for (name, tex) in &res.images {
            ensure!(
                tex.groups.is_empty() || tex.groups.len() == res.colors.len(),
                "图片 {name:?} 未提供完整的 colorGroup 配色"
            );
        }
        Ok(res)
    }

    fn bind(
        &mut self,
        n: Element<'a>,
        name: &'a str,
        dir: &Path,
        recolor: bool,
        rle: bool,
    ) -> Result<()> {
        let array = n.has_tag_name("ImageArray");
        let mut fields = vec![
            "name",
            "colorGroup",
            "compressMethod",
            "format",
            "recolorEnable",
        ];
        let paths = if array {
            validate(n, &fields, &["Image"])?;
            children(n, "Image")
                .map(|c| {
                    validate(c, &["src"], &[])?;
                    input(dir, required(c, "src")?)
                })
                .collect::<Result<Vec<_>>>()?
        } else {
            fields.push("src");
            validate(n, &fields, &[])?;
            vec![input(dir, required(n, "src")?)?]
        };
        ensure!(
            (1..=255).contains(&paths.len()),
            "ImageArray 需要 1..255 帧"
        );
        let codec = codec(n, self.selection.profile.default_encoding, rle)?;
        let group = n.attribute("colorGroup").map(rgb).transpose()?;
        let tint = flag(n, "recolorEnable")?;
        ensure!(
            !tint || recolor,
            "recolorEnable 需要在 Watchface 中指定 recolorTable"
        );
        let vary = tint || group.is_some();
        let start = self.declared.images.len();
        let texture = self.images.entry(name).or_insert_with(|| Texture {
            array,
            tint,
            groups: HashSet::new(),
            files: (start..start + paths.len())
                .map(|i| format!(":xml:{i}{}", if vary { "@{color}" } else { "" }))
                .collect(),
        });
        if let Some(c) = group {
            ensure!(
                !recolor && self.colors.contains(&c) && texture.groups.insert(c),
                "colorGroup={c:06x} 重复或未在 colorGroupTable 中声明"
            );
            ensure!(
                texture.files.len() == paths.len(),
                "各配色的图集帧数必须一致"
            );
        }
        for (key, path) in texture.files.iter().zip(paths) {
            let mut add = |key, tint| {
                self.declared.images.insert(
                    key,
                    InputImage {
                        path: path.clone(),
                        codec,
                        tint,
                    },
                )
            };
            if let Some(c) = group {
                add(variant(key, c), None);
            } else if tint {
                add(plain(key), None);
                for &c in &self.colors {
                    add(variant(key, c), Some(c));
                }
            } else {
                add(key.clone(), None);
            }
        }
        Ok(())
    }

    fn texture(&self, value: &str, array: bool, support: Option<bool>) -> Result<Vec<String>> {
        let expected = if array { "ImageArray" } else { "Image" };
        let tex = self
            .images
            .get(reference(value)?)
            .with_context(|| format!("缺少 {expected} 资源 {value:?}"))?;
        ensure!(tex.array == array, "{value:?} 应引用 {expected}");
        ensure!(
            support != Some(true) || tex.tint,
            "{value:?} 跟随配色需要 recolorTable 和 recolorEnable"
        );
        if tex.tint && support == Some(false) {
            return Ok(tex.files.iter().map(|k| plain(k)).collect());
        }
        Ok(tex.files.clone())
    }
    pub(super) fn list(&self, value: &str, support: Option<bool>) -> Result<Vec<String>> {
        self.texture(value, true, support)
    }
    pub(super) fn single(&self, value: &str, support: Option<bool>) -> Result<String> {
        self.texture(value, false, support)?
            .pop()
            .context("缺少 Image")
    }
    pub(super) fn image(&self, value: &str) -> Result<String> {
        self.single(value, None)
    }
    pub(super) fn fixed(&self, value: &str) -> Result<String> {
        let name = self.single(value, Some(false))?;
        Ok(match self.colors.first() {
            Some(&color) => variant(&name, color),
            None => name,
        })
    }
}

fn variant(key: &str, color: u32) -> String {
    key.replace("{color}", &format!("{color:06x}"))
}
fn plain(key: &str) -> String {
    key.trim_end_matches("@{color}").to_owned()
}
