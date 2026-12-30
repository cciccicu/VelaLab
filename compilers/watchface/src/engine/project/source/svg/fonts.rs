//! Only fonts declared in the enclosing VWF are accessible to usvg.
//! Font keys are local to this page's active @font-face declarations.
use super::{Path, Scene, files, resolve};
use crate::raster_font;
use ab_glyph::{Font as _, FontRef};
use anyhow::{Result, anyhow, bail, ensure};
use indexmap::IndexMap;
use resvg::usvg::{Font, FontData, FontFamily, FontKey, FontResolver};
use std::path::PathBuf;
use std::sync::{
    OnceLock,
    atomic::{AtomicUsize, Ordering},
};

struct Face {
    // Resolve substitutions once per page. Report a missing font only if
    // this SVG actually asks for it, just like an ordinary VWF label.
    path: Result<String>,
    data: OnceLock<Option<FontData>>,
}

pub(in super::super) struct Fonts {
    dir: PathBuf,
    faces: IndexMap<String, Face>,
    bytes: AtomicUsize,
    error: OnceLock<anyhow::Error>,
}

impl Fonts {
    pub fn new(scene: &Scene<'_>, dir: &Path) -> Self {
        let faces = scene
            .sheet
            .fonts
            .keys()
            .map(|name| {
                let face = Face {
                    path: scene.font_path(name),
                    data: OnceLock::new(),
                };
                (name.clone(), face)
            })
            .collect();
        Self {
            dir: dir.to_owned(),
            faces,
            bytes: AtomicUsize::new(0),
            error: OnceLock::new(),
        }
    }

    // A resolver returning None normally just makes usvg skip a text run.
    // Surface the original failure with the enclosing document's location.
    pub fn check(&self) -> Result<()> {
        if let Some(error) = self.error.get() {
            bail!("SVG 文字: {error:#}");
        }
        Ok(())
    }

    fn keys(&self, font: &Font) -> impl Iterator<Item = FontKey> {
        font.families().iter().filter_map(|f| {
            let FontFamily::Named(name) = f else {
                return None;
            };
            self.faces.get_index_of(name).map(|i| FontKey(i as u64))
        })
    }

    fn read(&self, face: &Face) -> Result<FontData> {
        let path = face.path.as_ref().map_err(|e| anyhow!("{e:#}"))?;
        let font = raster_font::load(&resolve(&self.dir, path)?)?;
        let len = font.as_slice().len();
        ensure!(
            self.bytes.fetch_add(len, Ordering::Relaxed) + len <= files::MAX_FACE / 2,
            "单页 SVG 使用的字体文件总量超过 128 MiB"
        );
        Ok(FontData::new(font.into_vec(), 0))
    }
}

fn names(font: &Font) -> String {
    font.families()
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

impl FontResolver for Fonts {
    fn select_font(&self, font: &Font) -> Option<FontKey> {
        let key = self.keys(font).next();
        if key.is_none() {
            self.error.get_or_init(|| {
                anyhow!(
                    "找不到字体 {}，请指定 VWF 的 @font-face 名称或将文字转成路径",
                    names(font)
                )
            });
        }
        key
    }

    fn select_fallback(&self, c: char, font: &Font, used: &[FontKey]) -> Option<FontKey> {
        for key in self.keys(font).filter(|key| !used.contains(key)) {
            let data = self.load(key)?;
            if FontRef::try_from_slice(data.as_bytes()).ok()?.glyph_id(c).0 != 0 {
                return Some(key);
            }
        }
        self.error
            .get_or_init(|| anyhow!("字体 {} 缺少字符 {c:?}", names(font)));
        None
    }

    fn load(&self, key: FontKey) -> Option<FontData> {
        let index = key.0 as usize;
        let (family, face) = self.faces.get_index(index)?;
        face.data
            .get_or_init(|| match self.read(face) {
                Ok(data) => Some(data),
                Err(error) => {
                    self.error
                        .get_or_init(|| error.context(format!("字体 {family:?}")));
                    None
                }
            })
            .clone()
    }
}
