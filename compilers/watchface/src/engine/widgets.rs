use super::{
    assets::Images,
    images::Codec,
    layout::{self, ACTION, ANIM, APP, ELEMENT, IMAGE, LIST, Layout, WIDGET, put16, put32},
    project::{Binding, Format, GroupStyle, Kind, Marker, Project, Widget},
};
use anyhow::{Context, Result, bail, ensure};
use std::{collections::HashMap, rc::Rc};

mod groups;
use groups::Placement;

pub(super) fn build(
    project: &Project,
    id: &str,
    wide_groups: bool,
    weights: Option<crate::profiles::Weights>,
) -> Result<Vec<u8>> {
    let mut pages: Vec<Layout> = vec![];
    let mut preview = vec![];
    let mut used = 0;
    let mut main_app = None;
    for (i, page) in project.pages.iter().enumerate() {
        let colors = page
            .theme
            .as_ref()
            .map_or(&[][..], |theme| theme.colors.as_slice());
        let mut layout = if project.format.extended() {
            Layout::indexed(pages.last(), !colors.is_empty())
        } else if i == 0 {
            Layout::default()
        } else {
            pages[i - 1].next_page()
        };
        let aod = page
            .theme
            .as_ref()
            .map_or(i == 1 && project.has_aod, |t| t.aod);
        let mut app = Rc::new(HashMap::new());
        if page.uses_app() {
            // AOD and ordinary styles may reference the same app/ tree.
            // An explicit AOD/app is a separate, page-local resource set.
            let local = page.dir != project.pages[0].dir
                && aod
                && super::project::subdirectory(&page.dir, "app")?.is_some();
            if !local && let Some((owner, first)) = &main_app {
                app = Rc::clone(first);
                layout.shared_app = Some(*owner);
            } else {
                let dir = if local {
                    &page.dir
                } else {
                    &project.pages[0].dir
                };
                let table = Rc::make_mut(&mut app);
                let inputs = if let Some(input) = &project.declared {
                    input.files.clone()
                } else {
                    project.app.files(dir).with_context(|| {
                        if aod {
                            "读取 AOD app 资源"
                        } else {
                            "读取 app 资源"
                        }
                    })?
                };
                let prefix = project.app.prefix(&project.pages[0].dir, local)?;
                for (name, path) in inputs {
                    let installed = format!("{prefix}{name}");
                    let block = project.app.block(&path, &installed).with_context(|| {
                        format!("编译 app 资源 {} 为 app/{installed}", path.display())
                    })?;
                    table.insert(name, layout.push(APP, block)?);
                }
                if !local {
                    main_app = Some((i, Rc::clone(&app)));
                }
            }
        }
        let images = Images::for_page(page, project.declared.as_ref())?;
        let mut builder = Builder {
            wide_groups,
            weights,
            codec: if project.format == Format::Adaptive {
                Codec::adaptive(project.profile.default_encoding)
            } else {
                Codec::new(project.profile.encoding(project.format))
            },
            format: project.format,
            colors,
            layout,
            aod,
            images,
            lists: HashMap::new(),
            app,
            digits: HashMap::new(),
            attachments: Vec::new(),
        };
        if i == 0 || (project.format.extended() && !builder.aod) {
            let cover = page.preview.as_deref().context("缺少预览图 Bitmap")?;
            let data = builder
                .images
                .image(
                    cover,
                    builder.images.codec(cover, builder.codec),
                    Some(project.profile.preview_sizes),
                )
                .context("编译 Screen.Bitmap 预览图")?;
            if project.format.extended() {
                used += data.len();
                builder.layout.preview = Some(data);
            } else {
                preview = data;
            }
        }
        for widget in &page.widgets {
            builder
                .emit(widget)
                .with_context(|| widget.location.clone())?;
        }
        for (target, image, location) in builder.attachments {
            let widget = match target {
                DigitKey::Direct(id) => id,
                DigitKey::Named(name) => builder
                    .digits
                    .get(&name)
                    .copied()
                    .flatten()
                    .with_context(|| format!("{location} _ref 需要唯一的同屏数字控件 {name:?}"))?,
            };
            builder
                .layout
                .attach(widget, image)
                .with_context(|| location)?;
        }
        used += builder.layout.bytes();
        ensure!(
            used + preview.len() <= super::files::MAX_FACE,
            "表盘总大小超出限制"
        );
        pages.push(builder.layout);
    }
    if project.format.extended() {
        return super::themes::indexed(project, id, pages, wide_groups);
    }
    layout::assemble(project, id, &pages, &preview)
}

enum DigitKey {
    Direct(u32),
    Named(String),
}

#[derive(Clone, Copy)]
struct Texture {
    id: u32,
    width: u16,
    height: u16,
}

struct Builder<'a> {
    colors: &'a [u32],
    codec: Codec,
    wide_groups: bool,
    weights: Option<crate::profiles::Weights>,
    format: Format,
    layout: Layout,
    aod: bool,
    images: Images<'a>,
    lists: HashMap<Vec<String>, Texture>,
    app: Rc<HashMap<String, u32>>,
    digits: HashMap<String, Option<u32>>,
    attachments: Vec<(DigitKey, u32, String)>,
}

impl Builder<'_> {
    fn entry(&self, file: &str) -> Result<u32> {
        self.app
            .get(file)
            .copied()
            .with_context(|| format!("找不到入口 app/{file}，请核对路径和大小写"))
    }

    fn texture(&mut self, files: &[String], list: bool, fixed: bool) -> Result<Texture> {
        let kind = if list { LIST } else { IMAGE };
        let variable = files.iter().any(|p| p.contains("{color}"));
        ensure!(
            !variable || !self.colors.is_empty(),
            "包含 {{color}} 的图片需要 v:colors"
        );
        let encode = |pool: &mut Images, paths: &[String]| -> Result<Vec<u8>> {
            let codec = pool.codec(&paths[0], self.codec);
            if list {
                pool.list(paths, codec)
            } else {
                pool.image(&paths[0], codec, None)
            }
        };
        let paths = |c: u32| {
            files
                .iter()
                .map(|p| p.replace("{color}", &format!("{c:06x}")))
                .collect::<Vec<_>>()
        };
        let data = if variable {
            encode(&mut self.images, &paths(self.colors[0]))?
        } else {
            encode(&mut self.images, files)?
        };
        let size: [u8; 4] = data[4..8].try_into().unwrap();
        let id = self.layout.push(kind, data)?;
        if !fixed {
            for (i, &color) in self.colors.iter().enumerate().skip(1) {
                let alt = if variable {
                    let data = encode(&mut self.images, &paths(color))?;
                    ensure!(
                        data[4..8] == size,
                        "颜色 {color:06x} 的图片尺寸与首个配色不同"
                    );
                    Some(data)
                } else {
                    None
                };
                self.layout.variant(id, i, alt)?;
            }
        }
        Ok(Texture {
            id,
            width: u16::from_le_bytes([size[0], size[1]]),
            height: u16::from_le_bytes([size[2], size[3]]),
        })
    }

    fn list(&mut self, files: &[String]) -> Result<Texture> {
        if let Some(pair) = self.lists.get(files) {
            return Ok(*pair);
        }
        let pair = self.texture(files, true, false)?;
        self.lists.insert(files.to_vec(), pair);
        Ok(pair)
    }

    fn image(&mut self, file: &String) -> Result<u32> {
        Ok(self.texture(std::slice::from_ref(file), false, false)?.id)
    }

    fn emit(&mut self, w: &Widget) -> Result<()> {
        if let Kind::Attachment { file, target } = &w.kind {
            let image = self.image(file)?;
            self.attachments
                .push((DigitKey::Named(target.clone()), image, w.location.clone()));
            return Ok(());
        }
        let placement = self.place(w, true)?;
        let mut element = vec![0; 16];
        placement.write(&mut element);
        if let Kind::Group {
            style:
                GroupStyle::Options {
                    default: Some(name),
                    ..
                },
            children,
        } = &w.kind
        {
            // The initial choice belongs to the element. Preserve the menu
            // order and resolve names before any localization takes effect.
            let mut matches = children
                .iter()
                .enumerate()
                .filter(|(_, child)| child.name == *name);
            let (index, _) = matches
                .next()
                .with_context(|| format!("v:default={name:?} 未匹配任何候选项的 Name"))?;
            ensure!(
                matches.next().is_none(),
                "v:default={name:?} 匹配了多个候选项"
            );
            put32(&mut element, 8, index as u32);
        }
        self.layout.push(ELEMENT, element)?;
        Ok(())
    }

    fn place(&mut self, w: &Widget, top: bool) -> Result<Placement> {
        let (mut x, mut y) = (w.x, w.y);
        let target = match &w.kind {
            Kind::SystemText(text) => self.layout.push(WIDGET, text.encode(self.weights)?)?,
            Kind::Group { style, children } => self.group(w, top, style, children)?,
            Kind::Entry(_) if !top => bail!("app 入口应放在页面顶层"),
            Kind::Entry(entry) if self.aod && entry.ends_with(".riv") => {
                bail!("尚未确认息屏能播放 Rive 动画，请将 app/{entry} 放在正常页")
            }
            Kind::Entry(entry) => self.entry(entry)?,
            Kind::Attachment { .. } => bail!("_ref 应放在页面顶层"),
            Kind::Static { file, button } => {
                let image = self.image(file)?;
                if let Some(app) = button {
                    // Group dispatch honors the requested hit area even when
                    // an icon is smaller. It also works above a Lua layer.
                    let block = self.tap_group(w, app, image)?;
                    self.layout.push(ACTION, block)?
                } else {
                    image
                }
            }
            Kind::Digits {
                files,
                source,
                digits,
                decimals,
                suffix,
                align,
                spacing,
                blanking,
                trailing_zero,
                angle,
                origin,
            } => {
                let atlas = self.list(files)?;
                // The anchor uses the glyph cells, independent of editor Width
                // and Spacing, including for odd-width centered text.
                let unit = suffix
                    .as_ref()
                    .map(|f| self.texture(std::slice::from_ref(f), false, false))
                    .transpose()?;
                use super::project::NumberOrigin;
                let point_spacing = match origin {
                    NumberOrigin::LeftEdge => {
                        let cells = i32::from(atlas.width) * i32::from(*digits);
                        let span = cells + unit.map_or(0, |im| i32::from(im.width));
                        let advance = span * i32::from(*align) / 2;
                        x = i16::try_from(i32::from(x) + advance).context("对齐后的 X 坐标溢出")?;
                        None
                    }
                    NumberOrigin::Anchor { point_spacing } => Some(*point_spacing),
                };
                let mut data = property(20, source, 0x10, atlas.id);
                if self.format.extended() && source.interval == 0 {
                    put16(&mut data, 6, 1000);
                }
                data[2] = *digits | (*decimals << 4);
                data[3] |= [1, 2, 0][*align as usize]
                    | if *blanking { 0 } else { 4 }
                    | if *trailing_zero { 8 } else { 0 };
                if *decimals != 0 {
                    data[12] = point_spacing
                        .unwrap_or_else(|| self.images.point_spacing(&files[11]))
                        as u8;
                }
                data[13] = *spacing as u8;
                put16(&mut data, 14, *angle as u16);
                let widget = self.layout.push(WIDGET, data)?;
                if let Some(image) = unit {
                    self.attachments
                        .push((DigitKey::Direct(widget), image.id, w.location.clone()));
                }
                self.digits
                    .entry(w.name.to_lowercase())
                    .and_modify(|id| *id = None)
                    .or_insert(Some(widget));
                widget
            }
            Kind::Atlas {
                files,
                source,
                values,
                explicit_keys,
                rotation,
            } => {
                let atlas = self.list(files)?;
                let mut data = property(16, source, 0x20, atlas.id);
                if let Some(turn) = rotation {
                    (x, y) = turn.placement((x, y), (atlas.width, atlas.height))?;
                    put16(&mut data, 14, turn.degrees as u16);
                }
                if !self.format.extended() || *explicit_keys {
                    data[13] = if values.last() == Some(&i32::MAX) {
                        6
                    } else {
                        2
                    };
                    for v in values {
                        data.extend_from_slice(&v.to_le_bytes());
                    }
                }
                self.layout.push(WIDGET, data)?
            }
            Kind::Animation {
                files,
                repeat,
                delay,
            } => {
                ensure!(
                    !self.aod,
                    "参考工具为息屏动画生成空目标，拒绝输出无效的 AOD 动画"
                );
                let atlas = self.list(files)?;
                let mut data = vec![0; 12];
                put32(&mut data, 0, atlas.id);
                put16(&mut data, 6, *delay);
                put16(&mut data, 8, *repeat);
                self.layout.push(ANIM, data)?
            }
            Kind::Pointer {
                file,
                source,
                pivot,
                scale,
                start,
                sweep,
            } => {
                let image = self.image(file)?;
                let mut data = property(32, source, 0x30, image);
                data[28] = scale.write(&mut data[12..20])?;
                put16(&mut data, 20, pivot.0 as u16);
                put16(&mut data, 22, pivot.1 as u16);
                put16(&mut data, 24, *start as u16);
                put16(&mut data, 26, *sweep as u16);
                self.layout.push(WIDGET, data)?
            }
            Kind::Progress {
                source,
                foreground,
                background,
                scale,
                marker,
                origin,
                from,
                extent,
                radius,
                thickness,
                round,
                line,
            } => {
                let image = self.image(foreground).context("Foreground_ImageName")?;
                let mut data = property(40, source, if *line { 0x50 } else { 0x40 }, image);
                if let Some(name) = background {
                    put32(
                        &mut data,
                        12,
                        self.image(name).context("Background_ImageName")?,
                    );
                }
                data[16] = u8::from(*round);
                if let Some(marker) = marker {
                    data[16] |= 2;
                    data.resize(52, 0);
                    let file = match marker {
                        Marker::Arc { image, radius } => {
                            put16(&mut data, 44, *radius);
                            image
                        }
                        Marker::Line { image, offset } => {
                            put16(&mut data, 44, offset.0 as u16);
                            put16(&mut data, 46, offset.1 as u16);
                            image
                        }
                    };
                    put32(&mut data, 40, self.image(file).context("进度标记")?);
                }
                data[16] |= scale.write(&mut data[20..28])?;
                put16(&mut data, 28, origin.0 as u16);
                put16(&mut data, 30, origin.1 as u16);
                put16(&mut data, 32, *from as u16);
                put16(&mut data, 34, *extent as u16);
                put16(&mut data, 36, *radius);
                put16(&mut data, 38, *thickness);
                self.layout.push(WIDGET, data)?
            }
        };
        Ok(Placement { id: target, x, y })
    }
}

fn property(size: usize, source: &Binding, kind: u8, image: u32) -> Vec<u8> {
    let mut data = vec![0; size];
    data[..2].copy_from_slice(&source.code);
    data[3] = kind;
    data[4] = source.rule as u8;
    put16(&mut data, 6, source.interval);
    put32(&mut data, 8, image);
    data
}
