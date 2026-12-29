//! A shape is selected once. Each handler declares its own EasyFace
//! class and attributes next to the conversion that consumes them.
use super::{
    Profile, Screen, THEME_NAMESPACE, angle, brackets, content, groups, image_ref, labels, lists,
    localized, motion, num, parse, required, resource, screen::unit_target, source,
};
use crate::engine::model::*;
use anyhow::{Context, Result, bail, ensure};
use roxmltree::Node;

// The two "health" flags have no sensor ID. Only the widget owning
// the flag can supply it. In particular, never pick one from a child,
// a sibling or another, apparently related field (e.g. heart zone).
fn health_source(n: Node<'_, '_>, flag: u8) -> Result<[u8; 2]> {
    let mut field = None;
    for (key, value) in [
        (
            "v:health-source",
            n.attribute((THEME_NAMESPACE, "health-source")),
        ),
        ("Value_Src", n.attribute("Value_Src")),
        ("Index_Src", n.attribute("Index_Src")),
        ("Data_Src_List", n.attribute("Data_Src_List")),
    ] {
        let Some(value) = value else { continue };
        ensure!(
            !value.contains('|'),
            "Visible_Src={flag} 需要单个健康数据源"
        );
        if key == "Data_Src_List" && value.is_empty() {
            continue;
        }
        let code = source(value, key)?;
        // Some exporters write a zero Value_Src next to Index_Src.
        if code == [0, 0] && key != "v:health-source" {
            continue;
        }
        ensure!(
            // Only catalogued health and sport readings qualify. A native
            // field need not have a separate XML manifest name.
            matches!(code[1], 0x21..=0x2e | 0x52) && crate::sources::by_code(code).is_some(),
            "Visible_Src={flag} 的 {key}={value:?} 不是已知健康数据源"
        );
        ensure!(
            field.is_none_or(|v| v == code),
            "Visible_Src={flag} 的健康数据源冲突，v:health-source 必须与控件绑定一致"
        );
        field = Some(code);
    }
    field.with_context(|| {
        format!("Visible_Src={flag} 未指定健康数据源，请在同一控件上填写 v:health-source")
    })
}

// Flattening a static group distributes its single boolean signal to
// each leaf. No verified atlas can express an AND of independent sources.
fn visibility(
    n: Node<'_, '_>,
    profile: &Profile,
    shape: u16,
    name: &str,
) -> Result<Option<Visibility>> {
    let mut selected = None;
    for owner in n.ancestors().take_while(|p| p.has_tag_name("Widget")) {
        let code = match owner.attribute("Visible_Src") {
            Some(v) => source(v, "Visible_Src")?,
            None => [0, 0],
        };
        ensure!(
            matches!(code, [0, 3 | 6]) || !owner.has_attribute((THEME_NAMESPACE, "health-source")),
            "v:health-source 需要同一控件上的 Visible_Src=3 或 6"
        );
        let filter = match code {
            [0, 0] => continue,
            [0, 1] => Visibility::Unavailable([0x20, 0x31]),
            [0, 2] => Visibility::Unavailable([0x08, 0x41]),
            [0, 3] => Visibility::Unavailable(health_source(owner, 3)?),
            [0, 4] => Visibility::Available([0x20, 0x31]),
            [0, 5] => Visibility::Available([0x08, 0x41]),
            [0, 6] => Visibility::Available(health_source(owner, 6)?),
            code if profile.supports_visibility(code) => Visibility::On(code),
            _ => bail!(
                "此控件或设备尚不支持按 Visible_Src={:04X} 切换可见性",
                u16::from_be_bytes(code)
            ),
        };
        ensure!(
            selected.is_none_or(|(_, v)| v == filter),
            "子控件与分组的 Visible_Src 冲突，不能同时绑定两个可见性信号"
        );
        selected = Some((code, filter));
    }
    let Some((code, visibility)) = selected else {
        return Ok(None);
    };
    let static_group = shape == 34
        && !name.starts_with("app_")
        && !groups::ATTRS
            .iter()
            .any(|&key| n.has_attribute((THEME_NAMESPACE, key)));
    ensure!(
        (static_group
            || matches!(shape, 30 | 33 | 39 | 44)
            || (matches!(visibility, Visibility::Available(_))
                && matches!(shape, 31 | 32 | 41 | 1000 | 1001)))
            && !name.starts_with("btn_")
            && !name.contains("_ref[")
            && (!name.contains("_rgb") || name.ends_with("_rgba")),
        "此控件或设备尚不支持按 Visible_Src={:04X} 切换可见性",
        u16::from_be_bytes(code)
    );
    Ok(Some(visibility))
}

pub(super) struct Item<'a> {
    pub n: Node<'a, 'a>,
    pub shape: u16,
    pub name: String,
    raw_name: &'a str,
    location: &'a Location,
    pos: (i16, i16),
    size: (u16, u16),
    alpha: u8,
    visible: Option<Visibility>,
}

impl<'a> Item<'a> {
    pub(super) fn read(
        n: Node<'a, 'a>,
        offset: (i16, i16),
        location: &'a Location,
        profile: &Profile,
    ) -> Result<Self> {
        ensure!(
            n.has_tag_name("Widget") && n.tag_name().namespace().is_none(),
            "无法识别的节点 <{}>",
            n.tag_name().name()
        );
        let shape = parse::<u16>(required(n, "Shape")?, "Shape")?;
        let raw_name = n.attribute("Name").unwrap_or_default();
        ensure!(raw_name.len() <= 1024, "Name 过长");
        // Directive words are case-insensitive. The bytes after app_ describe
        // an actual path and must retain their original case, even on Windows.
        let folded = raw_name.to_ascii_lowercase();
        let name = folded.as_str();
        // A prefix directive owns its parameter block. For example the "ref"
        // in anim_ref[2@100] is an animation name, not an image attachment.
        let modifiers = if ["anim_", "btn_", "app_"]
            .iter()
            .any(|p| name.starts_with(p))
        {
            ""
        } else {
            name
        };
        ensure!(
            !modifiers.contains("_ref[") || shape == 30,
            "_ref 只支持普通图片关联数字控件"
        );
        ensure!(
            !name.starts_with("anim_") || matches!(shape, 31 | 41),
            "anim_ 仅用于 Shape=31 或 41"
        );
        ensure!(
            !name.starts_with("btn_") || matches!(shape, 30 | 44),
            "btn_ 仅用于 Shape=30 或 44"
        );
        ensure!(
            !name.starts_with("app_") || shape == 34,
            "app_ 仅用于 Shape=34"
        );
        ensure!(
            !name.starts_with("lineprogress_") || matches!(shape, 29 | 42),
            "进度条应为 Shape=42 或 29"
        );
        ensure!(
            !modifiers.contains("_angle[") || matches!(shape, 31 | 32 | 33 | 41 | 1000 | 1001),
            "仅数字、文字及按数据选择的图集支持 _angle"
        );
        ensure!(
            !modifiers.contains("_smooth") || shape == 27,
            "仅指针支持 _smooth"
        );
        ensure!(
            !modifiers.contains("_color["),
            "此配置不支持 _color 着色，请使用已着色的图片"
        );
        let x = offset
            .0
            .checked_add(num(n, "X", 0i16)?)
            .context("叠加后 X 坐标溢出")?;
        let y = offset
            .1
            .checked_add(num(n, "Y", 0i16)?)
            .context("叠加后 Y 坐标溢出")?;
        let width = num(n, "Width", 0u16)?;
        let height = num(n, "Height", 0u16)?;
        ensure!(width != 0 || !n.has_attribute("Width"), "Width 必须大于 0");
        ensure!(
            height != 0 || !n.has_attribute("Height"),
            "Height 必须大于 0"
        );
        // Alpha does not modify a source PNG. A generated Box, however,
        // needs its opacity to be baked into its own pixels.
        let alpha = num(n, "Alpha", 255u8)?;
        let visible = visibility(n, profile, shape, name)?;

        ensure!(
            matches!(shape, 34 | 39) || !n.children().any(|c| c.is_element()),
            "仅普通 Shape=34 分组和横排允许子控件"
        );
        content(n, "Widget")?;
        Ok(Self {
            n,
            shape,
            name: folded,
            raw_name,
            location,
            pos: (x, y),
            size: (width, height),
            alpha,
            visible,
        })
    }

    pub fn expect(&self, class: &str, fields: &[&str], extensions: &[&str]) -> Result<()> {
        const BASE: &[&str] = &[
            "Shape",
            "Name",
            "X",
            "Y",
            "Width",
            "Height",
            "Alpha",
            "Visible_Src",
        ];
        const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";
        for attr in self.n.attributes() {
            let key = attr.name();
            match attr.namespace() {
                None if BASE.contains(&key) || fields.contains(&key) => (),
                Some(THEME_NAMESPACE)
                    if key == "health-source"
                        || extensions.contains(&key)
                        || localized::allowed(self.n, key) => {}
                Some(XSI) if key == "type" => ensure!(
                    attr.value() == class,
                    "xsi:type={} 与 Shape={} 不符，应为 {class}",
                    attr.value(),
                    self.shape
                ),
                _ => bail!("<Widget> 不支持属性 {key}"),
            }
        }
        Ok(())
    }

    fn widget(&self, (x, y): (i16, i16), kind: Kind) -> Widget {
        Widget {
            location: self.location.clone(),
            name: if matches!(
                &kind,
                Kind::Static {
                    button: Some(_),
                    ..
                }
            ) {
                self.name
                    .strip_prefix("btn_")
                    .unwrap_or(&self.name)
                    .split('[')
                    .next()
                    .unwrap_or_default()
                    .to_owned()
            } else {
                self.name.clone()
            },
            x,
            y,
            size: self.size,
            kind,
        }
    }

    // A row needs the declared width after transforms, even when the
    // container itself disappears and only its children are emitted.
    pub(super) fn draw(mut self, depth: u8, screen: &mut Screen<'_>, flow: bool) -> Result<u16> {
        if flow {
            ensure!(
                self.pos == (0, 0),
                "v:layout 自动排列子项，子项的 X、Y 应为 0"
            );
        }
        if self.shape == 34 {
            self.container(depth, screen, flow)?;
            return Ok(self.size.0);
        }
        let width = self.size.0;
        let start = screen.page.widgets.len();
        self.content(depth, screen)?;
        if flow {
            screen.page.flow_item(start, self.size)?;
        }
        Ok(width)
    }

    fn content(&mut self, depth: u8, screen: &mut Screen<'_>) -> Result<()> {
        let page = &mut *screen.page;
        let mut kind = match self.shape {
            27 => return self.hands(page),
            29 | 42 => self.progress(page)?,
            30 => {
                self.expect("FaceWidgetImage", &["Bitmap"], &[])?;
                if unit_target(&self.name).is_some() {
                    return Ok(());
                }
                self.still(image_ref(required(self.n, "Bitmap")?)?)?
            }
            31 | 41 | 1000 | 1001 => lists::images(self, page)?,
            32 => lists::number(self, page)?,
            33 => return self.label(screen),
            39 => {
                self.expect(
                    "FaceWidgetConcatenate",
                    &["Alignment", "Spacing", "AutoWidth_En"],
                    &[],
                )?;
                return labels::concatenate(
                    self.n,
                    self.pos,
                    self.size.0,
                    &self.location.path,
                    depth,
                    screen,
                );
            }
            43 => return self.gauge(page),
            44 => {
                self.expect("FaceWidgetBox", &["Color"], &[])?;
                self.still(page.solid_box(
                    self.size.0,
                    self.size.1,
                    required(self.n, "Color")?,
                    self.alpha,
                )?)?
            }
            _ => bail!("不支持该 Shape={}，无法生成可靠的控件记录", self.shape),
        };
        screen.bind(&self.name, &mut kind)?;
        let mut widget = self.widget(self.pos, kind);
        screen.page.infer_area(&mut widget, None)?;
        push_visible(screen.page, widget, self.visible)
    }

    fn label(&mut self, screen: &mut Screen<'_>) -> Result<()> {
        self.expect(
            "FaceWidgetTextPlus",
            &[
                "FontIndex",
                "Spacing",
                "Color",
                "MaxLength",
                "Alignment",
                "Data_Src_List",
                "Format",
                "Radius",
                "StartAngle",
                "EndAngle",
            ],
            &[
                "font",
                "size",
                "color",
                "missing",
                "values",
                "weight",
                "overflow",
                "line-gap",
                "radial",
                "refresh-ms",
            ],
        )?;
        let mut text = labels::label(self.n, self.size, angle(&self.name)?, screen)?;
        if let Some(ms) = super::binding::interval(self.n)? {
            text.refresh(ms)?;
        }
        if let Some(visible) = self.visible {
            ensure!(
                matches!(visible, Visibility::Available(_))
                    || text
                        .cells
                        .iter()
                        .all(|c| matches!(c.kind, Kind::Static { .. })),
                "动态文字需要与 Visible_Src 绑定相同的单个值"
            );
        }
        self.size.0 = text.width;
        if self.n.has_attribute("Radius") {
            self.size.1 = text.width;
        }
        for mut cell in text.cells {
            screen.bind(&self.name, &mut cell.kind)?;
            let x = self.pos.0.checked_add(cell.x).context("文字 X 溢出")?;
            let y = self.pos.1.checked_add(cell.y).context("文字 Y 溢出")?;
            let item = self.widget((x, y), cell.kind);
            push_visible(screen.page, item, self.visible)?;
        }
        Ok(())
    }

    fn still(&self, file: ImageRef) -> Result<Kind> {
        if self.name.starts_with("btn_") {
            let action = Action::parse(brackets(self.raw_name)?)?;
            return Ok(Kind::Static {
                file,
                button: Some(action),
            });
        }
        Ok(Kind::Static { file, button: None })
    }

    fn container(&mut self, depth: u8, screen: &mut Screen<'_>, flow: bool) -> Result<()> {
        let page = &mut *screen.page;
        self.expect("FaceWidgetContainer", &[], groups::ATTRS)?;
        let n = self.n;
        let has_controls = n.children().any(|c| c.is_element());
        let has_style = groups::ATTRS
            .iter()
            .any(|&key| n.has_attribute((THEME_NAMESPACE, key)));
        if self.name.starts_with("app_") {
            ensure!(
                !has_controls && !has_style,
                "仅普通 Shape=34 分组允许子控件"
            );
            let entry = AppEntry::from_file(decode_target(&self.raw_name[4..])?)?;
            page.widgets.push(self.widget(self.pos, Kind::Entry(entry)));
            return Ok(());
        }
        let turn = match self.name.strip_prefix("group_rot_") {
            None => None,
            Some("90" | "m270") => Some(Turn::Right),
            Some("m90" | "270") => Some(Turn::Left),
            Some("180" | "m180") => Some(Turn::Half),
            Some(_) => bail!("旋转分组需要 group_rot_90、group_rot_m90 或 group_rot_180"),
        };
        if !has_style && turn.is_none() {
            ensure!(
                has_controls,
                "空分组无控件，Lua 入口应名为 app_lua%2Fmain.lua 等"
            );
            return screen.walk(n, self.pos, &self.location.path, depth + 1, flow);
        }
        let style = groups::group(n)?;
        if turn.is_some() {
            ensure!(
                has_controls
                    && matches!(&style, GroupStyle::Panel(p) if p.role == PanelRole::Plain && p.layout.is_none()),
                "group_rot 需要有子控件的固定排版分组"
            );
        }
        if !has_controls
            && let GroupStyle::Panel(Panel {
                action: Some(action),
                layout: None,
                role: PanelRole::Plain,
            }) = &style
        {
            ensure!(
                self.size.0 > 0 && self.size.1 > 0,
                "点击区域必须给出 Width 和 Height"
            );
            let kind = page.hit_area(action.clone())?;
            page.widgets.push(self.widget(self.pos, kind));
            return Ok(());
        }
        let start = page.widgets.len();
        let arranged = matches!(&style, GroupStyle::Panel(p) if p.layout.is_some());
        screen.walk(n, (0, 0), &self.location.path, depth + 1, arranged)?;
        let page = &mut *screen.page;
        let mut children = page.widgets.split_off(start);
        if let Some(turn) = turn {
            let flatten = !has_style && !flow;
            let origin = if flatten { self.pos } else { (0, 0) };
            turn.apply(page, self.size, origin, &mut children)?;
            self.size = turn.size(self.size);
            if flatten {
                page.widgets.extend(children);
                return Ok(());
            }
        }
        let mut group = self.widget(self.pos, Kind::Group { style, children });
        group.name = self.raw_name.to_owned();
        page.infer_area(&mut group, None)?;
        page.widgets.push(group);
        Ok(())
    }

    fn hands(&self, page: &mut Page) -> Result<()> {
        self.expect(
            "FaceWidgetAnalogClock",
            &[
                "HourHandCorrection_En",
                "MinuteHandCorrection_En",
                "Background_ImageName",
                "BgImage_rotate_xc",
                "BgImage_rotate_yc",
                "HourHand_ImageName",
                "HourImage_rotate_xc",
                "HourImage_rotate_yc",
                "MinuteHand_Image",
                "MinuteImage_rotate_xc",
                "MinuteImage_rotate_yc",
                "SecondHand_Image",
                "SecondImage_rotate_xc",
                "SecondImage_rotate_yc",
            ],
            &[],
        )?;
        ensure!(
            self.size.0 > 0 && self.size.1 > 0,
            "指针需要 Width 和 Height"
        );
        for (x, y, kind) in motion::hands(self.n, &self.name, self.pos, self.size)? {
            page.widgets.push(self.widget((x, y), kind));
        }
        Ok(())
    }

    fn gauge(&self, page: &mut Page) -> Result<()> {
        self.expect(
            "FaceWidgetCircularGauge",
            &[
                "Origo_x",
                "Origo_y",
                "StartAngle",
                "EndAngle",
                "Range_Min",
                "Range_Max",
                "Range_MinStep",
                "Range_Step",
                "Range_Min_Src",
                "Range_Max_Src",
                "Range_Val_Src",
                "Pointer_Bitmap",
                "Pointer_Rotate_xc",
                "Pointer_Rotate_yc",
                "Render_Height_Quality_En",
            ],
            &["render", "outside", "refresh-ms"],
        )?;
        let (x, y, kind) = motion::gauge(self.n, page, self.size, self.pos)?;
        page.widgets.push(self.widget((x, y), kind));
        Ok(())
    }

    fn progress(&self, page: &mut Page) -> Result<Kind> {
        self.expect(
            if self.shape == 29 {
                "FaceWidgetCircleProgress"
            } else {
                "FaceWidgetCircleProgressPlus"
            },
            &[
                "Rotate_xc",
                "Rotate_yc",
                "Radius",
                "Line_Width",
                "Butt_cap_ending_style_En",
                "StartAngle",
                "EndAngle",
                "Range_Min",
                "Range_Max",
                "Range_MinStep",
                "Range_Step",
                "Range_Min_Src",
                "Range_Max_Src",
                "Range_Val_Src",
                "Background_ImageName",
                "Foreground_ImageName",
            ],
            &[
                "render",
                "marker",
                "marker-radius",
                "marker-offset",
                "match-unit",
                "refresh-ms",
            ],
        )?;
        motion::progress(
            self.n,
            self.name.starts_with("lineprogress_"),
            page,
            self.size,
        )
    }
}

fn push_visible(page: &mut Page, mut item: Widget, visible: Option<Visibility>) -> Result<()> {
    if let Some(filter) = visible {
        // EasyFace uses the current-temperature flag for weather icons
        // too. Their own missing state includes explicit unknown codes.
        let filter = match (&item.kind, filter) {
            (Kind::Atlas { source, .. }, Visibility::Available([0x20, 0x31]))
                if crate::sources::unknown_weather(source.code).is_some() =>
            {
                Visibility::Available(source.code)
            }
            (Kind::Static { .. }, _) => {
                item.name.clear();
                filter
            }
            _ => filter,
        };
        page.apply_visibility(&mut item.kind, filter)
            .context("Visible_Src")?;
    }
    page.widgets.push(item);
    Ok(())
}

fn decode_target(value: &str) -> Result<String> {
    let mut rest = value.as_bytes();
    let mut out = Vec::new();
    while let Some((&b, tail)) = rest.split_first() {
        if b == b'%' {
            ensure!(
                tail.len() >= 2 && tail[..2].iter().all(u8::is_ascii_hexdigit),
                "app 入口 {value:?} 中的百分号编码无效"
            );
            out.push(u8::from_str_radix(std::str::from_utf8(&tail[..2])?, 16)?);
            rest = &tail[2..];
        } else {
            out.push(b);
            rest = tail;
        }
    }
    resource(&String::from_utf8(out).context("app 入口不是 UTF-8")?)
}
