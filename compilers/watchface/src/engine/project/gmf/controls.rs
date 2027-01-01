//! Editable GMF fields take precedence over stale prop7Raw caches.
use super::*;
use crate::engine::animation::Animation;
pub(super) fn binding(code: &str) -> Result<Binding> {
    ensure!(
        code.starts_with('@') || code.len() == 4,
        "dataSrc={code:?} 应为四位十六进制编号或 @名称"
    );
    Ok(source(code, "dataSrc")?.into())
}

impl tables::Reader<'_, '_> {
    pub(super) fn control(&mut self, el: &Element) -> Result<Kind> {
        let dir = self.dir;
        let res = &mut *self.res;
        Ok(match &el.control {
            Control::Editable { .. } => bail!("可编辑组件应放在页面顶层"),
            Control::Image { image } => Kind::Static {
                file: res.image(
                    dir,
                    image.as_deref().context("element 缺少 image 或 jumpRaw")?,
                )?,
                button: None,
            },
            Control::Pointer {
                data_src,
                image,
                interval,
                max_value,
                image_rotate_x,
                image_rotate_y,
                pointer_unknow25,
                pointer_unknow26,
                all_angle,
            } => {
                // GMF splits the signed start angle at property offsets 24
                // and 25. Both angles are in tenths of a degree.
                let start = i16::from_le_bytes([*pointer_unknow25, *pointer_unknow26]);
                let mut source = binding(data_src)?;
                source.interval = *interval;
                let scale = el.pointer_scale(&mut source, *max_value)?;
                Kind::Pointer(
                    Pointer {
                        file: res.image(dir, image)?,
                        source,
                        pivot: (*image_rotate_x, *image_rotate_y),
                        scale,
                        start_tenths: start,
                        sweep_tenths: *all_angle,
                    }
                    .checked()?,
                )
            }
            Control::Animation {
                image_list,
                anim_interval,
                anim_repeat,
            } => {
                ensure!(
                    *anim_interval > 0 && image_list.len() >= 2,
                    "动画至少需要两帧且 animInterval 应大于零"
                );
                Kind::Animation(Animation::single(
                    res.frames(dir, image_list)?,
                    *anim_repeat,
                    *anim_interval,
                ))
            }
            Control::List(v) => v.lower(el, dir, res)?,
            Control::Number(v) => v.lower(el, dir, res)?,
            Control::Bar {
                data_src,
                image,
                maximum,
            } => {
                // The exporter uses this name for *every* property
                // outside digits, selections and pointers. A label has
                // a zero header, no foreground, and its own source array.
                if data_src == "0000" && maximum.is_none() && image.is_none() {
                    let raw = el.prop7_raw.as_deref().context("系统文字缺少 prop7Raw")?;
                    let data = tables::bytes(raw, el.prop7_length, 48 + 255 + 255 * 2)
                        .context("系统文字 prop7Raw")?;
                    return self.label(&data);
                }
                let image = image.as_deref().context("widge_process 缺少 image")?;
                let Some(&maximum) = maximum.as_ref() else {
                    let raw = el
                        .prop7_raw
                        .as_deref()
                        .context("widge_process 需要 maximum 或完整 prop7Raw")?;
                    let data = tables::bytes(raw, el.prop7_length, 52)
                        .context("widge_process prop7Raw")?;
                    return self.exported_bar(&data, binding(data_src)?.code, image);
                };
                ensure!(maximum > 0, "进度 maximum 应大于零");
                let foreground = res.image(dir, image)?;
                let (width, thickness) = self.page.dimensions(&foreground, Some(&res.declared))?;
                let y = i16::try_from(thickness / 2)?;
                Kind::Progress(Progress {
                    source: binding(data_src)?,
                    foreground,
                    background: None,
                    scale: Scale(Limit::integer(0), Limit::integer(maximum)),
                    geometry: Geometry::Line {
                        start: (0, y),
                        end: (width.try_into()?, y),
                        marker: None,
                    },
                    thickness,
                    round: false,
                })
            }
        })
    }
}

impl Element {
    pub(super) fn lower(
        &self,
        reader: &mut tables::Reader<'_, '_>,
        location: Location,
    ) -> Result<Widget> {
        ensure!(
            self.prop9_length.is_none()
                && self.prop9_index.is_none()
                && self.target_pairs.is_none(),
            "prop9 缺少 jumpRaw 或 prop9Raw"
        );
        let kind = reader.control(self)?;
        let mut child = Widget {
            location,
            name: String::new(),
            x: self.x,
            y: self.y,
            size: (0, 0),
            kind,
        };
        let Some(name) = self.jump_name.as_deref().filter(|n| !n.is_empty()) else {
            ensure!(
                self.jump_code.as_deref().is_none_or(str::is_empty),
                "只有 jumpCode，缺少可识别的 jumpName"
            );
            return Ok(child);
        };
        let action @ Action::Shortcut(_) = Action::parse(name)? else {
            bail!("jumpName 需要系统快捷方式")
        };
        if let Some(raw) = self.jump_code.as_ref().filter(|s| !s.is_empty()) {
            ensure!(
                raw.len() == 8
                    && raw.bytes().all(|c| c.is_ascii_hexdigit())
                    && groups::shortcut(
                        u16::from_str_radix(&raw[4..], 16)?.swap_bytes() & !0x100c
                    )? == action,
                "jumpCode {raw:?} 与 jumpName {name:?} 不符"
            );
        }
        let bounds = reader.page.measure(&child, Some(&reader.res.declared))?;
        let size = bounds.size;
        ensure!(
            size.0 != 0 && size.1 != 0,
            "jumpName 需要可确定尺寸的点击区域"
        );
        if let Kind::Static { button, .. } = &mut child.kind {
            *button = Some(action);
            child.size = size;
            return Ok(child);
        }
        let (dx, dy) = bounds.anchor;
        child.x = dx.try_into().context("点击区域内部 X 溢出")?;
        child.y = dy.try_into().context("点击区域内部 Y 溢出")?;
        Ok(Widget {
            location: child.location.clone(),
            name: String::new(),
            x: self.x.checked_sub(child.x).context("点击区域横坐标溢出")?,
            y: self.y.checked_sub(child.y).context("点击区域纵坐标溢出")?,
            size,
            kind: Kind::Group {
                style: GroupStyle::Panel(Panel {
                    action: Some(action),
                    ..Panel::default()
                }),
                children: vec![child],
            },
        })
    }
}
