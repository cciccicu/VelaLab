//! GMF's editable wfDef.json. Resource indices and cached property bytes
//! belong to the previous build. Resolve the named artwork and typed fields
//! afresh, never transplant opaque binary records into a different layout.
use super::{
    super::{
        assets::{self, AppAssets, Declared, InputImage},
        images::Codec,
    },
    Action, Binding, Format, GroupStyle, Kind, NumberOrigin, Page, Panel, Picture, Project, Theme,
    Widget, files, finish_mapping,
    profiles::{Encoding, Selection},
    resource, source, validate_id,
};
use crate::scale::{Limit, Scale};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, de::IgnoredAny};
use std::path::Path;

mod groups;
use groups::{Extra, Tables};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Definition {
    name: String,
    id: String,
    preview_img: String,
    version: Option<u32>,
    device_type: Option<String>,
    #[serde(default)]
    force_index256: bool,
    #[serde(default)]
    elements_normal: Vec<Element>,
    #[serde(default)]
    elements_aod: Vec<Element>,
    #[serde(default)]
    faces: Vec<Face>,
    face_style_count: Option<usize>,
    #[serde(default)]
    face_names: Vec<String>,
    #[serde(rename = "namedFaceRecords")]
    _named: Option<bool>,
    #[serde(default)]
    extra_prop7_normal: Vec<Extra>,
    #[serde(default)]
    extra_prop7_aod: Vec<Extra>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Face {
    name: String,
    image_dir: String,
    elements: Vec<Element>,
    #[serde(default)]
    extra_prop7: Vec<Extra>,
    image_defs: Option<Vec<u32>>,
    image_list_defs: Option<Vec<u32>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Element {
    x: i16,
    y: i16,
    jump_name: Option<String>,
    jump_code: Option<String>,
    jump_raw: Option<String>,
    prop9_length: Option<usize>,
    prop9_index: Option<u32>,
    #[serde(rename = "prop7Raw")]
    _cached: Option<String>,
    #[serde(rename = "prop7Length")]
    _length: Option<u32>,
    #[serde(rename = "prop7Index")]
    _index: Option<u32>,
    #[serde(flatten)]
    control: Control,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all_fields = "camelCase", deny_unknown_fields)]
enum Control {
    #[serde(rename = "element")]
    Image { image: Option<String> },
    #[serde(rename = "widge_pointer")]
    Pointer {
        data_src: String,
        image: String,
        interval: u16,
        max_value: i32,
        image_rotate_x: i16,
        image_rotate_y: i16,
        #[serde(default)]
        pointer_unknow25: u8,
        #[serde(default)]
        pointer_unknow26: u8,
        all_angle: i16,
    },
    #[serde(rename = "element_anim")]
    Animation {
        image_list: Vec<String>,
        anim_interval: u16,
        #[serde(default)]
        anim_repeat: u16,
    },
    #[serde(rename = "widge_dignum")]
    Number {
        data_src: String,
        image_list: Vec<String>,
        image: Option<String>,
        show_count: Option<u8>,
        #[serde(default)]
        show_zero: bool,
        align: Option<u8>,
        #[serde(default)]
        // Some editors export the signed spacing as its storage byte.
        spacing: i16,
    },
    #[serde(rename = "widge_imagelist")]
    List {
        data_src: String,
        image_list: Vec<String>,
        #[serde(default)]
        image_index_list: Vec<i32>,
    },
    #[serde(rename = "widge_process")]
    Bar {
        data_src: String,
        image: String,
        maximum: i32,
    },
}

fn read(path: &Path) -> Result<Definition> {
    let text = super::project_text(path)?;
    let d: Definition = serde_json::from_str(&text).context("wfDef.json 格式或控件字段错误")?;
    validate_id(&d.id).context("wfDef.json 的 id 无效")?;
    ensure!(
        !d.name.trim().is_empty() && d.name.len() <= 64 && !d.name.contains('\0'),
        "表盘名称需要 1..64 个 UTF-8 字节"
    );
    ensure!(!d.preview_img.is_empty(), "缺少 previewImg");
    if d.faces.is_empty() {
        ensure!(
            !d.elements_normal.is_empty(),
            "wfDef.json 缺少 elementsNormal 或 faces"
        );
        ensure!(
            d.face_names.len() <= 1 + usize::from(!d.elements_aod.is_empty()),
            "faceNames 与明暗页数不符"
        );
    } else {
        ensure!(
            d.elements_normal.is_empty()
                && d.elements_aod.is_empty()
                && d.face_names.is_empty()
                && d.extra_prop7_normal.is_empty()
                && d.extra_prop7_aod.is_empty(),
            "faces 的控件、名称与 extraProp7 需要放在各自样式内"
        );
        ensure!(
            d.faces.len() <= 32 && d.face_style_count.is_none_or(|n| n == d.faces.len()),
            "仅支持 faces 的 1..32 个独立正常样式，息屏请用 elementsAod"
        );
        ensure!(
            d.faces.iter().all(|face| !face.elements.is_empty()),
            "faces 需要控件"
        );
    }
    Ok(d)
}

pub(in crate::engine) fn device_type(path: &Path) -> Result<Option<String>> {
    // Discovery and target selection only need the project signature and
    // optional product tag. Decode widgets and report their errors at build time.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Header {
        device_type: Option<String>,
        #[serde(rename = "previewImg")]
        _preview: IgnoredAny,
        #[serde(default)]
        elements_normal: Vec<IgnoredAny>,
        #[serde(default)]
        faces: Vec<IgnoredAny>,
    }
    let text = super::project_text(path)?;
    let header: Header = serde_json::from_str(&text).context("wfDef.json 工程头无效")?;
    ensure!(
        !header.elements_normal.is_empty() || !header.faces.is_empty(),
        "wfDef.json 缺少 elementsNormal 或 faces"
    );
    Ok(header.device_type)
}

struct Resources<'a> {
    root: &'a Path,
    codec: Codec,
    declared: Declared,
}

impl Resources<'_> {
    fn image(&mut self, dir: &str, name: &str) -> Result<String> {
        let mut key = format!("{dir}/{}", resource(name)?);
        if !key.to_ascii_lowercase().ends_with(".png") {
            key.push_str(".png");
        }
        if !self.declared.images.contains_key(&key) {
            let path = assets::resolve(self.root, &key)?;
            self.declared.images.insert(
                key.clone(),
                InputImage {
                    path,
                    codec: self.codec,
                    tint: None,
                },
            );
        }
        Ok(key)
    }
    fn frames(&mut self, dir: &str, names: Vec<String>) -> Result<Vec<String>> {
        ensure!((1..=255).contains(&names.len()), "imageList 应有 1..255 帧");
        names
            .into_iter()
            .map(|name| self.image(dir, &name))
            .collect()
    }
    fn size(&self, key: &str) -> Result<(u16, u16)> {
        let bytes = files::read(&self.declared.images[key].path, files::MAX_PNG)?;
        let r = Picture::png_reader(&bytes)?;
        Ok((r.info().width.try_into()?, r.info().height.try_into()?))
    }
}

fn binding(code: &str) -> Result<Binding> {
    ensure!(
        code.starts_with('@') || code.len() == 4,
        "dataSrc={code:?} 应为四位十六进制编号或 @名称"
    );
    Ok(source(code, "dataSrc")?.into())
}

// A per-frame table lists thresholds. A longer GMF table instead
// maps consecutive readings (starting at zero) to frame indices.
// Emit one threshold per change so a full-screen background is not
// duplicated for every hour.
fn map_frames(files: &mut Vec<String>, keys: &mut Vec<i32>) -> Result<()> {
    if keys.is_empty() {
        return Ok(());
    }
    if keys.len() > files.len() {
        let original = std::mem::take(files);
        for (value, index) in std::mem::take(keys).into_iter().enumerate() {
            let frame = original
                .get(index as usize)
                .with_context(|| format!("imageIndexList[{value}] 的帧号 {index} 超出图集范围"))?;
            if files.last() != Some(frame) {
                ensure!(files.len() < 255, "imageIndexList 变化区间超过 255 个");
                files.push(frame.clone());
                keys.push(value.try_into()?);
            }
        }
    }
    ensure!(
        keys.len() == files.len(),
        "imageIndexList 的阈值数量少于帧数"
    );
    finish_mapping(files, keys, None)
}

impl Control {
    fn lower(self, res: &mut Resources<'_>, dir: &str) -> Result<Kind> {
        Ok(match self {
            Self::Image { image } => Kind::Static {
                file: res.image(dir, &image.context("element 缺少 image 或 jumpRaw")?)?,
                button: None,
            },
            Self::Pointer {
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
                ensure!(max_value > 0, "指针 maxValue 应大于零");
                ensure!(interval >= 16, "指针 interval 不能低于 16 ms");
                ensure!(all_angle != 0, "指针 allAngle 不能为零");
                // GMF splits the signed start angle at property offsets 24
                // and 25. Both angles are in tenths of a degree.
                let start = i16::from_le_bytes([pointer_unknow25, pointer_unknow26]);
                let mut source = binding(&data_src)?;
                source.interval = interval;
                Kind::Pointer {
                    file: res.image(dir, &image)?,
                    source,
                    pivot: (image_rotate_x, image_rotate_y),
                    scale: Scale(Limit::integer(0), Limit::integer(max_value)),
                    start,
                    sweep: all_angle,
                }
            }
            Self::Animation {
                image_list,
                anim_interval,
                anim_repeat,
            } => {
                ensure!(
                    anim_interval > 0 && image_list.len() >= 2,
                    "动画至少需要两帧且 animInterval 应大于零"
                );
                Kind::Animation {
                    files: res.frames(dir, image_list)?,
                    repeat: anim_repeat,
                    delay: anim_interval,
                }
            }
            Self::List {
                data_src,
                image_list,
                mut image_index_list,
            } => {
                let mut files = res.frames(dir, image_list)?;
                let explicit_keys = !image_index_list.is_empty();
                let source = binding(&data_src)?;
                // GMF exposes signed temperature thresholds as their u16
                // storage values. Dense per-reading maps hold frame IDs.
                if image_index_list.len() == files.len() && Binding::is_temperature(source.code) {
                    for value in &mut image_index_list {
                        if let Ok(unsigned) = u16::try_from(*value) {
                            *value = i32::from(unsigned as i16);
                        }
                    }
                }
                map_frames(&mut files, &mut image_index_list)?;
                Kind::Atlas {
                    files,
                    source,
                    values: image_index_list,
                    explicit_keys,
                    rotation: None,
                }
            }
            Self::Number {
                data_src,
                image_list,
                image,
                show_count,
                show_zero,
                align,
                spacing,
            } => {
                // Six-digit GMF IDs include the format byte. In particular,
                // 082105 is a five-place step count even in editors showing 2.
                let (source, format) =
                    if data_src.len() == 6 && data_src.bytes().all(|c| c.is_ascii_hexdigit()) {
                        (
                            binding(&data_src[..4])?,
                            u8::from_str_radix(&data_src[4..], 16)?,
                        )
                    } else {
                        let n = show_count.context("四位 dataSrc 需要 showCount")?;
                        ensure!(n <= 15, "showCount 最多 15 位");
                        (binding(&data_src)?, n)
                    };
                let (digits, decimals) = (format & 15, format >> 4);
                ensure!((-128..=255).contains(&spacing), "spacing 超出单字节范围");
                let min_frames = match source.code {
                    _ if decimals > 0 => 12,
                    [0x0a, 0x11] => 3,
                    [0x12 | 0x1a, 0x11] => 6,
                    _ => 10,
                };
                ensure!(
                    digits > 0 && decimals <= 2 && (decimals == 0 || digits >= decimals + 2),
                    "dataSrc 或 showCount 数字位数无效"
                );
                ensure!(
                    (min_frames..=12).contains(&image_list.len()),
                    "数字图集需要 {min_frames}..12 帧"
                );
                let align = match align.unwrap_or(1) {
                    0 => 2,
                    1 => 0,
                    2 => 1,
                    _ => bail!("align 应为右 0、左 1 或居中 2"),
                };
                Kind::Digits {
                    files: res.frames(dir, image_list)?,
                    source,
                    digits,
                    decimals,
                    align,
                    spacing: spacing as i8,
                    suffix: image
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .map(|n| res.image(dir, n))
                        .transpose()?,
                    blanking: !show_zero,
                    trailing_zero: false,
                    angle: 0,
                    origin: NumberOrigin::Anchor { point_spacing: 0 },
                }
            }
            Self::Bar {
                data_src,
                image,
                maximum,
            } => {
                ensure!(maximum > 0, "进度 maximum 应大于零");
                let foreground = res.image(dir, &image)?;
                let (width, thickness) = res.size(&foreground)?;
                let y = i16::try_from(thickness / 2)?;
                Kind::Progress {
                    source: binding(&data_src)?,
                    foreground,
                    background: None,
                    scale: Scale(Limit::integer(0), Limit::integer(maximum)),
                    marker: None,
                    origin: (0, y),
                    from: width.try_into()?,
                    extent: y,
                    radius: 0,
                    thickness,
                    round: false,
                    line: true,
                }
            }
        })
    }
}

impl Element {
    fn lower(
        self,
        res: &mut Resources<'_>,
        dir: &str,
        location: String,
        tables: &Tables<'_>,
        page: &mut Page,
    ) -> Result<Widget> {
        if self.jump_raw.is_some() {
            ensure!(
                matches!(self.control, Control::Image { image: None }),
                "jumpRaw 需要独立的 element 分组"
            );
            return tables.group(&self, res, dir, location, page);
        }
        ensure!(
            self.prop9_length.is_none() && self.prop9_index.is_none(),
            "prop9 缺少 jumpRaw"
        );
        let kind = self.control.lower(res, dir)?;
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
        let Action::Shortcut(code) = Action::parse(name)? else {
            bail!("jumpName 需要系统快捷方式")
        };
        if let Some(raw) = self.jump_code {
            ensure!(
                raw.len() == 8
                    && raw.bytes().all(|c| c.is_ascii_hexdigit())
                    && u16::from_str_radix(&raw[4..], 16)?.swap_bytes() & !0x100c == code,
                "jumpCode {raw:?} 与 jumpName {name:?} 不符"
            );
        }
        let action = Action::Shortcut(code);
        // GMF supplies no hit rectangle. Derive it from the full run,
        // preserving the local anchor when placing it inside a tap group.
        let (size, anchor) = match &mut child.kind {
            Kind::Static { file, button } => {
                *button = Some(action);
                child.size = res.size(file)?;
                return Ok(child);
            }
            Kind::Digits {
                files,
                digits,
                spacing,
                suffix,
                align,
                ..
            } => {
                let (width, height) = res.size(&files[0])?;
                let (sw, sh) = suffix
                    .as_deref()
                    .map(|n| res.size(n))
                    .transpose()?
                    .unwrap_or_default();
                let cells = i32::from(*digits);
                let full =
                    i32::from(width) * cells + i32::from(*spacing) * (cells - 1) + i32::from(sw);
                (
                    (u16::try_from(full)?, height.max(sh)),
                    i16::try_from(full * i32::from(*align) / 2)?,
                )
            }
            Kind::Atlas { files, .. } => (res.size(&files[0])?, 0),
            _ => bail!("此类控件不支持 jumpName"),
        };
        child.x = anchor;
        child.y = 0;
        Ok(Widget {
            location: child.location.clone(),
            name: String::new(),
            x: self.x.checked_sub(anchor).context("点击区域横坐标溢出")?,
            y: self.y,
            size,
            kind: Kind::Group {
                style: GroupStyle::Panel(Panel {
                    choice: None,
                    branch: None,
                    action: Some(action),
                    layout: None,
                }),
                children: vec![child],
            },
        })
    }
}

pub(in crate::engine) fn load(path: &Path, selection: Selection) -> Result<Project> {
    let d = read(path)?;
    if let Some(code) = d.device_type {
        selection.check_product(&code)?;
    }
    let profile = selection.profile;
    let mut res = Resources {
        root: files::parent(path),
        codec: if d.force_index256 {
            Codec::new(Encoding::I8Rle)
        } else {
            Codec::adaptive(profile.default_encoding)
        },
        declared: Declared::default(),
    };
    let has_aod = !d.elements_aod.is_empty();
    let mut pages = vec![];
    let mut add = |name: String,
                   folder: &str,
                   items: Vec<Element>,
                   aod: bool,
                   tables: Tables<'_>|
     -> Result<()> {
        let dir = resource(folder)?;
        let preview = if aod {
            None
        } else {
            Some(res.image(&dir, &d.preview_img)?)
        };
        ensure!(
            !name.trim().is_empty() && name.len() <= 64 && !name.contains('\0'),
            "样式名应有 1..64 个 UTF-8 字节"
        );
        let mut page = Page::new(path, profile.device_type, preview);
        for (i, item) in items.into_iter().enumerate() {
            let location = format!(
                "wfDef.json {name} 第 {} 个控件 ({}, {})",
                i + 1,
                item.x,
                item.y
            );
            let widget = item
                .lower(&mut res, &dir, location.clone(), &tables, &mut page)
                .context(location)?;
            page.widgets.push(widget);
        }
        page.theme = Some(Theme {
            name,
            aod,
            colors: vec![],
        });
        pages.push(page);
        Ok(())
    };
    if d.faces.is_empty() {
        let mut names = d.face_names.into_iter();
        add(
            names.next().unwrap_or_else(|| "样式1".into()),
            "images",
            d.elements_normal,
            false,
            Tables::new(&d.extra_prop7_normal, None, None)?,
        )?;
        if has_aod {
            add(
                names.next().unwrap_or_else(|| "息屏".into()),
                "images_aod",
                d.elements_aod,
                true,
                Tables::new(&d.extra_prop7_aod, None, None)?,
            )?;
        }
    } else {
        for face in d.faces {
            add(
                face.name,
                &face.image_dir,
                face.elements,
                false,
                Tables::new(
                    &face.extra_prop7,
                    face.image_defs.as_deref(),
                    face.image_list_defs.as_deref(),
                )?,
            )?;
        }
    }
    Ok(Project {
        profile,
        version: d.version.unwrap_or(0x10000),
        app: AppAssets::parse(None, selection, d.version)?,
        declared: Some(res.declared),
        title: d.name,
        localized_title: None,
        format: Format::Adaptive,
        colors: vec![],
        pages,
        has_aod,
    })
}
