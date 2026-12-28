use anyhow::{Context, Result, bail, ensure};
use std::path::Path;
pub(crate) use velalab_images::files::{MAX_PNG, new_directory, parent, pixels, publish, read};

pub const MAX_FACE: usize = 256 * 1024 * 1024;

/// Never introduce an artifact or staging directory into a resource tree.
/// In particular a second build would otherwise include the previous .face
/// in its own app/ table. Resolve symlinked ancestors before comparing.
pub fn check_destination(project: &Path, dest: &Path) -> Result<()> {
    let root = parent(project)
        .canonicalize()
        .with_context(|| format!("无法访问工程目录 {}", parent(project).display()))?;
    let mut dir = std::path::absolute(parent(dest))?;
    let mut suffix = Vec::new();
    while !dir.try_exists()? {
        let name = dir
            .file_name()
            .context("无法确定新建输出目录的上级路径")?
            .to_owned();
        suffix.push(name);
        ensure!(dir.pop(), "找不到可用的上级目录");
    }
    let mut resolved = dir.canonicalize()?;
    resolved.extend(suffix.into_iter().rev());
    if let Some(name) = dest.file_name() {
        resolved.push(name);
    }
    if let Ok(rel) = resolved.strip_prefix(root)
        && let Some(first) = rel.iter().next()
    {
        ensure!(
            !["app", "images", "images_aod", "AOD", "assets"]
                .iter()
                .any(|s| first.eq_ignore_ascii_case(s)),
            "拒绝把输出 {} 写入工程的资源目录",
            dest.display()
        );
    }
    Ok(())
}

/// Portable relative names shared by input resolution and extraction. In particular
/// a backslash/drive prefix must not become a separator only after transfer to Windows.
pub fn relative_name(name: &str) -> Result<()> {
    ensure!(!name.is_empty(), "资源路径为空");
    for part in name.split('/') {
        ensure!(
            !part.is_empty()
                && !part.ends_with([' ', '.'])
                && !part
                    .chars()
                    .any(|c| c.is_control() || r#"<>:"\|?*"#.contains(c)),
            "资源路径不安全或不兼容 Windows：{name:?}"
        );
        let stem = part
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        if matches!(
            stem.as_str(),
            "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
        ) || ["COM", "LPT"].iter().any(|s| {
            stem.strip_prefix(s).is_some_and(|d| {
                matches!(
                    d,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        }) {
            bail!("Windows 保留文件名：{part}");
        }
    }
    Ok(())
}
