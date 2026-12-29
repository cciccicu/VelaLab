//! Normalize the two GMF page organizations before importing their
//! controls. Resource indices start afresh for each image directory.
use super::*;

pub(super) struct Screen<'a> {
    name: &'a str,
    folder: &'a str,
    cover: Option<(&'a str, &'a str)>,
    tables: Tables<'a>,
}

impl Screen<'_> {
    pub fn lower(self, path: &Path, res: &mut Resources<'_>) -> Result<Page> {
        let dir = resource(self.folder)?;
        let preview = if let Some((fallback, name)) = self.cover {
            // Authored projects can have a local copy under every style.
            // The exporter saves a shared preview only beside the first.
            let local = fallback == self.folder
                || res
                    .image_path(&format!("{dir}/{}", resource(name)?))?
                    .is_some();
            Some(if local {
                res.image(&dir, name)?
            } else {
                res.image(&resource(fallback)?, name)?
            })
        } else {
            None
        };
        ensure!(
            !self.name.trim().is_empty() && self.name.len() <= 64 && !self.name.contains('\0'),
            "样式名应有 1..64 个 UTF-8 字节"
        );
        let mut page = Page::new(
            path,
            Theme {
                name: self.name.into(),
                aod: preview.is_none(),
                colors: vec![],
            },
            preview,
        );
        self.tables.import(&dir, res, &mut page)?;
        Ok(page)
    }
}

impl Definition {
    pub fn screens(&self) -> Result<Vec<Screen<'_>>> {
        if !self.faces.is_empty() {
            return self.named_screens();
        }
        let mut names = self.face_names.iter().map(String::as_str);
        let mut screens = vec![Screen {
            name: names.next().unwrap_or("样式1"),
            folder: "images",
            cover: Some(("images", &self.preview_img)),
            tables: Tables::new(
                &self.elements_normal,
                &self.extra_prop7_normal,
                &self.extra_prop8_normal,
                &self.extra_prop9_normal,
            )?,
        }];
        if !self.elements_aod.is_empty() {
            screens.push(Screen {
                name: names.next().unwrap_or("息屏"),
                folder: "images_aod",
                cover: None,
                tables: Tables::new(
                    &self.elements_aod,
                    &self.extra_prop7_aod,
                    &self.extra_prop8_aod,
                    &self.extra_prop9_aod,
                )?,
            });
        }
        Ok(screens)
    }

    fn named_screens(&self) -> Result<Vec<Screen<'_>>> {
        let paired = paired(&self.faces, self.face_style_count)?;
        let stride = if paired { 2 } else { 1 };
        ensure!(self.faces.len() / stride <= 32, "faces 最多 32 个正常样式");
        let mut screens = Vec::new();
        let default_dir = &self.faces[0].image_dir;
        for (i, face) in self.faces.iter().enumerate() {
            ensure!(!face.elements.is_empty(), "faces[{i}] 缺少控件");
            let cover = if paired && i % 2 != 0 {
                None
            } else if let Some(cover) = face.preview_img.as_deref() {
                Some((face.image_dir.as_str(), cover))
            } else {
                Some((default_dir.as_str(), self.preview_img.as_str()))
            };
            screens.push(Screen {
                name: &face.name,
                folder: &face.image_dir,
                cover,
                tables: Tables::new(
                    &face.elements,
                    &face.extra_prop7,
                    &face.extra_prop8,
                    &face.extra_prop9,
                )?
                .declared(face.image_defs.as_deref(), face.image_list_defs.as_deref()),
            });
        }
        Ok(screens)
    }
}

// Some authors count normal styles. Mi8WfBinTool writes the *flags*
// at 0x1e instead (at least 1) and can call a night folder
// images_face_01. Native directories always alternate day and night.
// Preserve ordinary independent styles when a literal count fits.
fn paired(faces: &[Face], count: Option<usize>) -> Result<bool> {
    let n = faces.len();
    let night = |f: &Face| f.image_dir.eq_ignore_ascii_case("images_aod");
    // A custom image folder on a normal page may also start with images_aod.
    let explicit = faces.iter().skip(1).step_by(2).any(night);
    let repeated = n.is_multiple_of(2)
        && faces
            .chunks_exact(2)
            .all(|pair| pair[0].name == pair[1].name);
    let dim = explicit || (matches!(count, Some(4 | 6)) && (count != Some(n) || repeated));
    if dim {
        ensure!(
            n.is_multiple_of(2) && faces.iter().step_by(2).all(|f| !night(f)),
            "faces 的正常页和息屏页必须成对排列"
        );
        ensure!(
            !explicit || faces.iter().skip(1).step_by(2).all(night),
            "faces 的每个正常样式都需要紧邻的息屏页"
        );
    }
    if let Some(value) = count {
        let flags = if dim {
            matches!(value, 4 | 6)
        } else {
            matches!(value, 1 | 2)
        };
        ensure!(
            flags || value == n || (dim && value == n / 2),
            "faceStyleCount 与 faces 页数不符"
        );
    }
    Ok(dim)
}
