//! Vela's declarative manifests name reusable resources. Resolve references
//! against one project and lower them into the same page and control model
//! as .fprj. No temporary XML or asset directory is needed.
mod controls;
mod groups;
mod media;
mod text;
use super::{
    super::assets::Inputs, Format, ImageMode, ImageRef, Kind, Location, Page, Project, Shade,
    THEME_NAMESPACE, Theme, Translations, Widget, files, num, parse, profiles::Selection,
    project_text, required, resource, validate_id, xml,
};
use anyhow::{Context, Result, bail, ensure};
use roxmltree::Node;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

type Element<'a> = Node<'a, 'a>;

pub(in crate::engine) fn check(root: Element<'_>) -> Result<()> {
    ensure!(
        root.has_tag_name("Watchface")
            && children(root, "Resources").count() == 1
            && children(root, "Theme").next().is_some(),
        "需要 <Watchface> 根节点、一个 Resources 和至少一个 Theme"
    );
    Ok(())
}

fn children<'a>(n: Element<'a>, tag: &'static str) -> impl Iterator<Item = Element<'a>> {
    n.children().filter(move |c| c.has_tag_name(tag))
}

fn location(n: Element<'_>) -> Location {
    let pos = n.document().text_pos_at(n.range().start);
    let name = n
        .attribute("name")
        .or_else(|| n.attribute("ref"))
        .unwrap_or("");
    Location::at(
        format!("<{}> {name:?}", n.tag_name().name()),
        pos.row,
        pos.col,
    )
}

fn validate(n: Element<'_>, fields: &[&str], allowed: &[&str]) -> Result<()> {
    for a in n.attributes() {
        if a.namespace() == Some(THEME_NAMESPACE)
            && matches!(
                (n.tag_name().name(), a.name()),
                ("Watchface", "version" | "app-paths" | "lua-images") | ("Slot", "link")
            )
        {
            continue;
        }
        ensure!(
            a.namespace().is_none() && fields.contains(&a.name()),
            "{} 不支持属性 {}",
            location(n),
            a.name()
        );
    }
    for c in n.children() {
        ensure!(
            c.is_comment()
                || (c.is_text() && c.text().unwrap_or_default().trim().is_empty())
                || (c.is_element()
                    && c.tag_name().namespace().is_none()
                    && allowed.contains(&c.tag_name().name())),
            "{} 不支持的子节点 {}",
            location(n),
            location(c)
        );
    }
    Ok(())
}

fn flag(n: Element<'_>, key: &str) -> Result<bool> {
    match n.attribute(key) {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        _ => bail!("{} {key} 应为 true 或 false", location(n)),
    }
}

fn reference(value: &str) -> Result<&str> {
    value
        .strip_prefix('@')
        .filter(|s| !s.is_empty())
        .with_context(|| format!("资源引用应为 @名称，实际为 {value:?}"))
}

fn rgb(value: &str) -> Result<u32> {
    let hex = value.strip_prefix('#').unwrap_or(value);
    ensure!(
        hex.len() == 6 && hex.bytes().all(|c| c.is_ascii_hexdigit()),
        "颜色 {value:?} 应为 #RRGGBB"
    );
    Ok(u32::from_str_radix(hex, 16)?)
}

struct Resources<'a> {
    nodes: HashMap<&'a str, Element<'a>>,
    images: HashMap<&'a str, media::Texture>,
    declared: Inputs,
    app_files: Vec<(String, std::path::PathBuf)>,
    colors: Vec<u32>,
    stack: Vec<&'a str>,
    count: usize,
    selection: Selection,
}

impl<'a> Resources<'a> {
    fn get(&self, value: &str) -> Result<Element<'a>> {
        self.nodes
            .get(reference(value)?)
            .copied()
            .with_context(|| format!("缺少资源 {value:?}"))
    }

    fn title(&self, value: &str, limit: usize) -> Result<(String, Option<Translations>)> {
        ensure!(!value.trim().is_empty(), "名称为空");
        if !value.starts_with('@') {
            ensure!(
                value.len() <= limit,
                "名称 {value:?} 超过 {limit} 个 UTF-8 字节"
            );
            return Ok((value.to_owned(), None));
        }
        let n = self.get(value)?;
        ensure!(
            n.has_tag_name("Translation"),
            "{value:?} 应引用 Translation"
        );
        let mut map = HashMap::new();
        let mut base = None;
        for item in children(n, "Item") {
            let key = required(item, "language")?
                .to_ascii_lowercase()
                .replace('_', "-");
            // The manifest uses Android's legacy ISO spelling for
            // Hebrew and Indonesian. Portuguese has two distinct bits.
            let language = match key.split_once('-') {
                Some(("zh" | "pt", _)) => key.as_str(),
                Some((lang, region))
                    if region.len() == 2 && region.bytes().all(|b| b.is_ascii_lowercase()) =>
                {
                    lang
                }
                _ => key.as_str(),
            };
            let code = match language {
                "in" => "id",
                "iw" => "he",
                "nb" => "no",
                _ => language,
            };
            ensure!(
                crate::locales::LANGUAGES.contains(&code),
                "未确认语言 {key:?} 的位置"
            );
            let text = required(item, "str")?;
            ensure!(
                !text.trim().is_empty() && text.len() <= limit,
                "{key} 翻译应有 1..{limit} 个 UTF-8 字节"
            );
            base.get_or_insert(text);
            ensure!(
                map.insert(code.to_owned(), text).is_none(),
                "语言 {key:?} 重复"
            );
        }
        let title = map
            .get("en")
            .copied()
            .or(base)
            .context("Translation 需要 Item")?;
        map.insert("en".into(), title);
        let data = Translations::collect(|language| map.get(language).copied(), limit)?;
        Ok((title.to_owned(), Some(data)))
    }

    fn page(&mut self, path: &Path, theme: Element<'a>, aod: bool, name: &str) -> Result<Page> {
        validate(
            theme,
            &[
                "name",
                "type",
                "preview",
                "bgColor",
                "bg",
                "fg",
                "isPhotoAlbumWatchface",
                "recolorTable",
                "colorGroupTable",
            ],
            &["Layout"],
        )?;
        ensure!(
            !flag(theme, "isPhotoAlbumWatchface")?,
            "不支持需要手机动态替换照片的相册表盘"
        );
        for key in ["recolorTable", "colorGroupTable"] {
            if let Some(value) = theme.attribute(key) {
                ensure!(
                    theme.parent_element().and_then(|r| r.attribute(key)) == Some(value),
                    "主题 {key} 和根节点不一致"
                );
            }
        }
        let preview = theme
            .attribute("preview")
            .map(|s| self.fixed(s))
            .transpose()?;
        ensure!(aod || preview.is_some(), "正常页缺少 preview");
        let profile = self.selection.profile;
        let mut page = Page::new(
            path,
            Theme {
                name: name.to_owned(),
                aod,
                colors: self.colors.clone(),
            },
            if aod { None } else { preview },
        );
        let background = rgb(theme.attribute("bgColor").unwrap_or("#000000"))?;
        let layer = |file| Widget {
            name: String::new(),
            location: location(theme),
            x: 0,
            y: 0,
            size: (0, 0),
            kind: Kind::Static { file, button: None },
        };
        if background != 0 {
            let (w, h) = profile.canvas;
            let file = page.solid_box(w, h, &format!("{background:06x}"), 255)?;
            page.widgets.push(layer(file));
        }
        if let Some(bg) = theme.attribute("bg") {
            page.widgets.push(layer(self.image(bg)?));
        }
        for item in children(theme, "Layout") {
            validate(item, &["ref", "x", "y"], &[])?;
            let widget = self
                .place(item, false, &mut page)
                .with_context(|| location(item))?;
            page.widgets.push(widget);
        }
        if let Some(fg) = theme.attribute("fg") {
            page.widgets.push(layer(self.image(fg)?));
        }
        ensure!(!page.widgets.is_empty(), "主题没有可显示的 Layout 或背景");
        Ok(page)
    }
}

#[derive(Default)]
pub(in crate::engine) struct Info {
    pub canvas: Option<(u16, u16)>,
    pub device_type: Option<String>,
    version: Option<u32>,
}

/// In a packaged Vela project the entry lives one level below the
/// project metadata. Asset references still resolve from resources/.
pub(in crate::engine) fn owner(path: &Path) -> Option<&Path> {
    let dir = files::parent(path);
    dir.file_name()?
        .eq_ignore_ascii_case("resources")
        .then(|| files::parent(dir))
}

pub(in crate::engine) fn info(path: &Path, root: Element<'_>) -> Result<Info> {
    let mut info = Info::default();
    if root.has_attribute("width") || root.has_attribute("height") {
        info.canvas = Some((
            parse(required(root, "width")?, "manifest.xml width")?,
            parse(required(root, "height")?, "manifest.xml height")?,
        ));
    }
    let Some(owner) = owner(path) else {
        return Ok(info);
    };
    let file = owner.join("description.xml");
    if !file.try_exists()? {
        return Ok(info);
    }
    ensure!(
        file.symlink_metadata()?.is_file(),
        "description.xml 不是普通文件"
    );
    let text = project_text(&file)?;
    let doc = xml::parse(&text)?;
    let root = doc.root_element();
    ensure!(
        root.has_tag_name("watch"),
        "description.xml 需要 <watch> 根节点"
    );
    let field = |key| {
        children(root, key)
            .next()
            .and_then(|c| c.text())
            .map(str::trim)
    };
    if let Some(size) = field("size") {
        let (width, height) = size
            .split_once('x')
            .context("description.xml 画布应为宽x高")?;
        let w = parse::<u16>(width, "description.xml 画布宽")?;
        let h = parse::<u16>(height, "description.xml 画布高")?;
        ensure!(
            size == format!("{w}x{h}"),
            "description.xml 画布格式无效：{size:?}"
        );
        ensure!(
            info.canvas.is_none_or(|canvas| canvas == (w, h)),
            "description.xml 画布 {size:?} 与 manifest.xml 不符"
        );
        info.canvas = Some((w, h));
    }
    info.device_type = field("deviceType").map(str::to_owned);
    info.version = field("version")
        .map(|s| {
            let parts: Vec<_> = s
                .split('.')
                .map(|n| parse::<u8>(n, "description.xml version"))
                .collect::<Result<_>>()?;
            let [a, b, c] = parts[..] else {
                bail!("description.xml version 应为三段版本号")
            };
            Ok(u32::from_be_bytes([0, a, b, c]))
        })
        .transpose()?;
    Ok(info)
}

pub(in crate::engine) fn load(
    path: &Path,
    root: Element<'_>,
    selection: Selection,
) -> Result<Project> {
    validate(
        root,
        &[
            "id",
            "name",
            "width",
            "height",
            "compressMethod",
            "powerConsumptionLevel",
            "editable",
            "SKU",
            "advanced",
            "interactive",
            "support_literal",
            "recolorTable",
            "colorGroupTable",
        ],
        &["Resources", "Theme"],
    )?;
    validate_id(required(root, "id")?).context("Watchface.id 无效")?;
    let profile = selection.profile;
    let (w, h) = profile.canvas;
    let metadata = info(path, root)?;
    ensure!(
        metadata.canvas.is_none_or(|canvas| canvas == (w, h)),
        "表盘工程的画布必须与目标 {w}×{h} 匹配"
    );
    if let Some(code) = metadata.device_type {
        selection.check_product(&code)?;
    }
    for k in ["SKU", "advanced", "interactive", "support_literal"] {
        ensure!(!flag(root, k)?, "尚不支持 {k}=true");
    }
    ensure!(
        (1..=5).contains(&num(root, "powerConsumptionLevel", 1u8)?),
        "功耗等级应在 1..5"
    );
    let explicit = root
        .attribute((THEME_NAMESPACE, "version"))
        .map(|v| parse(v, "v:version"))
        .transpose()?;
    let declared_version = explicit.or(metadata.version);
    let version = declared_version.unwrap_or(0x10000);
    let app = super::app_assets(root, selection, declared_version)?;
    let mut res = Resources::read(root, files::parent(path), selection, app)?;
    let (title, localized_title) = res.title(required(root, "name")?, 64)?;
    let (mut day, mut night) = (vec![], vec![]);
    for theme in children(root, "Theme") {
        match required(theme, "type")? {
            "normal" => day.push(theme),
            "AOD" => night.push(theme),
            other => bail!("主题 type={other:?} 应为 normal 或 AOD"),
        }
    }
    ensure!(
        !day.is_empty() && day.len() <= 32 && (night.len() <= 1 || day.len() == night.len()),
        "需要 1..32 个正常主题，可配置一个共用息屏或每个主题一个息屏"
    );
    let mut pages = vec![];
    let mut names = HashSet::new();
    let mut bytes = 0;
    for (i, theme) in day.into_iter().enumerate() {
        let name = theme
            .attribute("name")
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("样式{}", i + 1));
        ensure!(
            name.len() <= 64 && names.insert(name.clone()),
            "主题名 {name:?} 重复或超过 64 个 UTF-8 字节"
        );
        let aod = match night.as_slice() {
            [shared] => profile
                .indexed_layout
                .attach_shared_aod(i)
                .then_some(*shared),
            _ => night.get(i).copied(),
        };
        for page in [Some(theme), aod].into_iter().flatten() {
            let page = res
                .page(path, page, page != theme, &name)
                .with_context(|| location(page))?;
            bytes += page.rendered_bytes;
            ensure!(bytes <= files::MAX_FACE, "主题生成的图片超出容量限制");
            pages.push(page);
        }
    }
    ensure!(
        res.declared.files.is_empty() || pages.iter().any(Page::uses_app),
        "声明的 File 需要 Layout 或 luaApplication 引用入口"
    );
    app.bind(&mut pages, Some(res.app_files))?;
    Ok(Project {
        profile,
        version,
        inputs: res.declared,
        editable: Some(flag(root, "editable")?),
        title,
        localized_title,
        format: Format::Indexed(ImageMode::Adaptive),
        colors: res.colors,
        pages,
    })
}
