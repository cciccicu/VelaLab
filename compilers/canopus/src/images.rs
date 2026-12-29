//! Optional, explicit PNG inputs for the SDK's ordinary .bin resources.
//! Only materialize entries selected by the original module manifest. Two
//! targets may install the same basename using different LVGL file formats.
use super::Plan;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use velalab_images::lvgl::{self, Format};

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Images {
    lvgl8: BTreeMap<String, String>,
    lvgl9: BTreeMap<String, String>,
}

impl Images {
    pub fn read(root: &Path) -> Result<Self> {
        let path = root.join("canopus-images.toml");
        if !path.try_exists()? {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(&path).with_context(|| format!("读取 {}", path.display()))?;
        let images: Self = toml::from_str(text.trim_start_matches('\u{feff}'))
            .with_context(|| format!("解析 {}", path.display()))?;
        for (key, file) in images.lvgl8.iter().chain(&images.lvgl9) {
            ensure!(
                !images.lvgl8.contains_key(key) || !images.lvgl9.contains_key(key),
                "{} 同时声明了 LVGL 8 和 9 资源 {key}",
                path.display()
            );
            ensure!(
                key.ends_with(".bin")
                    && Path::new(file)
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("png")),
                "{} 的图片映射应为 .bin = .png，得到 {key:?} = {file:?}",
                path.display()
            );
        }
        Ok(images)
    }

    pub fn input(&self, file: &str) -> Option<&str> {
        self.lvgl8
            .get(file)
            .or_else(|| self.lvgl9.get(file))
            .map(String::as_str)
    }

    pub fn resolve(&self, plan: &Plan, file: &str, stage: &Path, index: usize) -> Result<PathBuf> {
        let Some(input) = self.input(file) else {
            return Ok(plan.source(file));
        };
        let name = Path::new(file)
            .file_name()
            .and_then(|s| s.to_str())
            .context("LVGL 资源名无效")?;
        artifacts::check_resource_name(name)?;
        let dir = stage.join(format!("bitmap-{index}"));
        fs::create_dir(&dir)?;
        let output = dir.join(name);
        let source = plan.source(input);
        if self.lvgl9.contains_key(file) {
            let data =
                lvgl::compact_v9(&source).with_context(|| format!("生成 LVGL 9 资源 {file}"))?;
            fs::write(&output, data)?;
        } else {
            lvgl::encode_file(
                &source,
                &output,
                lvgl::Options {
                    format: Format::TrueColorAlpha32,
                    container: lvgl::Container::V8,
                    helper_palette: false,
                },
            )
            .with_context(|| format!("生成 LVGL 8 资源 {file}"))?;
        }
        Ok(output)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_are_explicit() -> Result<()> {
        let root = tempfile::tempdir()?;
        let file = root.path().join("canopus-images.toml");
        assert!(Images::read(root.path())?.lvgl9.is_empty());
        for bad in [
            "[lvgl8]\n'a.bin'='b.png'\n[lvgl9]\n'a.bin'='c.png'",
            "[lvgl]\n'a.bin'='c.png'",
            "[lvgl9]\n'a.bin'='b.jpg'",
            "[lvgl8]\n'a.txt'='b.png'",
        ] {
            fs::write(&file, bad)?;
            assert!(Images::read(root.path()).is_err());
        }
        fs::write(&file, "\u{feff}[lvgl9]\r\n'path/a.bin'='assets/pic.PNG'")?;
        assert_eq!(
            Images::read(root.path())?.lvgl9["path/a.bin"],
            "assets/pic.PNG"
        );
        Ok(())
    }
}
