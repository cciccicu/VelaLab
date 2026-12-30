use super::{
    assets::Images,
    images::Codec,
    layout::{self, ACTION, ANIM, APP, ELEMENT, IMAGE, LIST, Layout, WIDGET, put16, put32},
    model::{
        AppEntry, Binding, Format, FrameMap, GroupStyle, ImageMode, ImageRef, Kind, MissingFrame,
        Project, RenderSettings, Scripts, Version, Widget,
    },
};
use anyhow::{Context, Result, bail, ensure};
use std::{collections::HashMap, rc::Rc};

mod digits;
mod groups;
mod progress;
mod text;
use groups::Placement;

pub(super) fn build(project: &Project, id: &str, settings: RenderSettings) -> Result<Vec<u8>> {
    let RenderSettings { version, weights } = settings;
    let mut pages: Vec<Layout> = vec![];
    let mut preview = vec![];
    let mut used = 0;
    let mut apps = Vec::<Rc<HashMap<String, u32>>>::new();
    let codec = match project.format.images() {
        ImageMode::DeviceDefault => Codec::standard(project.profile.default_encoding),
        ImageMode::Adaptive => Codec::adaptive(project.profile.default_encoding),
        mode => Codec::new(project.profile.encoding(mode)),
    };
    for (i, page) in project.pages.iter().enumerate() {
        let colors = &page.theme.colors;
        let recolor = project.profile.global_recolor() && !colors.is_empty();
        let variants = project.format.extended() && !recolor && !colors.is_empty();
        let mut layout = if project.format.extended() {
            Layout::indexed(pages.last(), variants)
        } else if i == 0 {
            Layout::default()
        } else {
            pages[i - 1].next_page()
        };
        let aod = page.theme.aod;
        let app = match &page.scripts {
            Scripts::None => Rc::default(),
            Scripts::Shared { owner } => {
                layout.shared_app = Some(*owner);
                Rc::clone(&apps[*owner])
            }
            Scripts::Files { encoding, files } => {
                let mut table = HashMap::new();
                for entry in files {
                    let block =
                        encoding
                            .block(&entry.path, &entry.installed)
                            .with_context(|| {
                                format!(
                                    "编译 app 资源 {} 为 app/{}",
                                    entry.path.display(),
                                    entry.installed
                                )
                            })?;
                    table.insert(entry.key.clone(), layout.push(APP, block)?);
                }
                Rc::new(table)
            }
        };
        apps.push(Rc::clone(&app));
        let images = Images::for_page(page, Some(&project.inputs));
        let mut builder = Builder {
            version,
            fixed_slot_stride: project.profile.fixed_slot_stride(),
            weights,
            codec,
            format: project.format,
            colors,
            recolor,
            layout,
            aod,
            images,
            textures: HashMap::new(),
            app,
            units: 0,
        };
        if let Some(cover) = &page.preview {
            let data = builder
                .images
                .cover(
                    cover,
                    builder.images.codec(cover, builder.codec),
                    project.profile.preview_sizes,
                )
                .with_context(|| format!("{} 预览图", page.location))?;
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
        if variants {
            // On p67 and q66 the firmware also applies the selected slot
            // (n << 19) to a literal black page background. It becomes
            // #080000 or #100000. Use one tiny image for all slots.
            let bg = builder.layout.push(IMAGE, codec.black_background()?)?;
            for slot in 1..colors.len() {
                builder.layout.variant(bg, slot, None)?;
            }
            builder.layout.background = Some(bg);
        }
        if recolor && !aod {
            ensure!(
                builder
                    .textures
                    .values()
                    .flat_map(HashMap::keys)
                    .flatten()
                    .any(ImageRef::varies),
                "{} 全局配色 colors 需要至少一个使用 palette 的主屏图形或本地字体",
                page.location
            );
        }
        // Only the standard format counts a unit as a separate element.
        // Its empty slots follow all visible elements, even for nested runs.
        if !project.format.extended() {
            for _ in 0..builder.units {
                builder.layout.push(ELEMENT, vec![0; 16])?;
            }
        }
        used += builder.layout.bytes();
        ensure!(
            used + preview.len() <= super::files::MAX_FACE,
            "表盘总大小超出限制"
        );
        pages.push(builder.layout);
    }
    if project.format.extended() {
        return super::themes::indexed(project, id, pages, version);
    }
    layout::assemble(project, id, &pages, &preview)
}

#[derive(Clone, Copy)]
struct Texture {
    id: u32,
    width: u16,
    height: u16,
}

struct Builder<'a> {
    colors: &'a [u32],
    recolor: bool,
    codec: Codec,
    version: Version,
    fixed_slot_stride: bool,
    weights: Option<crate::profiles::Weights>,
    format: Format,
    layout: Layout,
    aod: bool,
    images: Images<'a>,
    textures: HashMap<TextureRole, HashMap<Vec<ImageRef>, Texture>>,
    app: Rc<HashMap<String, u32>>,
    units: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum TextureRole {
    Image,
    List,
    Fixed,
    Brush((u16, u16)),
}

impl Builder<'_> {
    fn entry(&self, file: &str) -> Result<u32> {
        self.app
            .get(file)
            .copied()
            .with_context(|| format!("找不到入口 {file}，请核对路径和大小写"))
    }

    fn texture(&mut self, files: &[ImageRef], role: TextureRole) -> Result<Texture> {
        // Indexed directories can reference the same image repeatedly.
        // Cache *within* a page: colors, editor thumbnails and brush
        // canvases have different definitions even with the same input.
        // Standard single-image rows keep their positional IDs.
        let reusable = self.format.extended() || role == TextureRole::List;
        if reusable
            && let Some(&texture) = self
                .textures
                .get(&role)
                .and_then(|by_file| by_file.get(files))
        {
            return Ok(texture);
        }
        let kind = if role == TextureRole::List {
            LIST
        } else {
            IMAGE
        };
        let variable = files.iter().any(ImageRef::varies);
        ensure!(
            !variable || !self.colors.is_empty(),
            "使用 {{color}} 或 palette 需要指定配色 colors"
        );
        let tint = variable && self.recolor;
        if tint {
            ensure!(!self.aod, "全局配色暂不支持息屏换色，请指定固定颜色");
            ensure!(
                role != TextureRole::Fixed && files.iter().all(|f| self.images.accepts_tint(f)),
                "全局配色仅支持 palette 单色图形和本地字体，不能用 {{color}} 替换图片"
            );
        }
        let encode = |pool: &mut Images, paths: &[ImageRef]| -> Result<Vec<u8>> {
            let codec = if tint {
                Codec::recolor()
            } else {
                pool.codec(&paths[0], self.codec)
            };
            match role {
                TextureRole::List => pool.list(paths, codec),
                TextureRole::Brush((w, h)) if w > 0 && h > 0 => {
                    pool.image(&paths[0], codec, Some((w, h)))
                }
                _ => pool.image(&paths[0], codec, None),
            }
        };
        let paths = |c: u32| files.iter().map(|p| p.color(c)).collect::<Vec<_>>();
        let data = if variable {
            encode(&mut self.images, &paths(self.colors[0]))?
        } else {
            encode(&mut self.images, files)?
        };
        let size: [u8; 4] = data[4..8].try_into().unwrap();
        let id = self.layout.push(kind, data)?;
        if !self.recolor && role != TextureRole::Fixed {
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
        let texture = Texture {
            id,
            width: u16::from_le_bytes([size[0], size[1]]),
            height: u16::from_le_bytes([size[2], size[3]]),
        };
        if reusable {
            self.textures
                .entry(role)
                .or_default()
                .insert(files.to_vec(), texture);
        }
        Ok(texture)
    }

    fn list(&mut self, files: &[ImageRef]) -> Result<Texture> {
        self.texture(files, TextureRole::List)
    }

    fn image(&mut self, file: &ImageRef) -> Result<u32> {
        Ok(self
            .texture(std::slice::from_ref(file), TextureRole::Image)?
            .id)
    }

    fn emit(&mut self, w: &Widget) -> Result<()> {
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
                .with_context(|| format!("default={name:?} 未匹配任何候选项名称"))?;
            ensure!(
                matches.next().is_none(),
                "default={name:?} 匹配了多个候选项"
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
            Kind::Entry(AppEntry::Rive(entry)) if self.aod => {
                bail!("尚未确认息屏能播放 Rive 动画，请将 {entry} 放在正常页")
            }
            Kind::Entry(entry) => self.entry(entry.key())?,
            Kind::Static { file, button } => {
                let image = self.texture(std::slice::from_ref(file), TextureRole::Image)?;
                if let Some(app) = button {
                    // Group dispatch honors the requested hit area even when
                    // an icon is smaller. It also works above a Lua layer.
                    let (x, y) = file.button_origin(w.size, (image.width, image.height))?;
                    let block = self.tap_group(w, app, Placement { id: image.id, x, y })?;
                    self.layout.push(ACTION, block)?
                } else {
                    image.id
                }
            }
            Kind::Digits(run) => {
                let (at, record) = self.digit_run(w, run)?;
                x = at;
                record
            }
            Kind::Atlas {
                files,
                source,
                mapping,
                rotation,
            } => {
                let atlas = self.list(files)?;
                let mut data = property(16, source, 0x20, atlas.id);
                if let Some(turn) = rotation {
                    (x, y) = turn.placement((x, y), (atlas.width, atlas.height))?;
                    put16(&mut data, 14, turn.degrees as u16);
                }
                match mapping {
                    FrameMap::Ordinal if self.format.extended() => (),
                    FrameMap::Ordinal => {
                        data[13] = 2;
                        for index in 0..files.len() as i32 {
                            data.extend_from_slice(&index.to_le_bytes());
                        }
                    }
                    FrameMap::Thresholds { starts, missing } => {
                        let has_missing = *missing != MissingFrame::None;
                        // An ordinal list clamps high readings to its last
                        // physical frame, even when that frame means missing.
                        let covered = !has_missing
                            || crate::sources::last_index(source.code)
                                .is_some_and(|last| usize::from(last) < starts.len());
                        let ordinal = self.format.extended()
                            && covered
                            && starts.iter().map(|s| s.key()).eq(0..starts.len() as i32);
                        data[13] = if has_missing { 4 } else { 0 };
                        if !ordinal {
                            data[13] |= 2;
                            for start in starts {
                                data.extend_from_slice(&start.key().to_le_bytes());
                            }
                            if has_missing {
                                data.extend_from_slice(&i32::MAX.to_le_bytes());
                            }
                        }
                    }
                }
                self.layout.push(WIDGET, data)?
            }
            Kind::Animation(animation) => {
                ensure!(
                    !self.aod,
                    "息屏不能保证帧动画按间隔播放，请使用静态图片或由 minute 驱动的图集"
                );
                let data = if self.version == Version::V903 {
                    let mut record = vec![0; 8 + 8 * animation.clips.len()];
                    record[0] = animation.clips.len().try_into()?;
                    record[1] = 1;
                    put16(&mut record, 2, animation.delay);
                    put32(&mut record, 4, u32::from(animation.repeat));
                    let mut size = None;
                    for (i, clip) in animation.clips.iter().enumerate() {
                        let atlas = self
                            .list(&clip.files)
                            .with_context(|| format!("动画第 {} 段", i + 1))?;
                        let dims = (atlas.width, atlas.height);
                        ensure!(
                            size.get_or_insert(dims) == &dims,
                            "动画第 {} 段尺寸应与第一段相同",
                            i + 1
                        );
                        put32(&mut record, 8 + 8 * i, atlas.id);
                        record[12 + 8 * i] = clip.pause_frame.unwrap_or(0);
                    }
                    record
                } else {
                    let atlas = self.list(&animation.clips[0].files)?;
                    let mut record = vec![0; 12];
                    put32(&mut record, 0, atlas.id);
                    put16(&mut record, 6, animation.delay);
                    put16(&mut record, 8, animation.repeat);
                    record
                };
                self.layout.push(ANIM, data)?
            }
            Kind::Pointer(hand) => {
                let image = self.image(&hand.file)?;
                let mut data = property(32, &hand.source, 0x30, image);
                data[28] = hand.scale.write(&mut data[12..20])?;
                put16(&mut data, 20, hand.pivot.0 as u16);
                put16(&mut data, 22, hand.pivot.1 as u16);
                put16(&mut data, 24, hand.start_tenths as u16);
                put16(&mut data, 26, hand.sweep_tenths as u16);
                self.layout.push(WIDGET, data)?
            }
            Kind::Progress(progress) => self.progress(progress, w.size)?,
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
