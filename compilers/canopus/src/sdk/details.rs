use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tool {
    pub path: PathBuf,
    pub version: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Details {
    pub sdk_commit: Option<String>,
    #[serde(default)]
    pub sdk_versions: Vec<String>,
    /// Available before choosing a template. A module's actual build plan
    /// may be smaller, particularly for portable modules.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sdk_target_ids: Vec<String>,
    pub canopus_abi: String,
    pub tools: BTreeMap<String, Tool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rust_target: Option<String>,
}

impl Details {
    pub fn tool(&self, key: &str) -> Result<&Path> {
        self.tools
            .get(key)
            .map(|tool| tool.path.as_path())
            .with_context(|| format!("缺少已确认的 Canopus 工具 {key}"))
    }
}
