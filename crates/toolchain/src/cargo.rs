use crate::process;
use anyhow::{Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};

// Cargo ignores a member's own lockfile, even if it is left over from an
// earlier standalone build. Let Cargo decide membership (including explicit
// package.workspace, nested workspaces and excluded packages) without
// resolving dependencies. SDK templates already declare a workspace.
pub async fn workspace_manifest(cargo: &Path, root: &Path, manifest: &Path) -> Result<PathBuf> {
    let data: toml::Value = fs::read_to_string(manifest)?.parse()?;
    if data.get("workspace").is_some() {
        return Ok(manifest.to_owned());
    }
    let mut locate = process::command(cargo, root);
    locate
        .args([
            "locate-project",
            "--workspace",
            "--message-format",
            "plain",
            "--manifest-path",
        ])
        .arg(manifest);
    let path = process::run(locate, "定位 Cargo 工作区", 30).await?.stdout;
    let path = PathBuf::from(path.trim_end());
    ensure!(
        path.is_absolute() && path.is_file(),
        "Cargo 返回的工作区清单无效 {}",
        path.display()
    );
    Ok(path)
}
