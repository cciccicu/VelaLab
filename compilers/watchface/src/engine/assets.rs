use super::{
    files,
    images::Codec,
    model::{ImageRef, Page, Shade},
    picture::{self, Picture},
};
use crate::{lvgl, profiles::Selection};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

struct Frame {
    size: (u16, u16),
    data: Vec<u8>,
    palette: Option<Vec<u8>>,
}

impl Frame {
    fn candidates(&self) -> (&[u8], Option<&[u8]>) {
        (&self.data, self.palette.as_deref())
    }
}

/// Paths and image encodings resolved by the frontend. Pixel decoding
/// and script payload reads stay lazy until their page is encoded.
#[derive(Default)]
pub(super) struct Inputs {
    pub images: HashMap<ImageRef, InputImage>,
    pub files: Vec<PathBuf>,
    pub directories: Vec<PathBuf>,
}

impl Inputs {
    pub fn check_output(&self, dest: &Path) -> Result<()> {
        // A new file in a recursively included directory becomes input on the next build.
        if !self.directories.is_empty() {
            let mut parent = std::path::absolute(files::parent(dest))?;
            while !parent.try_exists()? {
                ensure!(parent.pop(), "找不到输出目录的上级目录");
            }
            let parent = parent.canonicalize()?;
            for dir in &self.directories {
                ensure!(
                    !parent.starts_with(dir.canonicalize()?),
                    "输出文件不能写入递归打包的资源目录 {}",
                    dir.display()
                );
            }
        }
        if !dest.try_exists()? {
            return Ok(());
        }
        let existing = dest.canonicalize()?;
        let filename = existing.file_name().context("输出路径缺少文件名")?;
        let files = self.files.iter();
        for path in files.chain(self.images.values().map(|img| &img.path)) {
            if path
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case(filename))
            {
                ensure!(
                    path.canonicalize()? != existing,
                    "拒绝覆盖工程输入 {}",
                    path.display()
                );
            }
        }
        Ok(())
    }
}

pub(super) struct InputImage {
    pub path: PathBuf,
    pub codec: Codec,
    pub tint: Option<u32>,
}

/// A one-pixel brush is expanded before encoding. Its use as a regular
/// icon (or on a second track of another size) must not reuse that frame.
#[derive(PartialEq, Eq, Hash)]
struct FrameKey {
    file: ImageRef,
    codec: Codec,
    canvas: Option<(u16, u16)>,
}

impl Page {
    /// Even a percentage-centered image needs only its size at layout time.
    /// Decode its pixels later, when the image is actually encoded.
    pub fn dimensions(&self, file: &ImageRef, declared: Option<&Inputs>) -> Result<(u16, u16)> {
        // Every palette entry uses the same geometry. A generated sprite
        // can be measured without cloning or indexing the rest of the page.
        let sample = self.theme.colors.first().map(|c| file.color(*c));
        let name = sample.as_ref().unwrap_or(file);
        let path = if let Some(input) = declared.and_then(|d| d.images.get(name)) {
            input.path.clone()
        } else {
            match name {
                ImageRef::Turned(image, turn) => {
                    return Ok(turn.size(self.dimensions(image, declared)?));
                }
                ImageRef::File(path) => resolve(&self.image_root, path)?,
                ImageRef::Generated(id, _) => {
                    let pic = self.rendered.get_index(*id).context("缺少生成的图片")?;
                    return Ok((pic.width, pic.height));
                }
                ImageRef::Swatches(_) => bail!("找不到对应配色的图片"),
                ImageRef::Named { .. } => bail!("未声明的图片 {name:?}"),
            }
        };
        Picture::dimensions(&path).with_context(|| format!("读取图片尺寸 {}", path.display()))
    }
}

/// Cache encoded frames per page. The writer decides which complete
/// image and atlas definitions can be referenced more than once.
pub(super) struct Images<'a> {
    declared: Option<&'a Inputs>,
    page: &'a Page,
    cache: HashMap<FrameKey, Rc<Frame>>,
    used: usize,
}

impl<'a> Images<'a> {
    pub fn for_page(page: &'a Page, declared: Option<&'a Inputs>) -> Self {
        Self {
            page,
            declared,
            cache: HashMap::new(),
            used: 0,
        }
    }

    /// Firmware applies one tint to the entire atlas. Hidden states and
    /// missing readings can share that flag only if they have no visible ink.
    pub fn accepts_tint(&self, file: &ImageRef) -> bool {
        match file {
            ImageRef::Turned(inner, _) => self.accepts_tint(inner),
            ImageRef::Generated(_, Shade::Palette) => true,
            ImageRef::Generated(id, Shade::Original | Shade::TrueColor) => self
                .page
                .rendered
                .get_index(*id)
                .is_some_and(|pic| pic.rgba.chunks_exact(4).all(|px| px[3] == 0)),
            _ => false,
        }
    }

    pub fn codec(&self, name: &ImageRef, default: Codec) -> Codec {
        self.declared
            .and_then(|d| d.images.get(name))
            .map_or(default, |im| im.codec)
    }

    fn load(
        &mut self,
        file: &ImageRef,
        codec: Codec,
        canvas: Option<(u16, u16)>,
    ) -> Result<Rc<Frame>> {
        let key = FrameKey {
            file: file.to_owned(),
            codec,
            canvas,
        };
        if let Some(frame) = self.cache.get(&key) {
            return Ok(Rc::clone(frame));
        }
        let mut img = self.picture(file)?;
        if let Some((w, h)) = canvas
            && (img.width, img.height) == (1, 1)
        {
            // LVGL clips against the bitmap extent. It does not tile
            // a single pixel across a line or around an arc.
            img.rgba = img.rgba.repeat(files::pixels(w.into(), h.into())?);
            img.width = w;
            img.height = h;
        }
        let frame = Rc::new(Frame {
            size: (img.width, img.height),
            palette: codec.exact_palette(&img, file.truecolor_tile())?,
            data: codec
                .encode(&img)
                .with_context(|| format!("编码图片 {file:?}"))?,
        });
        self.used += frame.data.len() + frame.palette.as_ref().map_or(0, Vec::len);
        ensure!(self.used <= files::MAX_FACE, "图片资源总量超过限制");
        self.cache.insert(key, Rc::clone(&frame));
        Ok(frame)
    }

    pub fn picture(&self, name: &ImageRef) -> Result<Picture> {
        if let Some(input) = self.declared.and_then(|d| d.images.get(name)) {
            let mut image = Picture::load(&input.path)?;
            if let Some(color) = input.tint {
                let [_, r, g, b] = color.to_be_bytes();
                for px in image.rgba.chunks_exact_mut(4) {
                    for (v, m) in px.iter_mut().zip([r, g, b]) {
                        *v = ((u16::from(*v) * u16::from(m) + 127) / 255) as u8;
                    }
                }
            }
            return Ok(image);
        }
        match name {
            ImageRef::Turned(image, turn) => Ok(turn.pixels(self.picture(image)?)),
            ImageRef::Generated(id, shade) => {
                let mut pic = self
                    .page
                    .rendered
                    .get_index(*id)
                    .context("缺少生成的图片")?
                    .clone();
                match shade {
                    Shade::Original | Shade::TrueColor => {}
                    Shade::Palette => bail!("着色需要定义配色"),
                    Shade::Rgb(color) => {
                        let rgb = color.to_be_bytes();
                        for px in pic.rgba.chunks_exact_mut(4).filter(|p| p[3] != 0) {
                            px[..3].copy_from_slice(&rgb[1..]);
                        }
                    }
                }
                Ok(pic)
            }
            ImageRef::File(path) => Picture::load(&resolve(&self.page.image_root, path)?),
            ImageRef::Swatches(_) => bail!("找不到对应配色的图片"),
            ImageRef::Named { .. } => bail!("未声明的图片 {name:?}"),
        }
    }

    pub fn image(
        &mut self,
        file: &ImageRef,
        codec: Codec,
        canvas: Option<(u16, u16)>,
    ) -> Result<Vec<u8>> {
        let frame = self.load(file, codec, canvas)?;
        codec.choose(std::iter::once(frame.candidates()), frame.size, false)
    }
    pub fn cover(
        &mut self,
        file: &ImageRef,
        codec: Codec,
        sizes: &[(u16, u16)],
    ) -> Result<Vec<u8>> {
        let frame = self.load(file, codec, None)?;
        ensure!(
            sizes.contains(&frame.size),
            "预览图 {file:?} 为 {}×{}，设备要求 {}",
            frame.size.0,
            frame.size.1,
            sizes
                .iter()
                .map(|(w, h)| format!("{w}×{h}"))
                .collect::<Vec<_>>()
                .join(" 或 ")
        );
        codec.choose(std::iter::once(frame.candidates()), frame.size, false)
    }

    pub fn list(&mut self, names: &[ImageRef], codec: Codec) -> Result<Vec<u8>> {
        let mut frames = Vec::with_capacity(names.len());
        let mut size = None;
        for (index, name) in names.iter().enumerate() {
            let frame = self
                .load(name, codec, None)
                .with_context(|| format!("BitmapList 第 {} 帧 {name:?}", index + 1))?;
            let (w, h) = *size.get_or_insert(frame.size);
            ensure!(
                frame.size == (w, h),
                "BitmapList 第 {} 帧 {name:?} 为 {}×{}，首帧为 {w}×{h}",
                index + 1,
                frame.size.0,
                frame.size.1
            );
            frames.push(frame);
        }
        let size = size.context("BitmapList 为空")?;
        codec.choose(frames.iter().map(|f| f.candidates()), size, true)
    }
}

pub(super) fn resolve(root: &Path, name: &str) -> Result<PathBuf> {
    resolve_optional(root, name)?.with_context(|| format!("缺少资源 {}", root.join(name).display()))
}

pub(super) fn resolve_optional(root: &Path, name: &str) -> Result<Option<PathBuf>> {
    let mut path = root.to_owned();
    for part in name.split('/') {
        let exact = path.join(part);
        if matches!(exact.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
            // Match the case-insensitive Windows convention on Linux as long
            // as the reference has a single interpretation.
            let mut found = None;
            let entries = match fs::read_dir(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                result => result.with_context(|| format!("读取资源目录 {}", path.display()))?,
            };
            for entry in entries {
                let entry = entry?;
                if entry.file_name().eq_ignore_ascii_case(part) {
                    ensure!(found.is_none(), "{name:?} 存在多个大小写匹配项");
                    found = Some(entry.path());
                }
            }
            let Some(found) = found else { return Ok(None) };
            path = found;
        } else {
            path = exact;
        }
        let kind = path.symlink_metadata()?.file_type();
        ensure!(
            kind.is_file() || kind.is_dir(),
            "拒绝读取链接或特殊文件 {}",
            path.display()
        );
    }
    Ok(Some(path))
}

/// Opt-in, in-memory conversion. The script references the final .bin or
/// .rle path. Its contents and all unrelated files are always preserved.
#[derive(Clone, Copy)]
pub(super) struct AppAssets {
    selection: Selection,
    pub(super) version: Option<u32>,
    convert: Option<lvgl::Options>,
}

impl AppAssets {
    pub fn parse(arg: Option<&str>, selection: Selection, version: Option<u32>) -> Result<Self> {
        use lvgl::{Compression, Container, Format};
        let (format, container) = match arg {
            None => {
                return Ok(Self {
                    selection,
                    version,
                    convert: None,
                });
            }
            Some("native") => (selection.profile.native_alpha()?, Container::V8),
            Some("i8") => (Format::I8, Container::V8),
            Some("i8-rle") => (Format::I8, Container::V8Rle),
            Some(value) if value.starts_with("v9-") => {
                let v = &value[3..];
                let (kind, codec) = if let Some(f) = v.strip_suffix("-rle") {
                    (f, Compression::Rle)
                } else if let Some(f) = v.strip_suffix("-lz4") {
                    (f, Compression::Lz4)
                } else {
                    (v, Compression::None)
                };
                let format = match kind {
                    "i8" => Format::I8,
                    "argb8888" => Format::Argb8888,
                    _ => {
                        bail!("lua-images={value:?} 无效，v9-i8 或 v9-argb8888 可追加 -rle 或 -lz4")
                    }
                };
                selection.check_v9(codec)?;
                (format, Container::V9(codec))
            }
            Some(other) => {
                bail!("lua-images={other:?} 无效，请使用 native、i8、i8-rle 或 v9 系列")
            }
        };
        Ok(Self {
            selection,
            version,
            convert: Some(lvgl::Options {
                format,
                container,
                helper_palette: false,
            }),
        })
    }

    pub fn name(self, file: String) -> String {
        if let Some(options) = self.convert
            && picture::is_image_path(Path::new(&file))
        {
            return Path::new(&file)
                .with_extension(options.suffix())
                .to_string_lossy()
                .into_owned();
        }
        file
    }

    pub fn block(self, path: &Path, name: &str) -> Result<Vec<u8>> {
        ensure!(
            name.len() <= 255,
            "app 安装路径 {name:?} 超过 255 个 UTF-8 字节"
        );
        let is = |ext: &str| {
            path.extension()
                .is_some_and(|s| s.eq_ignore_ascii_case(ext))
        };
        let data = if let Some(options) = self.convert
            && picture::is_image_path(path)
        {
            options.encode(path)?
        } else {
            let bytes = files::read(path, 0x00ff_ffff)?;
            // A .bin can also be arbitrary user data. Check only complete
            // images we can positively identify, without renaming them.
            if (is("bin") || is("rle"))
                && matches!(bytes.first(), Some(4 | 5 | 0x19))
                && let Ok(info) = lvgl::info(&bytes)
            {
                let profile = self.selection.profile;
                if info.version == 9 {
                    self.selection.check_v9(info.compression)?;
                }
                if let Some(actual) = info.format.native_depth()
                    && let Some(expected) = profile
                        .lua_native_alpha
                        .and_then(lvgl::Format::native_depth)
                {
                    ensure!(
                        actual == expected,
                        "Lua 资源 {name:?} 为 {actual} 位原生色深，当前目标需要 {expected} 位，请重新转换或用 PNG/I8"
                    );
                }
            }
            bytes
        };
        ensure!(
            data.len() <= 0x00ff_ffff,
            "Lua 资源 {name:?} 超过 24 位长度上限"
        );
        let mut block = vec![0; 20];
        block[..3].copy_from_slice(&(data.len() as u32).to_le_bytes()[..3]);
        block[3] = name.len().try_into()?;
        block.extend_from_slice(name.as_bytes());
        block.extend_from_slice(&data);
        Ok(block)
    }
}
