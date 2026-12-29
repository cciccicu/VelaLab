use super::{Profile, THEME_NAMESPACE, controls::Item, image_ref, required};
use crate::engine::model::{ImageRef, Kind, Location, Page};
use anyhow::{Context, Result, ensure};
use roxmltree::Node;
/// Resolve EasyFace's separate unit images before measuring a row.
/// A later declaration can supply the unit of an earlier number. The
/// encoder receives the same DigitRun as it would for an inline suffix.
pub(super) struct Screen<'a> {
    pub page: &'a mut Page,
    pub profile: &'a Profile,
    units: std::collections::BTreeMap<String, Unit>,
}
struct Unit {
    file: ImageRef,
    location: Location,
    bound: bool,
}

impl Screen<'_> {
    pub fn draw(
        root: Node<'_, '_>,
        prefix: &str,
        profile: &Profile,
        page: &mut Page,
    ) -> Result<()> {
        let mut units = std::collections::BTreeMap::new();
        for node in root.descendants().filter(|n| {
            n.has_tag_name("Widget")
                && n.attribute("Shape")
                    .and_then(|v| v.trim().parse::<u16>().ok())
                    == Some(30)
        }) {
            let name = node
                .attribute("Name")
                .unwrap_or_default()
                .to_ascii_lowercase();
            let Some(target) = unit_target(&name) else {
                continue;
            };
            let pos = node.document().text_pos_at(node.range().start);
            let location = Location::at(format!("{prefix} {name:?}"), pos.row, pos.col);
            let target = target
                .strip_suffix(']')
                .filter(|s| !s.is_empty() && !s.contains(['[', ']']))
                .with_context(|| format!("{location} _ref 需要一个目标控件名"))?;
            let file = required(node, "Bitmap")
                .and_then(image_ref)
                .with_context(|| location.clone())?;
            ensure!(
                !units.contains_key(target),
                "{location} _ref 重复绑定 {target:?}"
            );
            units.insert(
                target.to_owned(),
                Unit {
                    file,
                    location,
                    bound: false,
                },
            );
        }
        let mut screen = Screen {
            page,
            profile,
            units,
        };
        screen.walk(root, (0, 0), prefix, 0, false)?;
        for (name, unit) in screen.units {
            ensure!(
                unit.bound,
                "{} _ref 需要同屏数字控件 {name:?}",
                unit.location
            );
        }
        Ok(())
    }
    pub fn bind(&mut self, name: &str, kind: &mut Kind) -> Result<()> {
        if let Kind::Digits(run) = kind
            && let Some(unit) = self.units.get_mut(name)
        {
            ensure!(
                !unit.bound,
                "{} _ref 匹配多个数字控件 {name:?}",
                unit.location
            );
            ensure!(
                run.suffix.is_none(),
                "{} _ref 与现有单位图重复",
                unit.location
            );
            run.suffix = Some(unit.file.clone());
            unit.bound = true;
        }
        Ok(())
    }
    pub fn walk(
        &mut self,
        parent: Node<'_, '_>,
        offset: (i16, i16),
        prefix: &str,
        depth: u8,
        flow: bool,
    ) -> Result<()> {
        ensure!(depth <= 32, "控件嵌套超过 32 层");
        for (index, n) in parent.children().filter(Node::is_element).enumerate() {
            self.parse_child(n, index, offset, prefix, depth, flow)?;
        }
        Ok(())
    }

    pub(super) fn parse_child(
        &mut self,
        n: Node<'_, '_>,
        index: usize,
        offset: (i16, i16),
        prefix: &str,
        depth: u8,
        flow: bool,
    ) -> Result<u16> {
        let pos = n.document().text_pos_at(n.range().start);
        let name = n.attribute("Name").unwrap_or_default();
        let shape = n.attribute("Shape").unwrap_or("?");
        let choose = if n.has_attribute((THEME_NAMESPACE, "choose")) {
            " v:choose"
        } else {
            ""
        };
        let location = Location::at(
            format!(
                "{prefix}/{}[{}] {name:?} Shape={shape}{choose}",
                n.tag_name().name(),
                index + 1
            ),
            pos.row,
            pos.col,
        );
        Item::read(n, offset, &location, self.profile)
            .and_then(|item| item.draw(depth, self, flow))
            .context(location)
    }
}
pub(super) fn unit_target(name: &str) -> Option<&str> {
    if name.starts_with("btn_") {
        return None;
    }
    name.split_once("_ref[").map(|(_, target)| target)
}
