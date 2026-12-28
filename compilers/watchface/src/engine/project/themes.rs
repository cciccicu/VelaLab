//! One-file style projects. Bind each optional AOD by style name.
//! Color alternatives are PNG inputs (the editor does not imply a tint).
use super::{
    Format, Page, Project, THEME_NAMESPACE, check_tag, files, required, resource, subdirectory,
    validate_id, walk,
};
use anyhow::{Context, Result, bail, ensure};
use roxmltree::Node;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

pub(in crate::engine) struct Theme {
    pub name: String,
    pub aod: bool,
    pub colors: Vec<u32>,
}

pub(super) fn inline(root: Node<'_, '_>) -> bool {
    root.has_attribute((THEME_NAMESPACE, "colors"))
        || root.children().filter(Node::is_element).any(|n| {
            ["theme", "aod", "colors"]
                .iter()
                .any(|&key| n.has_attribute((THEME_NAMESPACE, key)))
        })
}

pub(super) fn allowed(tag: &str, n: Node<'_, '_>, key: &str) -> bool {
    matches!(
        (tag, key),
        ("FaceProject", "colors") | ("Screen", "theme" | "aod" | "colors")
    ) && inline(n.document().root_element())
}

fn palette(s: &str) -> Result<Vec<u32>> {
    let mut values = Vec::new();
    for word in s.split('|') {
        let value = word.trim();
        ensure!(
            value.len() == 6 && value.bytes().all(|x| x.is_ascii_hexdigit()),
            "v:colors 配色 {word:?} 应为六位 RRGGBB"
        );
        let color = u32::from_str_radix(value, 16)?;
        ensure!(!values.contains(&color), "v:colors 颜色重复 {value}");
        ensure!(values.len() < 32, "配色编号只有五位，最多 32 色");
        values.push(color);
    }
    ensure!(values.len() >= 2, "v:colors 至少需要两种配色");
    Ok(values)
}

pub(super) fn project(
    root: Node<'_, '_>,
    path: &Path,
    profile: &'static super::Profile,
    format: Format,
    version: u32,
    app: crate::engine::assets::AppAssets,
) -> Result<Project> {
    check_tag(root, "FaceProject", &["DeviceType", "Id"])?;
    if let Some(id) = root.attribute("Id").filter(|s| !s.is_empty()) {
        validate_id(id).context("FaceProject.Id 无效")?;
    }
    ensure!(
        root.attribute((THEME_NAMESPACE, "themes")).is_none()
            && subdirectory(files::parent(path), "AOD")?.is_none(),
        "内联主题在同一个工程列出主题及息屏 Screen，不能混用 AOD 目录或 v:themes"
    );
    let default_colors = root
        .attribute((THEME_NAMESPACE, "colors"))
        .map(palette)
        .transpose()?
        .unwrap_or_default();
    let mut title = String::new();
    let mut colors = Vec::new();
    let mut main = HashMap::<&str, Vec<u32>>::new();
    let mut dim = HashSet::new();
    let mut pages = Vec::new();
    let mut used = 0;
    for (i, screen) in root.children().filter(Node::is_element).enumerate() {
        ensure!(i < 32, "多配色表盘最多 32 页");
        check_tag(screen, "Screen", &["Title", "Bitmap"])?;
        let name = screen
            .attribute((THEME_NAMESPACE, "theme"))
            .context("每个 Screen 都需要 v:theme 标识")?;
        ensure!(
            (1..=64).contains(&name.len()),
            "主题名需要 1..64 个 UTF-8 字节"
        );
        let aod = match screen.attribute((THEME_NAMESPACE, "aod")) {
            None | Some("0") => false,
            Some("1") => true,
            _ => bail!("主题 {name:?} 的 v:aod 只支持 0 或 1"),
        };
        if i == 0 {
            ensure!(!aod, "多配色表盘首页不能是息屏");
            title = screen.attribute("Title").unwrap_or_default().to_owned();
            ensure!(title.len() <= 64, "标题超过 64 个 UTF-8 字节");
        } else {
            ensure!(
                screen.attribute("Title").is_none_or(|s| s == title),
                "多配色表盘只有一个标题。用 v:theme 声明主题名"
            );
        }
        let custom = screen.attribute((THEME_NAMESPACE, "colors"));
        let (preview, palette) = if aod {
            ensure!(
                custom.is_none(),
                "息屏 {name:?} 自动沿用正常页的配色，请在正常页指定 v:colors"
            );
            ensure!(
                main.contains_key(name) && dim.insert(name),
                "息屏 {name:?} 必须位于同名正常页之后且只能出现一次"
            );
            ensure!(
                !screen.has_attribute("Bitmap"),
                "息屏 {name:?} 没有独立预览槽"
            );
            (None, main[name].clone())
        } else {
            let local = custom
                .map(palette)
                .transpose()?
                .unwrap_or_else(|| default_colors.clone());
            for &color in &local {
                if !colors.contains(&color) {
                    ensure!(colors.len() < 32, "全部样式合计最多 32 种配色");
                    colors.push(color);
                }
            }
            ensure!(
                main.insert(name, local.clone()).is_none(),
                "正常页名 {name:?} 重复"
            );
            let png = resource(required(screen, "Bitmap")?)?;
            ensure!(!png.contains("{color}"), "主题预览应为固定图片");
            (Some(png), local)
        };
        let mut page = Page::new(path, profile.device_type, preview);
        page.theme = Some(Theme {
            name: name.to_owned(),
            aod,
            colors: palette,
        });
        let location = format!(
            "{} Screen[{}] {name:?}{}",
            path.display(),
            i + 1,
            if aod { " AOD" } else { "" }
        );
        walk(screen, (0, 0), &location, 0, &mut page).context("解析多配色表盘")?;
        ensure!(!page.widgets.is_empty(), "{location} 没有控件");
        used += page.rendered_bytes;
        ensure!(used <= files::MAX_FACE, "工程中生成的图像超过内存限制");
        pages.push(page);
    }
    ensure!(
        !main.is_empty() && (dim.is_empty() || main.len() == dim.len()),
        "需要至少一张正常页，有息屏时每个 v:theme 必须有一对正常页与息屏页"
    );
    // The firmware uses the screen immediately following the active
    // style when entering AOD. Resolve by name before serializing.
    if !dim.is_empty() {
        let mut normal = Vec::new();
        let mut nights = std::collections::HashMap::new();
        for page in pages {
            let theme = page.theme.as_ref().context("缺少样式信息")?;
            if theme.aod {
                nights.insert(theme.name.clone(), page);
            } else {
                normal.push(page);
            }
        }
        pages = Vec::with_capacity(main.len() * 2);
        for page in normal {
            let name = &page.theme.as_ref().context("缺少样式信息")?.name;
            let night = nights.remove(name).context("缺少同名息屏页")?;
            pages.extend([page, night]);
        }
    }
    Ok(Project {
        profile,
        format,
        version,
        app,
        declared: None,
        colors,
        localized_title: super::localized::encode(root, &title, 64)?,
        title,
        pages,
        has_aod: !dim.is_empty(),
    })
}
