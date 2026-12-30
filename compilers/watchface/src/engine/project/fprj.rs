//! EasyFace files and their optional inline or neighbouring pages.
use super::{
    THEME_NAMESPACE, app_assets, condition, fields, files, num, parse, project_text, required,
    resource, source, source_code, subdirectory, validate_id, xml,
};
use crate::{
    engine::{
        assets::{AppAssets, Inputs},
        model::*,
    },
    profiles::{self, Profile},
};
use anyhow::{Context, Result, ensure};
use roxmltree::Node;
use std::path::Path;

mod animation;
mod binding;
mod controls;
mod groups;
mod labels;
mod lists;
mod localized;
mod motion;
mod screen;
mod siblings;
mod themes;
use screen::Screen;
pub use siblings::{fprj_directory_entry, is_aod_page};

// EasyFace packages app/ recursively. A separate AOD/app can override
// the main folder and needs its own installation prefix.
fn bind_scripts(app: AppAssets, pages: &mut [Page]) -> Result<Inputs> {
    let mut inputs = Inputs::default();
    let root = pages[0].dir.clone();
    let mut shared = None;
    for page in pages.iter_mut().filter(|p| p.uses_app()) {
        if page.theme.aod
            && page.dir != root
            && let Some(dir) = subdirectory(&page.dir, "app")?
        {
            let prefix = match app.version {
                Some(v) => format!("a{v}/"),
                None => {
                    if let Some(main) = subdirectory(&root, "app")? {
                        ensure!(
                            subdirectory(&main, "_aod")?.is_none(),
                            "使用独立 AOD/app 时，请保留 app/_aod 目录名或指定 v:version"
                        );
                    }
                    "_aod/".into()
                }
            };
            let files = inputs
                .directory(app, &dir, "")
                .context(page.location.clone())?;
            page.scripts = app.install(&prefix, files);
        } else {
            shared.get_or_insert_with(|| page.location.clone());
        }
    }
    if let Some(owner) = shared {
        let dir = subdirectory(&root, "app")?
            .with_context(|| format!("{owner} 缺少 app 目录 {}", root.join("app").display()))?;
        let files = inputs.directory(app, &dir, "").context(owner)?;
        app.bind(pages, files);
    }
    Ok(inputs)
}

fn output_format(root: Node<'_, '_>) -> Result<Format> {
    Ok(match root.attribute((THEME_NAMESPACE, "format")) {
        None | Some("standard") => Format::Standard(ImageMode::DeviceDefault),
        Some(name) => match ImageMode::parse(name).context("v:format")? {
            mode @ (ImageMode::TrueColorRaw | ImageMode::TrueColorRle) => Format::Standard(mode),
            mode => Format::Indexed(mode),
        },
    })
}

pub(in crate::engine) fn load(
    path: &Path,
    root: Node<'_, '_>,
    selection: profiles::Selection,
) -> Result<Project> {
    let profile = selection.profile;
    let format = output_format(root)?;
    ensure!(
        format.extended() || !localized::specified(root),
        "多语言标题需要 auto、i8-rle 或 i8-raw"
    );
    let inline = themes::inline(root);
    ensure!(
        !inline || format.extended(),
        "内联主题需要 v:format 为 auto、i8-rle 或 i8-raw"
    );
    let explicit_version = root
        .attribute((THEME_NAMESPACE, "version"))
        .map(|s| parse::<u32>(s, "v:version"))
        .transpose()?;
    let version = explicit_version.unwrap_or(match format {
        _ if inline => 0x00060606,
        Format::Indexed(_) => 0x00010a00,
        _ => 0x0a00,
    });
    let app = app_assets(root, selection, explicit_version)?;
    if inline {
        return themes::project(root, path, profile, format, version, app);
    }
    let main = parse_page(root, path, false, profile)?;
    ensure!(main.preview.is_some(), "主屏缺少预览图 Bitmap");
    let title = main.theme.name.clone();
    let styles = siblings::styles(path, root)?;
    let aod = siblings::aod(&main.dir)?;
    let count = 1 + styles.len();
    // Named directories pair each normal page with an adjacent AOD. The
    // standard format and early short directories use a single AOD at slot 1.
    let night_for = |i| {
        aod.as_deref()
            .filter(|_| i == 0 || format.extended() && profile.indexed_layout.attach_shared_aod(i))
    };
    let total = count + (0..count).filter_map(night_for).count();
    // Both 4.23 and 4.51 wrapped the count to zero at 256.
    ensure!(total <= 255, "包含主屏和 AOD 在内最多支持 255 页");
    let mut pages = Vec::with_capacity(total);
    let mut bytes = 0;
    let others = styles.into_iter().map(|other| {
        source_page(&other, false, profile)
            .with_context(|| format!("读取主题 {} 失败", other.display()))
    });
    for (i, page) in std::iter::once(Ok(main)).chain(others).enumerate() {
        let mut page = page?;
        if format.extended() {
            ensure!(
                page.preview.is_some(),
                "样式 {:?} 缺少预览图 Bitmap",
                page.theme.name
            );
        } else if i != 0 {
            page.preview = None;
        }
        let night = if let Some(dim) = night_for(i) {
            let mut night = source_page(dim, true, profile)
                .with_context(|| format!("读取息屏工程 {} 失败", dim.display()))?;
            night.theme.name.clone_from(&page.theme.name);
            night.preview = None;
            Some(night)
        } else {
            None
        };
        for source in [Some(page), night].into_iter().flatten() {
            bytes += source.rendered_bytes;
            ensure!(bytes <= files::MAX_FACE, "工程中生成的图像超过内存限制");
            pages.push(source);
        }
    }
    let inputs = bind_scripts(app, &mut pages)?;
    Ok(Project {
        profile,
        format,
        version,
        inputs,
        editable: None,
        colors: vec![],
        localized_title: localized::read(root, &title, 64)?,
        title,
        pages,
    })
}

pub(in crate::engine) fn canvas(root: Node<'_, '_>) -> Result<Option<(u16, u16)>> {
    let Some(text) = root.attribute((THEME_NAMESPACE, "canvas")) else {
        return Ok(None);
    };
    let (w, h) = text
        .split_once('x')
        .context("v:canvas 应为宽x高，如 466x466")?;
    Ok(Some((parse(w, "v:canvas 宽")?, parse(h, "v:canvas 高")?)))
}

fn source_page(path: &Path, aod: bool, profile: &Profile) -> Result<Page> {
    let text = project_text(path)?;
    let doc = xml::parse(&text)?;
    ensure!(
        canvas(doc.root_element())?.is_none_or(|size| size == profile.canvas),
        "v:canvas 与主工程的画布不符"
    );
    for key in ["version", "lua-images", "app-paths", "themes"] {
        ensure!(
            !doc.root_element().has_attribute((THEME_NAMESPACE, key)),
            "仅主工程能指定 v:{key}"
        );
    }
    ensure!(
        !localized::specified(doc.root_element()),
        "仅主工程能指定多语言标题"
    );
    ensure!(
        !themes::inline(doc.root_element()),
        "独立主题和息屏工程不能再声明内联主题或配色"
    );
    let root = doc.root_element();
    let device = device_type(root)?;
    ensure!(
        device == profile.device_type || (aod && shares_native_aod(profile.device_type, device)),
        "{} DeviceType={device} 与主工程 {} 不同",
        if aod { "息屏" } else { "主题" },
        profile.device_type
    );
    ensure!(
        output_format(root)? == Format::Standard(ImageMode::DeviceDefault),
        "仅主工程能指定 v:format"
    );
    let page = parse_page(root, path, aod, profile)?;
    ensure!(
        device == profile.device_type || !page.uses_app(),
        "跨机型共用息屏仅支持原生控件，脚本与动画入口应声明主工程的 DeviceType"
    );
    Ok(page)
}

// EasyFace Pro band projects share the same native AOD canvas.
// Scripted AODs still have to match the main project's DeviceType.
fn shares_native_aod(main: u32, aod: u32) -> bool {
    const PRO_BANDS: &[u32] = &[11, 367, 567];
    PRO_BANDS.contains(&main) && PRO_BANDS.contains(&aod)
}

pub(in crate::engine) fn device_type(root: Node<'_, '_>) -> Result<u32> {
    ensure!(root.has_tag_name("FaceProject"), "无效的 FaceProject");
    required(root, "DeviceType")?
        .parse::<u32>()
        .context("DeviceType 应为十进制设备编号")
}

fn fprj_page(path: &Path, theme: Theme, preview: Option<ImageRef>) -> Result<Page> {
    let mut page = Page::new(path, theme, preview);
    page.image_root = subdirectory(&page.dir, "images")?.unwrap_or_else(|| page.dir.join("images"));
    Ok(page)
}

fn parse_page(root: Node<'_, '_>, path: &Path, aod: bool, profile: &Profile) -> Result<Page> {
    check_tag(root, "FaceProject", &["DeviceType", "Id"])?;
    let device = profile.device_type;
    if let Some(id) = root.attribute("Id").filter(|s| !s.is_empty()) {
        validate_id(id).context("FaceProject.Id 无效")?;
    }
    let mut screens = root.children().filter(Node::is_element);
    let screen = screens.next().context("工程缺少 Screen")?;
    ensure!(
        screens.next().is_none(),
        "DeviceType={device} 只支持一个 Screen，息屏工程应在 AOD/ 中"
    );
    check_tag(screen, "Screen", &["Title", "Bitmap"])?;
    let title = screen.attribute("Title").unwrap_or_default().to_owned();
    ensure!(
        title.len() <= 64,
        "Screen.Title 的 UTF-8 长度为 {}，最多 64 字节",
        title.len()
    );
    let bitmap = screen
        .attribute("Bitmap")
        .filter(|s| !s.is_empty())
        .map(image_ref)
        .transpose()?;
    let mut page = fprj_page(
        path,
        Theme {
            name: title,
            aod,
            colors: vec![],
        },
        bitmap,
    )?;
    let filename = path.file_name().unwrap_or_default().to_string_lossy();
    let location = format!("{filename}/{}", if aod { "AOD" } else { "Screen" });
    Screen::draw(screen, &location, profile, &mut page)
        .with_context(|| format!("解析控件，DeviceType={device}"))?;
    Ok(page)
}

fn check_tag(n: Node<'_, '_>, tag: &str, attrs: &[&str]) -> Result<()> {
    ensure!(
        n.has_tag_name(tag) && n.tag_name().namespace().is_none(),
        "期望 <{tag}>，不支持 <{}>",
        n.tag_name().name()
    );
    for a in n.attributes() {
        if a.namespace() == Some(THEME_NAMESPACE)
            && (localized::allowed(n, a.name())
                || themes::allowed(tag, n, a.name())
                || (tag == "FaceProject"
                    && matches!(
                        a.name(),
                        "themes" | "format" | "version" | "lua-images" | "app-paths" | "canvas"
                    )))
        {
            continue;
        }
        ensure!(
            a.namespace().is_none() && attrs.contains(&a.name()),
            "<{tag}> 不支持属性 {}",
            a.name()
        );
    }

    content(n, tag)
}

fn content(n: Node<'_, '_>, tag: &str) -> Result<()> {
    ensure!(
        !n.children()
            .any(|c| c.is_text() && c.text().is_some_and(|t| !t.trim().is_empty())),
        "<{tag}> 包含无法识别的文本"
    );
    ensure!(!n.children().any(|c| c.is_pi()), "<{tag}> 不支持处理指令");
    Ok(())
}

fn image_ref(name: &str) -> Result<ImageRef> {
    resource(name).map(ImageRef::File)
}

fn brackets(s: &str) -> Result<&str> {
    s.split_once('[')
        .and_then(|(_, arg)| arg.split_once(']'))
        .filter(|(arg, suffix)| {
            // Some generators append _RGBA or _RGB and a layer name.
            // These are image hints. Do not treat them as playback or
            // routing parameters, or let them hide another directive.
            let hint = suffix.strip_prefix('_').and_then(|s| s.split('_').next());
            !arg.is_empty()
                && !arg.contains('[')
                && (suffix.is_empty()
                    || (hint.is_some_and(|s| {
                        s.eq_ignore_ascii_case("rgba") || s.eq_ignore_ascii_case("rgb")
                    }) && !suffix.contains(['[', ']'])))
        })
        .map(|(arg, _)| arg)
        .with_context(|| format!("控件名 {s:?} 缺少有效的 [...] 参数"))
}

fn angle(name: &str) -> Result<i16> {
    let Some(start) = name.find("_angle[") else {
        return Ok(0);
    };
    let angle = parse(brackets(&name[start..])?, "_angle")?;
    ensure!(
        (-3600..=3600).contains(&angle),
        "_angle 使用十分之一度，范围是 -3600..3600"
    );
    Ok(angle)
}
