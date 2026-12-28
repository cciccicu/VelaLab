use super::{
    files,
    images::Codec,
    picture::Picture,
    project::{Page, subdirectory},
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

/// Explicit, project-relative resources in a Vela manifest. A file can
/// be declared more than once with different pixel encodings.
#[derive(Default)]
pub(super) struct Declared {
    pub images: HashMap<String, InputImage>,
    pub files: Vec<(String, PathBuf)>,
    pub editable: Option<bool>,
}

impl Declared {
    /// Manifest resources may include a file called resource.bin, which
    /// is also a valid artifact name. Check before replacing any such file.
    pub fn check_output(&self, dest: &Path) -> Result<()> {
        if !dest.try_exists()? {
            return Ok(());
        }
        let existing = dest.canonicalize()?;
        let filename = existing.file_name().context("输出路径缺少文件名")?;
        let files = self.files.iter().map(|(_, path)| path);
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

/// Keep one encoded copy per codec per page. Single-image definitions may still
/// be repeated. Only entire ordered lists share a runtime definition.
pub(super) struct Images<'a> {
    declared: Option<&'a Declared>,
    root: PathBuf,
    rendered: HashMap<String, Rc<Picture>>,
    cache: HashMap<(String, Codec), Rc<Frame>>,
    used: usize,
}

impl<'a> Images<'a> {
    pub fn new(dir: &Path) -> Result<Self> {
        let root = subdirectory(dir, "images")?.unwrap_or_else(|| dir.join("images"));
        Ok(Self::pool(root, None))
    }

    fn pool(root: PathBuf, declared: Option<&'a Declared>) -> Self {
        Self {
            root,
            rendered: HashMap::new(),
            declared,
            cache: HashMap::new(),
            used: 0,
        }
    }

    pub fn for_page(page: &Page, declared: Option<&'a Declared>) -> Result<Self> {
        let mut pool = if declared.is_some() {
            Self::pool(page.dir.clone(), declared)
        } else {
            Self::new(&page.dir)?
        };
        pool.rendered.extend(
            page.rendered
                .iter()
                .map(|(pic, name)| (name.clone(), Rc::clone(pic))),
        );
        Ok(pool)
    }

    pub fn codec(&self, name: &str, default: Codec) -> Codec {
        self.declared
            .and_then(|d| d.images.get(name))
            .map_or(default, |im| im.codec)
    }

    fn load(&mut self, file: &str, codec: Codec) -> Result<Rc<Frame>> {
        let key = (file.to_owned(), codec);
        if let Some(frame) = self.cache.get(&key) {
            return Ok(Rc::clone(frame));
        }
        let img = self.picture(file)?;
        let frame = Rc::new(Frame {
            size: (img.width, img.height),
            palette: codec.exact_palette(&img),
            data: codec
                .encode(&img)
                .with_context(|| format!("编码图片 {file:?}"))?,
        });
        self.used += frame.data.len() + frame.palette.as_ref().map_or(0, Vec::len);
        ensure!(self.used <= files::MAX_FACE, "图片资源总量超过限制");
        self.cache.insert(key, Rc::clone(&frame));
        Ok(frame)
    }

    // A generated dot sits inside a full digit cell. Pull its neighbours
    // into the empty columns, retaining a pixel of air on each side.
    // A hand-drawn atlas already includes its author's spacing.
    pub fn point_spacing(&self, file: &str) -> i8 {
        let base = file.split('@').next().unwrap_or(file);
        let Some(pic) = self.rendered.get(base) else {
            return 0;
        };
        let width = usize::from(pic.width);
        let margin = pic
            .rgba
            .chunks_exact(4)
            .enumerate()
            .filter(|(_, p)| p[3] != 0)
            .map(|(i, _)| (i % width).min(width - 1 - i % width))
            .min()
            .unwrap_or(0);
        -(margin.saturating_sub(1).min(i8::MAX as usize) as i8)
    }

    pub fn picture(&self, name: &str) -> Result<Picture> {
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
        if name.starts_with(':') {
            let (base, tint) = name
                .split_once('@')
                .map_or((name, None), |(id, rgb)| (id, Some(rgb)));
            let mut pic = self
                .rendered
                .get(base)
                .context("缺少生成的图片")?
                .as_ref()
                .clone();
            if let Some(color) = tint {
                let rgba = super::raster_font::rgba(color).context("着色需要定义 v:colors")?;
                for p in pic.rgba.chunks_exact_mut(4).filter(|p| p[3] != 0) {
                    p[..3].copy_from_slice(&rgba[..3]);
                }
            }
            return Ok(pic);
        }
        ensure!(self.declared.is_none(), "未声明的图片 {name:?}");
        Picture::load(&resolve(&self.root, name)?)
    }

    pub fn image(
        &mut self,
        file: &str,
        codec: Codec,
        expected: Option<&[(u16, u16)]>,
    ) -> Result<Vec<u8>> {
        let frame = self.load(file, codec)?;
        if let Some(sizes) = expected {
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
        }
        codec.choose(std::iter::once(frame.candidates()), frame.size, false)
    }

    pub fn list(&mut self, names: &[String], codec: Codec) -> Result<Vec<u8>> {
        let mut frames = Vec::with_capacity(names.len());
        let mut size = None;
        for (index, name) in names.iter().enumerate() {
            let frame = self
                .load(name, codec)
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
    version: Option<u32>,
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
                    _ => bail!(
                        "v:lua-images={value:?} 无效，v9-i8 或 v9-argb8888 可追加 -rle 或 -lz4"
                    ),
                };
                selection.check_v9(codec)?;
                (format, Container::V9(codec))
            }
            Some(other) => {
                bail!("v:lua-images={other:?} 无效，请使用 native、i8、i8-rle 或 v9 系列")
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

    pub fn name(self, mut file: String) -> String {
        if let Some(options) = self.convert
            && Path::new(&file)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("png"))
        {
            file.truncate(file.len() - "png".len());
            file.push_str(options.suffix());
        }
        file
    }

    pub fn files(self, dir: &Path) -> Result<Vec<(String, PathBuf)>> {
        let root = subdirectory(dir, "app")?
            .with_context(|| format!("缺少 Lua 目录 {}", dir.join("app").display()))?;
        let mut result = vec![];
        visit(&root, "", &mut result, 0, self)?;
        Ok(result)
    }

    /// The installer extracts all pages under one directory. A local
    /// AOD/app must never shadow a day file. Some installers also overwrite
    /// only the beginning of a file when updating an existing installation.
    pub fn prefix(self, root: &Path, local_aod: bool) -> Result<String> {
        match (self.version, local_aod) {
            (Some(v), false) => Ok(format!("v{v}/")),
            (Some(v), true) => Ok(format!("a{v}/")),
            (None, false) => Ok(String::new()),
            (None, true) => {
                if let Some(main) = subdirectory(root, "app")? {
                    ensure!(
                        subdirectory(&main, "_aod")?.is_none(),
                        "使用独立 AOD/app 时，请保留 app/_aod 目录名或指定 v:version"
                    );
                }
                Ok("_aod/".into())
            }
        }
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
            && is("png")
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
                        "Lua 资源 {name:?} 为 {actual} 位原生色深，DeviceType={} 需要 {expected} 位，请重新转换或用 PNG/I8",
                        profile.device_type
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

fn visit(
    dir: &Path,
    prefix: &str,
    output: &mut Vec<(String, PathBuf)>,
    depth: u8,
    images: AppAssets,
) -> Result<()> {
    ensure!(depth <= 32, "app 子目录层级超过 32");
    // Windows releases put a directory's own files before its child folders.
    // Recurse in a stable order, including when creation order differs on Unix.
    let mut items = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for entry in fs::read_dir(dir).with_context(|| format!("枚举 {} 失败", dir.display()))? {
        let entry = entry?;
        let filename = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("app 内文件名不是 UTF-8"))?;
        let name = format!("{prefix}{filename}");
        files::relative_name(&name)?;
        ensure!(
            name.len() <= 255,
            "app 路径 {name:?} 超过 255 个 UTF-8 字节"
        );
        let kind = entry.file_type()?;
        ensure!(
            kind.is_file() || kind.is_dir(),
            "app 资源 {name:?} 不能是链接或特殊文件"
        );
        let name = if kind.is_file() {
            format!("{prefix}{}", images.name(filename))
        } else {
            name
        };
        files::relative_name(&name)?;
        items.push((kind.is_dir(), name, entry.path()));
        ensure!(items.len() <= 16384, "app 目录条目过多");
    }
    items.sort_by_cached_key(|(dir, name, _)| (*dir, name.to_lowercase()));
    for (folder, name, path) in items {
        ensure!(
            seen.insert(name.to_lowercase()),
            "app 路径存在大小写冲突或转换后重名：{name}"
        );
        if folder {
            visit(&path, &format!("{name}/"), output, depth + 1, images)?;
        } else {
            let limit = usize::from(u16::MAX);
            ensure!(
                output.len() < limit,
                "app 文件数超过 {limit}，资源编号将重复"
            );
            output.push((name, path));
        }
    }
    Ok(())
}
