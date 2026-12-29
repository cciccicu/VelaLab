//! Initialize a project inside an existing directory without running build tools.
use crate::{Project, ProjectKind, absolute, from_entry, writer};
use anyhow::{Context, Result, bail, ensure};
use serde_json::json;
use std::{
    fs,
    hash::{BuildHasher, RandomState},
    io::{self, Write},
    path::{Path, PathBuf},
};
use walkdir::WalkDir;

#[derive(Debug, Clone)]
pub enum InitOptions {
    QuickApp {
        package: Option<String>,
        toolkit_version: Option<String>,
        toolkit_path: Option<PathBuf>,
    },
    Watchface {
        id: Option<String>,
        target: Option<String>,
    },
    Canopus {
        id: Option<String>,
        template: Option<String>,
        target: Option<String>,
        sdk_version: Option<String>,
        sdk_path: Option<PathBuf>,
    },
}

/// The caller chooses the working directory. IDs are metadata, never paths.
pub fn init(root: &Path, options: InitOptions) -> Result<Project> {
    let root = absolute(root)?;
    let name = root
        .file_name()
        .and_then(|n| n.to_str())
        .context("需要有效的工程目录名称")?;
    ensure!(root.is_dir(), "请在现有目录中初始化工程");
    let _lock = writer(&root)?;
    let staging = tempfile::tempdir_in(&root)?;
    let source = staging.path().join("project");
    let slug = name.to_ascii_lowercase().replace(['-', ' '], "_");
    let (entry, config) = match options {
        InitOptions::QuickApp {
            package,
            toolkit_version,
            toolkit_path,
        } => {
            let default = format!("com.example.{slug}");
            quickapp(&source, name, package.as_deref().unwrap_or(&default))?;
            let mut config = json!({"type": ProjectKind::QuickApp});
            if let Some(version) = toolkit_version {
                config["toolkit"] = json!(version);
            }
            if let Some(path) = toolkit_path {
                config["toolkitPath"] = serde_json::to_value(path)?;
            }
            ("src/manifest.json", config)
        }
        InitOptions::Watchface { id, target } => {
            let (id, target) = watchface(
                &source,
                name,
                id.as_deref(),
                target.as_deref().unwrap_or("xmb10"),
            )?;
            (
                "watchface.fprj",
                json!({"type": ProjectKind::Watchface, "id": id, "target": target}),
            )
        }
        InitOptions::Canopus {
            id,
            template,
            target,
            sdk_version,
            sdk_path,
        } => {
            let id = id.as_deref().unwrap_or(&slug);
            ensure!(
                artifacts::valid_module_id(id),
                "请指定有效的模块 ID，须匹配 ^[a-z][a-z0-9_]{{0,15}}$"
            );
            let sdk = sdk_path.as_ref().map(|p| root.join(p));
            velalab_canopus::create(
                id,
                &source,
                template.as_deref().unwrap_or("c"),
                target.as_deref(),
                sdk_version.as_deref(),
                sdk.as_deref(),
            )?;
            let mut config = json!({"type": ProjectKind::Canopus});
            if let Some(target) = target {
                config["target"] = json!(target);
            }
            if let Some(version) = sdk_version {
                config["sdk"] = json!(version);
            }
            if let Some(path) = sdk_path {
                config["sdkPath"] = serde_json::to_value(path)?;
            }
            ("Canopus.toml", config)
        }
    };
    fs::write(
        source.join("velalab.json"),
        serde_json::to_vec_pretty(&config)?,
    )?;
    publish(&source, &root, entry)
}

// Check the entire template before touching the working tree. Use exclusive
// creation even after preflight, and remove only our own additions on failure.
fn publish(source: &Path, root: &Path, entry: &str) -> Result<Project> {
    let mut pending = Vec::new();
    for item in WalkDir::new(source).min_depth(1) {
        let item = item?;
        let rel = item.path().strip_prefix(source)?;
        let dest = root.join(rel);
        let dir = item.file_type().is_dir();
        match dest.symlink_metadata() {
            Ok(meta) if dir && meta.is_dir() => continue,
            Ok(meta) if rel == Path::new(".gitignore") && meta.is_file() => continue,
            Ok(_) => bail!("初始化冲突，已存在 {}", dest.display()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        pending.push((item.into_path(), dest, dir));
    }
    let mut created = Vec::new();
    let result = (|| -> Result<Project> {
        for (src, dest, dir) in &pending {
            if *dir {
                fs::create_dir(dest)?;
                created.push((dest, true));
            } else {
                let mut file = fs::File::create_new(dest)?;
                created.push((dest, false));
                file.write_all(&fs::read(src)?)?;
            }
        }
        from_entry(&root.join(entry))
    })();
    if let Err(error) = &result {
        for (dest, dir) in created.into_iter().rev() {
            let removal = if dir {
                fs::remove_dir(dest)
            } else {
                fs::remove_file(dest)
            };
            removal
                .with_context(|| format!("初始化失败（{error:#}），无法移除 {}", dest.display()))?;
        }
    }
    result
}

fn quickapp(root: &Path, name: &str, id: &str) -> Result<()> {
    ensure!(
        id.contains('.')
            && id.split('.').all(|part| {
                part.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
                    && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            }),
        "请指定有效的快应用包名，例如 com.example.hello"
    );
    let src = root.join("src");
    fs::create_dir_all(src.join("pages/index"))?;
    fs::create_dir_all(src.join("common"))?;
    let manifest = json!({
        "package": id, "name": name, "versionName": "1.0", "versionCode": 1,
        "minPlatformVersion": 1000, "icon": "/common/logo.png",
        "deviceTypeList": ["watch"], "features": [], "permissions": [],
        "config": {"designWidth": 480},
        "router": {"entry": "pages/index", "pages": {"pages/index": {"component": "index"}}}
    });
    fs::write(
        src.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    fs::write(
        src.join("app.ux"),
        "<script>\nexport default {}\n</script>\n",
    )?;
    fs::write(
        src.join("common/logo.png"),
        include_bytes!("../../../examples/quickapp/pulsepad/src/common/logo.png"),
    )?;
    fs::write(
        src.join("pages/index/index.ux"),
        include_str!("init/index.ux"),
    )?;
    fs::write(
        root.join(".gitignore"),
        "node_modules/\nbuild/\ndist/\nsign/\n",
    )?;
    Ok(())
}

fn watchface(
    root: &Path,
    name: &str,
    id: Option<&str>,
    target: &str,
) -> Result<(String, &'static str)> {
    let target = velalab_watchface::resolve_target(target)?;
    let profile = velalab_watchface::target_capabilities(target)?.profile;
    let valid_id = |s: &str| (1..=12).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit());
    let id = match id {
        Some(value) => {
            ensure!(valid_id(value), "表盘 ID 需要 1 至 12 位十进制数字");
            value.to_owned()
        }
        None if valid_id(name) => name.to_owned(),
        None => (100_000_000 + RandomState::new().hash_one(name) % 900_000_000).to_string(),
    };
    fs::create_dir_all(root.join("images"))?;
    let title = name[..name.floor_char_boundary(64)]
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;");
    let (width, height) = profile.canvas;
    let device = profile.device_type;
    let size = (width / 4).min(96);
    let line = size + 18;
    let y = (height - line) / 2;
    let project = format!(
        r#"<FaceProject DeviceType="{device}" xmlns:v="urn:velalab:watchface" v:format="auto" v:version="65537">
  <Screen Title="{title}" Bitmap="cover.png">
    <Widget Shape="33" Y="{y}" Width="{width}" Height="{line}"
            Data_Src_List="@hour|@minute" Format="{{0:D2}}:{{1:D2}}"
            v:font="system" v:size="{size}" Alignment="1" Color="7EE6C5"/>
  </Screen>
</FaceProject>
"#
    );
    fs::write(root.join("images/cover.png"), cover(width, height)?)?;
    fs::write(root.join("watchface.fprj"), project)?;
    Ok((id, target.id))
}

// Preview the clock at 10:08 without requiring a font on the host.
fn cover(width: u16, height: u16) -> Result<Vec<u8>> {
    let digits = [
        " #  ###   ### ###",
        "##  # # # # # # #",
        " #  # #   # # ###",
        " #  # # # # # # #",
        "### ###   ### ###",
    ];
    let (w, h) = (usize::from(width), usize::from(height));
    let unit = w / 24;
    let left = (w - digits[0].len() * unit) / 2;
    let top = (h - digits.len() * unit) / 2;
    let mut pixels = [0, 0, 0, 255].repeat(w * h);
    for (row, line) in digits.iter().enumerate() {
        for (col, _) in line.match_indices('#') {
            for y in top + row * unit..top + (row + 1) * unit {
                let start = (y * w + left + col * unit) * 4;
                for pixel in pixels[start..start + 4 * unit].chunks_exact_mut(4) {
                    pixel.copy_from_slice(&[0x7e, 0xe6, 0xc5, 255]);
                }
            }
        }
    }
    velalab_images::picture::png_bytes(width, height, &pixels)
}
