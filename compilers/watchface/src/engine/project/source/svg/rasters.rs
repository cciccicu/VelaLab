//! SVG <image> uses the same bounded decoders and portable paths as VWF.
//! Resolve before handing the document to usvg: a resolver failure there
//! would silently erase part of the drawing and lose the original location.
use super::{Node, Path, SVG, files, href, position, resolve, usvg};
use crate::picture::{Picture, is_image_path, png_bytes};
use anyhow::{Context, Result, ensure};
use data_url::{DataUrl, DataUrlError};
use std::{collections::HashMap, sync::Arc};

type Png = Arc<Vec<u8>>;

#[derive(Default)]
struct Images {
    local: HashMap<String, Png>,
    embedded: HashMap<Vec<u8>, Png>,
    decoded: usize,
}

impl Images {
    // Normalizing to 8-bit RGBA PNG also handles palette transparency,
    // 16-bit PNG rounding and BMP identically to an ordinary VWF image.
    fn encode(&mut self, image: Picture) -> Result<Png> {
        self.decoded += image.rgba.len();
        ensure!(
            self.decoded <= files::MAX_FACE / 2,
            "单个 SVG 的位图解码后合计超过 128 MiB"
        );
        Ok(Arc::new(png_bytes(image.width, image.height, &image.rgba)?))
    }

    fn add(&mut self, n: Node<'_>, dir: &Path) -> Result<()> {
        let key = href(n).filter(|s| !s.is_empty()).context("缺少 href")?;
        match DataUrl::process(key) {
            Ok(url) => {
                let (data, fragment) = url.decode_to_vec().context("图片 data URL 编码无效")?;
                ensure!(fragment.is_none(), "图片 data URL 不支持片段");
                let mime = url.mime_type();
                ensure!(
                    (mime.matches("image", "png") && data.starts_with(b"\x89PNG\r\n\x1a\n"))
                        || ((mime.matches("image", "jpeg") || mime.matches("image", "jpg"))
                            && data.starts_with(b"\xff\xd8"))
                        || (mime.matches("image", "bmp") && data.starts_with(b"BM")),
                    "data URL 需要内容匹配的 image/png、image/jpeg 或 image/bmp"
                );
                if !self.embedded.contains_key(&data) {
                    let png = self.encode(Picture::decode(&data)?)?;
                    self.embedded.insert(data, png);
                }
            }
            Err(DataUrlError::NotADataUrl) => {
                ensure!(
                    !n.ancestors()
                        .any(|a| a.has_attribute((roxmltree::NS_XML_URI, "base"))),
                    "不支持 xml:base，请用相对当前文档的路径"
                );
                if !self.local.contains_key(key) {
                    let name = super::super::resource(key.strip_prefix("./").unwrap_or(key))?;
                    ensure!(
                        is_image_path(Path::new(&name)),
                        "href={key:?} 需要相对路径的 PNG、JPEG 或 BMP 图片"
                    );
                    let path = resolve(dir, &name)?;
                    let png = self.encode(Picture::load(&path)?)?;
                    self.local.insert(key.to_owned(), png);
                }
            }
            Err(_) => anyhow::bail!("图片 data URL 格式无效"),
        }
        Ok(())
    }
}

pub(super) fn resolver(root: Node<'_>, dir: &Path) -> Result<usvg::ImageHrefResolver<'static>> {
    let mut images = Images::default();
    for n in root
        .descendants()
        .filter(|n| n.has_tag_name("image") && matches!(n.tag_name().namespace(), None | Some(SVG)))
    {
        images
            .add(n, dir)
            .with_context(|| format!("SVG {} 的 <image>", position(n)))?;
    }
    Ok(usvg::ImageHrefResolver {
        resolve_data: Box::new(move |_, data, _, _| {
            images
                .embedded
                .get(data.as_ref())
                .cloned()
                .map(usvg::ImageKind::PNG)
        }),
        resolve_string: Box::new(move |key, _, _| {
            images.local.get(key).cloned().map(usvg::ImageKind::PNG)
        }),
    })
}
