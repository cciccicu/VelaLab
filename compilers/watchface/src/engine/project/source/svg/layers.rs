//! Split the existing render tree before a visible SVG instance. Keep whole
//! subtrees intact, including clips, masks, filter regions and group opacity.
use super::{Drawing, Picture, tiny_skia, usvg};
use anyhow::{Context, Result, ensure};
use usvg::{Group, Node};

/// Path from the root to the first foreground node in paint order.
fn locate<'a>(group: &'a Group, id: &str, path: &mut Vec<(&'a Group, usize)>) -> bool {
    for (index, node) in group.children().iter().enumerate() {
        path.push((group, index));
        if node.id() == id || matches!(node, Node::Group(g) if locate(g, id, path)) {
            return true;
        }
        path.pop();
    }
    false
}

fn boundary<'a>(root: &'a Group, id: &str) -> Option<Vec<(&'a Group, usize)>> {
    let mut path = Vec::new();
    if !locate(root, id, &mut path) {
        return None;
    }
    // A boundary before the first child is also before the whole group,
    // including any anonymous group usvg added for the child's effects.
    // Stop where a preceding sibling actually belongs behind the overlay.
    while path.len() > 1 && path.last().is_some_and(|&(_, index)| index == 0) {
        path.pop();
    }
    Some(path)
}

// render_node cannot draw a standalone path with zero fill area. A solid
// stroke is simple to draw below, but paint servers need resvg's own
// gradient, pattern and transform handling. For that case alone, ask usvg
// for leaf groups. No XML nodes change, so selectors and IDs stay intact.
pub(super) fn stroke_groups(root: &Group, href: &str) -> Option<&'static str> {
    let path = boundary(root, href.strip_prefix('#')?)?;
    let needs_group = |node: &Node| {
        let Node::Path(p) = node else { return false };
        p.is_visible()
            && node.abs_layer_bounding_box().is_none()
            && p.stroke()
                .is_some_and(|s| !matches!(s.paint(), usvg::Paint::Color(_)))
    };
    path.iter()
        .any(|(g, _)| g.children().iter().any(needs_group))
        .then_some("path, line, polyline, polygon { isolation: isolate }")
}

// A blend that reaches beyond the layer boundary would have to run on the
// device. Blends inside an isolated subtree still have their own backdrop.
fn independent(node: &Node) -> bool {
    match node {
        Node::Group(g) => {
            g.blend_mode() == usvg::BlendMode::Normal
                && (g.should_isolate() || g.children().iter().all(independent))
        }
        _ => true,
    }
}

fn paint(parent: &Group, nodes: &[Node], target: &mut tiny_skia::Pixmap) -> Result<()> {
    for node in nodes {
        if let Some(bounds) = node.abs_layer_bounding_box() {
            // render_node moves the layer origin to (0, 0). Cancel that
            // translation and keep the original SVG parent's transform.
            let placement = parent.abs_transform().pre_translate(bounds.x(), bounds.y());
            resvg::render_node(node, placement, &mut target.as_mut());
        } else if let Node::Path(path) = node
            && path.is_visible()
            && let Some(stroke) = path.stroke()
        {
            // resvg 0.51 render_node requires non-zero *fill* bounds even
            // for a stroked horizontal or vertical line. Groups are fine.
            let usvg::Paint::Color(color) = stroke.paint() else {
                anyhow::bail!(
                    "分层处的水平或竖直线 {:?} 使用渐变或图案描边，请用 <g> 包住该线",
                    path.id()
                );
            };
            let mut ink = tiny_skia::Paint {
                anti_alias: path.rendering_mode().use_shape_antialiasing(),
                ..Default::default()
            };
            ink.set_color_rgba8(color.red, color.green, color.blue, stroke.opacity().to_u8());
            target.stroke_path(
                path.data(),
                &ink,
                &stroke.to_tiny_skia(),
                path.abs_transform(),
                None,
            );
        }
    }
    Ok(())
}

impl Drawing {
    pub(super) fn layers(&self, href: &str, has_paths: bool) -> Result<(Picture, Option<Picture>)> {
        let id = href
            .strip_prefix('#')
            .filter(|s| !s.is_empty())
            .context("foreground 需要本图内的 #id")?;
        let path = boundary(self.tree.root(), id).context("找不到可绘制的前景元素")?;
        // When media removes every overlay, leave the SVG as a single image.
        if !has_paths {
            return Ok((self.render()?, None));
        }

        let mut base = self.pixmap()?;
        let mut front = self.pixmap()?;
        for &(group, index) in &path {
            ensure!(
                !group.should_isolate(),
                "不能拆开带有剪裁、蒙版、滤镜、透明度或混合的组，请把前景 id 放在整组上"
            );
            paint(group, &group.children()[..index], &mut base)?;
        }
        // Include the named element, then all later siblings, inner to outer.
        for (level, &(group, index)) in path.iter().rev().enumerate() {
            let start = index + usize::from(level != 0);
            let tail = &group.children()[start..];
            ensure!(
                tail.iter().all(independent),
                "前景不能使用依赖底图的混合模式"
            );
            paint(group, tail, &mut front)?;
        }
        Ok((self.picture(base), Some(self.picture(front))))
    }
}
