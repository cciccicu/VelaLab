use anyhow::{Result, bail, ensure};
pub(crate) use velalab_images::files::{MAX_PNG, new_directory, parent, pixels, publish, read};

pub const MAX_FACE: usize = 256 * 1024 * 1024;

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
