//! Settings for the host. Application and module metadata stay in their own manifests.
use crate::{Project, ProjectKind};
use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Config {
    #[serde(rename = "type")]
    pub kind: ProjectKind,
    pub id: Option<String>,
    pub target: Option<String>,
    pub sdk: Option<String>,
    pub sdk_path: Option<PathBuf>,
    pub toolkit: Option<String>,
    pub toolkit_path: Option<PathBuf>,
    #[serde(default)]
    pub build: Commands,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Commands {
    pub debug: Option<CustomBuild>,
    pub release: Option<CustomBuild>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum CustomBuild {
    Command(String),
    WithOutput { command: String, artifact: PathBuf },
}

impl Project {
    /// Explicit default from velalab.json, before any per-build target selection.
    pub fn default_target(&self) -> Option<&str> {
        match self.kind {
            ProjectKind::QuickApp => None,
            ProjectKind::Watchface | ProjectKind::Canopus => {
                self.config.as_ref()?.target.as_deref()
            }
        }
    }

    pub(crate) fn custom_build_only(&self) -> bool {
        self.kind == ProjectKind::QuickApp
            && self
                .config
                .as_ref()
                .is_some_and(|c| c.build.debug.is_some() && c.build.release.is_some())
    }
}

pub(crate) fn read(root: &Path) -> Result<Option<Config>> {
    let file = root.join("velalab.json");
    if !file.try_exists()? {
        return Ok(None);
    }
    let data = velalab_toolchain::paths::read(&file)?;
    serde_json::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data))
        .with_context(|| format!("工程配置无效 {}", file.display()))
        .map(Some)
}

/// A caller's explicit tool selection replaces the whole project selection.
pub(crate) fn tools(
    project: Option<&Project>,
    version: Option<String>,
    path: Option<PathBuf>,
) -> (Option<String>, Option<PathBuf>) {
    if version.is_some() || path.is_some() {
        return (version, path);
    }
    let Some(project) = project else {
        return (None, None);
    };
    let Some(config) = &project.config else {
        return (None, None);
    };
    let (version, path) = match project.kind {
        ProjectKind::QuickApp => (&config.toolkit, &config.toolkit_path),
        ProjectKind::Canopus => (&config.sdk, &config.sdk_path),
        ProjectKind::Watchface => return (None, None),
    };
    (version.clone(), path.as_ref().map(|p| project.root.join(p)))
}
