//! VelaLab VWF. Resolve the active tree before matching styles,
//! associating named AOD pages or looking up anything in the filesystem.
mod bitmap;
mod controls;
mod css;
mod dial;
mod fields;
mod frames;
mod gradient;
mod graphics;
mod groups;
mod layout;
mod length;
mod media;
mod motion;
mod rect;
mod style;
mod svg;
mod vector;

use super::{files, localized, num, parse, required, resource};
use crate::engine::{
    assets::{AppAssets, Inputs, resolve},
    model::*,
};
use crate::profiles::{self, Firmware, Selection, TargetCapabilities};
use anyhow::{Context, Result, bail, ensure};
use controls::Tag;
use css::Sheet;
use layout::Rect;
use roxmltree::NodeId;
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
};
use style::TextStyle;

type Node<'a> = roxmltree::Node<'a, 'a>;

fn elements(n: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    n.children().filter(|c| c.is_element())
}

// A pasted SVG is a single foreign document, including its root attributes.
// In particular its IDs, <style media="…"> and paths are never VWF nodes.
fn author_nodes(n: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    let mut svg_end = 0;
    n.descendants().filter(move |child| {
        if !child.is_element() || child.range().start < svg_end {
            return false;
        }
        if child.has_tag_name("svg") {
            svg_end = child.range().end;
        }
        true
    })
}

// A shared declaration is evaluated in each consuming page's media
// scope. Only declarations, never pixels or palette state, cross pages.
fn layers(page: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    let root = page.parent_element().unwrap();
    elements(root)
        .filter(|n| n.has_tag_name("bitmap") || n.has_tag_name("vector"))
        .chain(elements(page))
}

fn location(n: Node<'_>) -> Location {
    let pos = n.document().text_pos_at(n.range().start);
    let mut path = format!("VWF <{}>", n.tag_name().name());
    if let Some(id) = n.attribute("id") {
        path.push_str(&format!(" #{id}"));
    } else if let Some(theme) = n.attribute("theme").or_else(|| n.attribute("themes")) {
        path.push_str(&format!(" {theme:?}"));
    }
    Location::at(path, pos.row, pos.col)
}

fn attributes(n: Node<'_>, allowed: &[&str]) -> Result<()> {
    check_attributes(n, allowed, &[])
}

fn check_attributes(n: Node<'_>, allowed: &[&str], shared: &[&str]) -> Result<()> {
    ensure!(n.tag_name().namespace().is_none(), "标签不能带命名空间");
    for a in n.attributes() {
        ensure!(
            a.namespace().is_none()
                && (allowed.contains(&a.name())
                    || shared.contains(&a.name())
                    || (matches!(n.tag_name().name(), "watchface" | "choice")
                        && localized::locale(a.name()))),
            "未知属性 {:?}",
            a.name()
        );
    }
    let is_label = |node: Node<'_>| matches!(Tag::parse(node.tag_name().name()), Some(Tag::Text));
    let content = n.has_tag_name("style")
        || is_label(n)
        || (matches!(
            n.tag_name().name(),
            "frame" | "default" | "missing" | "span"
        ) && n.parent_element().is_some_and(is_label));
    for c in n.children() {
        ensure!(!c.is_pi(), "不支持处理指令");
        if c.is_text() && !content {
            ensure!(
                c.text().unwrap_or_default().trim().is_empty(),
                "此处不能写入文字"
            );
        }
    }
    Ok(())
}

pub(in crate::engine) fn check(root: Node<'_>) -> Result<()> {
    ensure!(
        root.has_tag_name("watchface") && root.tag_name().namespace().is_none(),
        "{} 需要小写根元素 <watchface>",
        location(root)
    );
    if let Some(id) = root.attribute("id") {
        crate::runtime::validate_id(id).with_context(|| location(root))?;
    }
    let name = required(root, "name").with_context(|| location(root))?;
    ensure!(
        name.len() <= 64 && !name.chars().any(char::is_control),
        "{} name 需要 1..64 个 UTF-8 字节的单行标题",
        location(root)
    );
    ensure!(
        elements(root).any(|n| n.has_tag_name("screen")),
        "{} 缺少 <screen>",
        location(root)
    );
    Ok(())
}

fn firmware(root: Node<'_>) -> Result<Option<&'static Firmware>> {
    root.attribute("firmware")
        .map(Firmware::resolve)
        .transpose()
        .with_context(|| location(root))
}

/// Only the author can restrict the list of candidate targets. Never read
/// a font, resolve a preview or inspect a widget to answer this query.
pub(in crate::engine) fn candidates(
    root: Node<'_>,
    defaults: Vec<TargetCapabilities>,
) -> Result<Vec<TargetCapabilities>> {
    let choices = match firmware(root)? {
        Some(f) => vec![profiles::select_target(f.target()?, Some(f))?.0],
        None => defaults,
    };
    let mut matches = Vec::new();
    for view in choices {
        let mut found = false;
        for screen in elements(root).filter(|n| n.has_tag_name("screen")) {
            found |= enabled(screen, &view, None)?;
        }
        if found {
            matches.push(view);
        }
    }
    Ok(matches)
}

fn enabled(
    n: Node<'_>,
    view: &TargetCapabilities,
    scope: Option<media::Scope<'_>>,
) -> Result<bool> {
    n.attribute("media").map_or(Ok(true), |expr| {
        media::evaluate(view, scope, expr)
            .map(|m| m.active)
            .with_context(|| format!("{} media={expr:?}", location(n)))
    })
}

struct ThemePages<'a> {
    name: &'a str,
    day: Node<'a>,
    night: Option<Node<'a>>,
}

// Each expansion of a theme template gets its own styles and selected nodes.
struct Scene<'a> {
    view: &'a TargetCapabilities,
    sheet: &'a Sheet,
    selected: HashSet<NodeId>,
    theme: Option<&'a str>,
    bitmaps: HashMap<String, ImageRef>,
    svg_fonts: std::cell::OnceCell<svg::Fonts>,
}

impl Scene<'_> {
    fn render(
        path: &Path,
        root: Node<'_>,
        view: &TargetCapabilities,
        title: &str,
    ) -> Result<(Vec<Page>, Vec<u32>)> {
        // A stylesheet can refer to styles offered only on other targets.
        let mut names = HashSet::new();
        let mut ids = HashMap::new();
        let mut stylesheet = None;
        for n in elements(root) {
            match n.tag_name().name() {
                "screen" => {
                    if let Some(list) = n.attribute("themes") {
                        names.extend(list.split('|').map(str::trim));
                    } else {
                        names.insert(n.attribute("theme").unwrap_or(title));
                    }
                }
                "aod" | "bitmap" => {}
                "vector" => svg::declaration(n).with_context(|| location(n))?,
                "files" => {
                    attributes(n, &["src", "media"]).with_context(|| location(n))?;
                    ensure!(
                        elements(n).next().is_none(),
                        "{} files 不能包含子元素",
                        location(n)
                    );
                    required(n, "src").with_context(|| location(n))?;
                }
                "style" => {
                    attributes(n, &[]).with_context(|| location(n))?;
                    ensure!(
                        stylesheet.replace(n).is_none(),
                        "{} 只能有一份 style",
                        location(n)
                    );
                    ensure!(
                        elements(n).next().is_none(),
                        "{} 样式表不能包含子元素",
                        location(n)
                    );
                }
                tag => bail!("{} <watchface> 下不支持 <{tag}>", location(n)),
            }
        }
        let mut sheet = Sheet::new(view);
        let mut all_colors = Vec::new();
        let mut pages = Vec::new();
        let mut bytes = 0;
        let ordered = plan(view, root, title, &names)?;
        let one_aod = ordered.len() > 1 && !view.per_theme_aod;
        for ThemePages { day, night, name } in ordered {
            let colors = palette(day, &mut all_colors).with_context(|| location(day))?;
            for n in [Some(day), night].into_iter().flatten() {
                ensure!(
                    pages.len() < 255,
                    "{} 主屏与息屏合计最多 255 页",
                    location(n)
                );
                let theme = Theme {
                    name: name.to_owned(),
                    aod: n != day,
                    colors: colors.clone(),
                };
                let scope = media::Scope {
                    theme: (!(theme.aod && one_aod)).then_some(name),
                    aod: theme.aod,
                    names: &names,
                };
                if let Some(css) = stylesheet {
                    sheet = Sheet::parse(css, view, scope)?;
                    // Ordinary stylesheets depend only on the target. Reuse
                    // them even for projects with hundreds of style pages.
                    if !sheet.per_page {
                        stylesheet = None;
                    }
                }
                let page = Self::select(n, view, scope, &mut ids)
                    .and_then(|selected| {
                        Scene {
                            view,
                            sheet: &sheet,
                            selected,
                            theme: scope.theme,
                            bitmaps: HashMap::new(),
                            svg_fonts: Default::default(),
                        }
                        .page(path, n, theme)
                    })
                    .with_context(|| format!("{} 样式 {name:?}", location(n)))?;
                bytes += page.rendered_bytes;
                ensure!(bytes <= files::MAX_FACE, "主题生成的图片超出容量限制");
                pages.push(page);
            }
        }
        Ok((pages, all_colors))
    }

    fn select<'a>(
        n: Node<'a>,
        view: &TargetCapabilities,
        scope: media::Scope<'_>,
        ids: &mut HashMap<&'a str, Node<'a>>,
    ) -> Result<HashSet<NodeId>> {
        let mut selected = HashSet::new();
        // Descendants are in preorder. Allow the same author node
        // to repeat in the template, but keep authored IDs unique.
        let root = n.parent_element().unwrap();
        for child in layers(n).flat_map(author_nodes) {
            let svg = child.has_tag_name("svg");
            let active = svg || enabled(child, view, Some(scope))?;
            let parent = child.parent_element().unwrap();
            if !active || (parent != n && parent != root && !selected.contains(&parent.id())) {
                continue;
            }
            selected.insert(child.id());
            if !svg && let Some(id) = child.attribute("id") {
                css::identifier(id).with_context(|| location(child))?;
                if let Some(previous) = ids.insert(id, child) {
                    ensure!(
                        previous == child,
                        "{} id={id:?} 重复，首次位于 {}",
                        location(child),
                        location(previous)
                    );
                }
            }
        }
        Ok(selected)
    }

    fn children<'a>(&self, n: Node<'a>) -> impl Iterator<Item = Node<'a>> {
        elements(n).filter(|c| self.selected.contains(&c.id()))
    }

    fn font_path(&self, family: &str) -> Result<String> {
        let path = self
            .sheet
            .fonts
            .get(family)
            .with_context(|| format!("字体 {:?} 尚未用 @font-face 定义", family))?;
        if !path.rsplit_once('.').is_some_and(|(_, ext)| {
            ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("otf")
        }) {
            bail!("@font-face 需要本地 TTF 或 OTF 文件，收到 {path:?}");
        }
        self.asset(path)
    }

    fn asset(&self, value: &str) -> Result<String> {
        let mut path = value.replace("{target}", self.view.id);
        if path.contains("{canvas}") {
            let (width, height) = self.view.profile.canvas;
            path = path.replace("{canvas}", &format!("{width}x{height}"));
        }
        if path.contains("{theme}") {
            let name = self
                .theme
                .context("此机型多样式共用同一份息屏，息屏资源不能使用 {theme}")?;
            // Substitution may name one directory or part of a file. Never
            // let a display name introduce path components or other tokens.
            ensure!(
                !name.contains(['/', '\\', '{', '}']),
                "样式名 {name:?} 不能用于 {{theme}} 资源路径"
            );
            files::relative_name(name).context("样式名不能用于 {theme} 资源路径")?;
            path = path.replace("{theme}", name);
        }
        resource(&path)
    }

    fn image(&self, value: &str) -> Result<ImageRef> {
        if let Some(id) = value.strip_prefix('#') {
            css::identifier(id)?;
            return self.bitmaps.get(id).cloned().with_context(|| {
                format!("找不到图片 #{id}，请在根元素或本页声明 bitmap，合成图片只能引用先前的声明")
            });
        }
        let path = self.asset(value)?;
        ensure!(
            crate::picture::is_image_path(Path::new(&path)),
            "图片 {value:?} 应为 PNG、JPEG 或 BMP"
        );
        ensure!(
            !path.replace("{color}", "").contains(['{', '}']),
            "图片 {value:?} 的路径变量无效"
        );
        Ok(ImageRef::File(path))
    }

    fn page(mut self, path: &Path, n: Node<'_>, theme: Theme) -> Result<Page> {
        let mut page = Page::new(path, theme, None);
        page.location = location(n);
        let parent = Rect::canvas(self.view.profile.canvas);
        for child in layers(n).filter(|c| c.has_tag_name("bitmap")) {
            if self.selected.contains(&child.id()) {
                self.bitmap(child, parent, &mut page)
                    .with_context(|| location(child))?;
            }
        }
        if !page.theme.aod {
            let cover = self.image(required(n, "preview")?).context("preview")?;
            ensure!(!cover.varies(), "preview 不能随配色变化");
            page.preview = Some(cover);
        }
        self.draw(n, parent, &TextStyle::default(), &mut page, 0, false)?;
        ensure!(
            !page.widgets.is_empty(),
            "没有适用于 {} 的可见控件或 Lua 入口",
            self.view.id
        );
        Ok(page)
    }
}

fn plan<'a>(
    view: &TargetCapabilities,
    root: Node<'a>,
    title: &'a str,
    names: &HashSet<&str>,
) -> Result<Vec<ThemePages<'a>>> {
    let mut days = Vec::new();
    let mut nights = HashMap::new();
    let mut shared = None;
    for n in elements(root).filter(|n| n.has_tag_name("screen") || n.has_tag_name("aod")) {
        if !enabled(n, view, None)? {
            // Keep diagnosing malformed queries in inactive branches.
            let page = media::Scope {
                theme: None,
                aod: n.has_tag_name("aod"),
                names,
            };
            for child in author_nodes(n).skip(1).filter(|c| !c.has_tag_name("svg")) {
                enabled(child, view, Some(page))?;
            }
            continue;
        }
        if n.has_tag_name("screen") {
            attributes(n, &["theme", "themes", "preview", "media", "colors"])
                .with_context(|| location(n))?;
        } else {
            attributes(n, &["theme", "themes", "media"]).with_context(|| location(n))?;
        }
        for name in theme_names(n)? {
            if n.has_tag_name("screen") {
                ensure!(days.len() < 255, "{} 主屏最多 255 个样式", location(n));
                days.push((n, name));
            } else if let Some(name) = name {
                ensure!(nights.len() < 255, "{} 息屏最多 255 个样式", location(n));
                ensure!(
                    nights.insert(name, n).is_none(),
                    "{} 息屏 theme={name:?} 重复",
                    location(n)
                );
            } else {
                ensure!(shared.replace(n).is_none(), "{} 共用息屏重复", location(n));
            }
        }
    }
    ensure!(
        !days.is_empty(),
        "{} 没有匹配 {} 的主屏 screen",
        location(root),
        view.id
    );
    ensure!(
        nights.is_empty() || shared.is_none(),
        "{} 不能混用共用和具名息屏",
        location(root)
    );
    let named = !nights.is_empty();
    let count = days.len();
    let mut seen = HashSet::new();
    let mut ordered = vec![];
    for (day, name) in days {
        let name = match name {
            None if count == 1 => title,
            None => bail!("{} 多样式需要为每个 screen 指定 theme", location(day)),
            Some(name) => name,
        };
        ensure!(
            name.len() <= 64 && !name.trim().is_empty() && !name.chars().any(char::is_control),
            "{} theme 需要 1..64 个 UTF-8 字节",
            location(day)
        );
        ensure!(
            seen.insert(name),
            "{} 主屏 theme={name:?} 重复",
            location(day)
        );
        let night = if named {
            Some(
                nights
                    .remove(name)
                    .with_context(|| format!("{} 缺少 theme={name:?} 的同名息屏", location(day)))?,
            )
        } else {
            shared.filter(|_| view.profile.indexed_layout.attach_shared_aod(ordered.len()))
        };
        ordered.push(ThemePages { day, night, name });
    }
    if let Some((name, n)) = nights.into_iter().min_by_key(|(_, n)| n.range().start) {
        bail!("{} 息屏 theme={name:?} 没有匹配的主屏", location(n));
    }
    Ok(ordered)
}

fn theme_names(n: Node<'_>) -> Result<Vec<Option<&str>>> {
    let Some(list) = n.attribute("themes") else {
        return Ok(vec![n.attribute("theme")]);
    };
    ensure!(
        !n.has_attribute("theme"),
        "{} theme 与 themes 不能同时指定",
        location(n)
    );
    let mut names = Vec::new();
    for name in list.split('|').map(str::trim) {
        ensure!(!name.is_empty(), "{} themes 含空样式名", location(n));
        ensure!(names.len() < 255, "{} themes 最多 255 个样式", location(n));
        names.push(Some(name));
    }
    Ok(names)
}

fn palette(screen: Node<'_>, global: &mut Vec<u32>) -> Result<Vec<u32>> {
    let Some(value) = screen.attribute("colors") else {
        return Ok(vec![]);
    };
    let mut local = vec![];
    for s in value.split_whitespace() {
        let rgb = style::rgb(s)?;
        ensure!(!local.contains(&rgb), "colors 配色 {s} 重复");
        local.push(rgb);
        if !global.contains(&rgb) {
            ensure!(global.len() < 32, "最多 32 种配色");
            global.push(rgb);
        }
    }
    ensure!(local.len() >= 2, "colors 需要至少两种不同的颜色");
    Ok(local)
}

// VWF includes active entry points and explicit dependencies only. Lua
// resolves dynamic imports at runtime, so keep paths relative to the VWF.
fn script_files(
    root: Node<'_>,
    view: &TargetCapabilities,
    pages: &[Page],
    app: AppAssets,
    inputs: &mut Inputs,
) -> Result<Vec<(String, PathBuf)>> {
    let dir = &pages[0].dir;
    let mut names = BTreeSet::new();
    for page in pages {
        page.visit_app_files(|name| {
            names.insert(name.to_owned());
        });
    }
    for n in elements(root).filter(|n| n.has_tag_name("files")) {
        if enabled(n, view, None)? {
            let src = required(n, "src")?;
            names.insert(
                resource(src.strip_suffix('/').unwrap_or(src)).with_context(|| location(n))?,
            );
        }
    }
    let mut files = Vec::new();
    for name in names {
        let path = resolve(dir, &name)?;
        if path.is_dir() {
            files.extend(inputs.directory(app, &path, &format!("{name}/"))?);
        } else {
            inputs.files.push(path.clone());
            files.push((app.name(name), path));
        }
    }
    // An explicitly included directory may already contain an entry script.
    files.sort_by_cached_key(|(key, _)| key.to_lowercase());
    files.dedup();
    crate::files::check_file_tree(&files.iter().map(|(key, _)| key.to_lowercase()).collect())?;
    for pair in files.windows(2) {
        ensure!(
            !pair[0].0.eq_ignore_ascii_case(&pair[1].0),
            "脚本资源路径冲突或转换后重名：{}",
            pair[0].0
        );
    }
    Ok(files)
}

pub(in crate::engine) fn load(
    path: &Path,
    root: Node<'_>,
    target: &crate::catalog::Target,
) -> Result<(Project, Selection)> {
    let (view, selection) =
        profiles::select_target(target, firmware(root)?).with_context(|| location(root))?;
    attributes(
        root,
        &["id", "name", "version", "images", "lua-images", "firmware"],
    )
    .with_context(|| location(root))?;
    let images = ImageMode::parse(root.attribute("images").unwrap_or("auto"))
        .with_context(|| format!("{} images", location(root)))?;
    let profile = view.profile;
    let title = required(root, "name")?.to_owned();
    let localized_title =
        localized::attributes(root, None, &title, 64).with_context(|| location(root))?;
    let version = num(root, "version", 65537u32).with_context(|| location(root))?;
    let (mut pages, colors) = Scene::render(path, root, &view, &title)?;
    let mut inputs = Inputs::default();
    if let Some(entry) = pages.iter().find(|p| p.uses_app()) {
        let loc = entry.location.clone();
        let app = AppAssets::parse(root.attribute("lua-images"), selection, Some(version))
            .context(loc.clone())?;
        let files = script_files(root, &view, &pages, app, &mut inputs).context(loc)?;
        app.bind(&mut pages, files);
    }
    let project = Project {
        profile,
        version,
        title,
        colors,
        pages,
        format: Format::Indexed(images),
        inputs,
        editable: None,
        localized_title,
    };
    Ok((project, selection))
}
