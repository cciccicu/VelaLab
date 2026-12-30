//! Host environment checks and process controls shared by build providers.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub mod cargo;
pub mod easyface;
pub mod paths;
pub mod process;
mod windows;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolchainStatus {
    pub ready: bool,
    pub version: Option<String>,
    pub path: Option<PathBuf>,
    pub missing: Vec<String>,
    pub source: Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Managed,
    External,
    Builtin,
    Custom,
}

pub fn status(
    source: Source,
    path: Option<PathBuf>,
    version: Option<String>,
    missing: Vec<String>,
) -> ToolchainStatus {
    ToolchainStatus {
        ready: missing.is_empty(),
        path,
        version,
        missing,
        source,
    }
}
