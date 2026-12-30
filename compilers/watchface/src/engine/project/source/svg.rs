//! Resolve a complete SVG in its own namespace, CSS and ID scope. The
//! resulting drawing is already in final (rounded) viewport coordinates.
use super::{
    Kind, Node, Page, Rect, Scene, attributes,
    controls::{keys, push},
    css, elements, files, location, required, resolve,
    style::Style,
    vector,
};
use crate::{picture::Picture, xml};
use anyhow::{Context, Result, bail, ensure};
use resvg::{tiny_skia, usvg};
use std::{collections::HashMap, path::Path};
use zeno::Command;

mod colors;
mod fonts;
mod layers;
mod rasters;
mod references;
mod viewport;
pub(super) use fonts::Fonts;

const SVG: &str = "http://www.w3.org/2000/svg";
const XLINK: &str = "http://www.w3.org/1999/xlink";

// A named document has no layout or pixels of its own. The VWF ID belongs
// to the wrapper so even an exported SVG root ID remains private.
pub(super) fn declaration(n: Node<'_>) -> Result<()> {
    attributes(n, &["id", "media"])?;
    required(n, "id")?;
    let mut children = elements(n);
    ensure!(
        children.next().is_some_and(|c| c.has_tag_name("svg")) && children.next().is_none(),
        "根元素下的 vector 只能声明一份内联 <svg>，请在使用处添加轨迹"
    );
    Ok(())
}

fn position(n: Node<'_>) -> roxmltree::TextPos {
    n.document().text_pos_at(n.range().start)
}

// roxmltree's string lookup alone matches *any* namespace by local name.
fn attr<'a>(n: Node<'a>, name: &str) -> Option<&'a str> {
    n.attributes()
        .find(|a| a.name() == name && a.namespace().is_none())
        .map(|a| a.value())
}

fn href(n: Node<'_>) -> Option<&str> {
    // SVG 2 href takes precedence over the older xlink:href in either order.
    attr(n, "href").or_else(|| n.attribute((XLINK, "href")))
}

fn index<'a>(root: Node<'a>) -> Result<HashMap<&'a str, Node<'a>>> {
    ensure!(
        root.has_tag_name("svg") && matches!(root.tag_name().namespace(), None | Some(SVG)),
        "需要 <svg> 根元素，命名空间可省略或使用 {SVG}"
    );
    ensure!(
        attr(root, "src").is_none(),
        "外部 SVG 请用 <vector src=\"…svg\"/>"
    );
    let mut ids = HashMap::new();
    for n in root.descendants().filter(|n| n.is_element()) {
        let xml_id = n.attribute((roxmltree::NS_XML_URI, "id"));
        let Some(id) = attr(n, "id").or(xml_id) else {
            continue;
        };
        // usvg resolves use via the first attribute with local name "id".
        // Don't let a differently namespaced ID silently shadow this one.
        ensure!(
            n.attribute("id") == Some(id) && xml_id.is_none_or(|other| other == id),
            "SVG {} 的 id 属性有歧义，请只保留一个 id={id:?}",
            position(n)
        );
        if let Some(first) = ids.insert(id, n) {
            bail!(
                "SVG id={id:?} 重复，位置 {} 和 {}",
                position(first),
                position(n)
            );
        }
    }
    Ok(ids)
}

// Check the entire sheet after selecting the requested symbol. A malformed
// sibling should not hide an invalid VWF reference to a missing symbol.
fn validate<'a>(root: Node<'a>, ids: &HashMap<&str, Node<'a>>) -> Result<()> {
    for n in root.descendants().filter(|n| n.is_element()) {
        if !matches!(n.tag_name().namespace(), None | Some(SVG)) {
            continue;
        }
        let tag = n.tag_name().name();
        if matches!(tag, "svg" | "symbol" | "marker" | "pattern" | "view")
            && let Some(view) = attr(n, "viewBox")
        {
            vector::view_box(view).with_context(|| format!("SVG {} 的 <{tag}>", position(n)))?;
        }
        match tag {
            "path" => {
                if let Some(d) = attr(n, "d") {
                    // usvg renders the valid prefix of a malformed path.
                    // Diagnose a truncated export before sampling its length.
                    for segment in svgtypes::PathParser::from(d) {
                        segment.with_context(|| format!("SVG {} 的 path 数据无效", position(n)))?;
                    }
                }
            }
            "feImage" => bail!("SVG {} 不支持 <feImage> 滤镜图片", position(n)),
            "script" | "foreignObject" | "animate" | "animateMotion" | "animateTransform"
            | "set" => bail!("SVG {} 不支持 <{tag}>，请使用静态 SVG", position(n)),
            _ => {}
        }
        references::check(n, ids)?;
    }
    references::instances(root, ids)
}

struct Drawing {
    tree: usvg::Tree,
    size: (u16, u16),
}

// Validate and resolve project assets once, even when an SVG has several
// palette entries. Only one variant tree and the original geometry need to
// coexist. Nothing below the VWF frontend sees XML, selectors or SVG IDs.
struct Source<'a> {
    document: viewport::Document,
    fonts: &'a Fonts,
    resolvers: usvg::Resolvers<'a>,
    size: (u16, u16),
}

impl<'a> Source<'a> {
    fn parse(
        root: Node<'_>,
        size: (u16, u16),
        fonts: &'a Fonts,
        dir: &Path,
        symbol: Option<&str>,
    ) -> Result<Self> {
        files::pixels(size.0.into(), size.1.into())?;
        let document = viewport::document(root, size, symbol)?;
        // Never use usvg's default resolver, which can open arbitrary files.
        let resolvers = usvg::Resolvers {
            font: fonts,
            image_href: rasters::resolver(root, dir)?,
        };
        Ok(Self {
            document,
            fonts,
            resolvers,
            size,
        })
    }

    fn drawing(&self, color: Option<u32>, split: Option<&str>) -> Result<Drawing> {
        let text = self.document.colored(color);
        let doc = xml::parse(&text)?;
        let mut options = usvg::Options {
            max_depth: 128,
            ..Default::default()
        };
        let mut tree = usvg::Tree::from_xmltree(&doc, &options, &self.resolvers)?;
        self.fonts.check()?;
        if let Some(boundary) = split
            && let Some(css) = layers::stroke_groups(tree.root(), boundary)
        {
            drop(tree);
            options.style_sheet = Some(css.into());
            tree = usvg::Tree::from_xmltree(&doc, &options, &self.resolvers)?;
            self.fonts.check()?;
        }
        Ok(Drawing {
            tree,
            size: self.size,
        })
    }
}

impl Drawing {
    /// Read the exact path used for this instance, after usvg has resolved
    /// <use>, basic shapes and nested viewports. A definition alone has no
    /// unique transform. A group of several paths has no unique centerline.
    fn geometry(&self, href: &str) -> Result<Vec<Command>> {
        use tiny_skia::PathSegment::*;
        let id = href
            .strip_prefix('#')
            .filter(|s| !s.is_empty())
            .context("href 需要本图内的 #id")?;
        let mut node = self
            .tree
            .node_by_id(id)
            .context("找不到可绘制元素，若路径在 defs 内，请引用画布上 use 的 id")?;
        let path = loop {
            match node {
                usvg::Node::Path(path) => break path,
                usvg::Node::Group(g) => {
                    let [only] = g.children() else {
                        bail!("该组没有唯一的路径，请引用具体图形的 id")
                    };
                    node = only;
                }
                _ => bail!("引用的元素不能转换成路径"),
            }
        };
        let transform = path.abs_transform();
        let map = |mut p: tiny_skia::Point| {
            transform.map_point(&mut p);
            vector::point(p.x.into(), p.y.into())
        };
        path.data()
            .segments()
            .map(|s| {
                Ok(match s {
                    MoveTo(p) => Command::MoveTo(map(p)?),
                    LineTo(p) => Command::LineTo(map(p)?),
                    QuadTo(a, p) => Command::QuadTo(map(a)?, map(p)?),
                    CubicTo(a, b, p) => Command::CurveTo(map(a)?, map(b)?, map(p)?),
                    Close => Command::Close,
                })
            })
            .collect()
    }

    fn pixmap(&self) -> Result<tiny_skia::Pixmap> {
        let (width, height) = self.size;
        tiny_skia::Pixmap::new(width.into(), height.into()).context("SVG 尺寸无效")
    }

    fn render(&self) -> Result<Picture> {
        let mut target = self.pixmap()?;
        resvg::render(
            &self.tree,
            tiny_skia::Transform::identity(),
            &mut target.as_mut(),
        );
        Ok(self.picture(target))
    }

    fn picture(&self, target: tiny_skia::Pixmap) -> Picture {
        let (width, height) = self.size;
        // tiny-skia works in premultiplied sRGB. Picture and compositing use
        // straight RGBA. Leaving these premultiplied darkens translucent edges.
        let mut rgba = target.take();
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let alpha = u16::from(pixel[3]);
            if (1..255).contains(&alpha) {
                for c in &mut pixel[..3] {
                    *c = ((u16::from(*c) * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
        }
        Picture {
            width,
            height,
            rgba,
        }
    }
}

impl Scene<'_> {
    fn svg_fonts(&self, page: &Page) -> &Fonts {
        self.svg_fonts.get_or_init(|| Fonts::new(self, &page.dir))
    }

    fn named_svg<'a>(&self, n: Node<'a>, id: &str) -> Result<Node<'a>> {
        css::identifier(id)?;
        self.children(n.document().root_element())
            .find(|c| c.has_tag_name("vector") && c.attribute("id") == Some(id))
            .and_then(|v| elements(v).next())
            .with_context(|| format!("找不到 SVG #{id}，请在 watchface 下声明 vector 并检查 media"))
    }

    pub(super) fn inline_svg(&self, n: Node<'_>, parent: Rect, page: &mut Page) -> Result<Rect> {
        let drawing = Source::parse(n, parent.size()?, self.svg_fonts(page), &page.dir, None)?
            .drawing(None, None)?;
        let file = page.add_picture(drawing.render()?)?;
        push(n, page, parent, Kind::Static { file, button: None })
    }

    pub(super) fn vector(
        &self,
        n: Node<'_>,
        parent: Rect,
        style: Style,
        page: &mut Page,
    ) -> Result<Rect> {
        keys(n, &["src", "symbol", "action", "foreground"])?;
        let symbol = n.attribute("symbol");
        let rect = style.layout.place(parent, (parent.width, parent.height))?;
        let size = rect.size()?;
        let mut children = self.children(n).peekable();
        let src = n.attribute("src");
        if src.is_some() {
            ensure!(
                !children.peek().is_some_and(|c| c.has_tag_name("svg")),
                "vector 的 src 和内联 SVG 只能选一个"
            );
        }
        let fonts = self.svg_fonts(page);
        let (source, origin) = if let Some(src) = src.filter(|s| !s.starts_with('#')) {
            let name = self.asset(src)?;
            ensure!(
                Path::new(&name)
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("svg")),
                "vector 的 src={src:?} 应为 .svg 文件"
            );
            let path = resolve(&page.dir, &name)?;
            let text = super::super::project_text(&path)?;
            let source = xml::parse(&text)
                .and_then(|doc| {
                    Source::parse(
                        doc.root_element(),
                        size,
                        fonts,
                        files::parent(&path),
                        symbol,
                    )
                })
                .with_context(|| format!("SVG {}", path.display()))?;
            (source, path.display().to_string())
        } else {
            let root = if let Some(id) = src.and_then(|s| s.strip_prefix('#')) {
                self.named_svg(n, id)?
            } else {
                children
                    .next()
                    .context("vector 需要一个完整的 <svg> 或 src")?
            };
            let source = Source::parse(root, size, fonts, &page.dir, symbol)
                .with_context(|| location(root))?;
            (source, location(root).to_string())
        };
        let base_action = n.has_attribute("action");
        let mut has_action = base_action;
        let mut overlays = Vec::new();
        for child in children {
            ensure!(
                child.has_tag_name("path"),
                "{} vector 的一份 SVG 后只能放引用它的 path",
                location(child)
            );
            let href = required(child, "href").with_context(|| location(child))?;
            if child.has_attribute("action") {
                ensure!(
                    !has_action,
                    "{} 与底图共用一个点击框，只能设置一个 action",
                    location(child)
                );
                has_action = true;
            }
            overlays.push((child, href));
        }
        let art = source
            .paint(self.view, page, n, &overlays, &style)
            .with_context(|| format!("SVG {origin}"))?;
        if let Some((at, file)) = art
            .base
            .store(page, rect, !base_action && art.front.is_some())?
        {
            self.static_layer(n, page, at, file)?;
        }
        for ((child, href), commands) in overlays.into_iter().zip(art.paths) {
            let overlay = || -> Result<()> {
                let style = self.sheet.resolve(child, &style.text)?;
                let start = page.widgets.len();
                self.path(child, rect, style, page, Some(commands))?;
                self.filter_layers(child, page, start)
            };
            overlay()
                .with_context(|| format!("{} 引用 SVG {origin} 的 {href:?}", location(child)))?;
        }
        if let Some(front) = art.front
            && let Some((at, file)) = front.store(page, rect, true)?
        {
            push(n, page, at, Kind::Static { file, button: None })?;
        }
        Ok(rect)
    }
}
