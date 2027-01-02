//! Read-only update check against the static site manifest with a 24-hour cache.
use anyhow::{Context, Result};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, time::Duration as StdDuration};

pub const VERSION_URL: &str = "https://velalab.ccicc.icu/version.json";
const CACHE_TTL_HOURS: i64 = 24;
const TIMEOUT_SECS: u64 = 5;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Manifest {
    version: String,
    #[serde(default)]
    vsix: String,
    #[serde(default)]
    tag: String,
    download: String,
    release: String,
    #[serde(default)]
    notes: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CacheEntry {
    checked_at: DateTime<Utc>,
    manifest: Manifest,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpdateStatus {
    pub current: String,
    pub latest: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub vsix: String,
    pub tag: String,
    pub download: String,
    pub release: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    pub available: bool,
    pub cached: bool,
    pub checked_at: String,
}

pub fn disabled_by_env() -> bool {
    std::env::var("VELALAB_NO_UPDATE_CHECK")
        .ok()
        .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
}

pub fn parse_semver(value: &str) -> Option<(u64, u64, u64)> {
    let core = value.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

fn cache_path() -> Option<PathBuf> {
    velalab_paths::config_file()
        .ok()
        .and_then(|p| p.parent().map(|dir| dir.join("update-check.json")))
}

fn read_cache() -> Option<CacheEntry> {
    let path = cache_path()?;
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_cache(entry: &CacheEntry) {
    let Some(path) = cache_path() else { return };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(entry) {
        let _ = crate::replace(&path, &bytes);
    }
}

fn into_status(manifest: Manifest, checked_at: DateTime<Utc>, cached: bool) -> UpdateStatus {
    let current = env!("CARGO_PKG_VERSION").to_owned();
    let available = is_newer(&manifest.version, &current);
    let tag = if manifest.tag.is_empty() {
        format!("v{}", manifest.version)
    } else {
        manifest.tag
    };
    UpdateStatus {
        current,
        latest: manifest.version,
        vsix: manifest.vsix,
        tag,
        download: manifest.download,
        release: manifest.release,
        notes: manifest.notes,
        available,
        cached,
        checked_at: checked_at.to_rfc3339(),
    }
}

/// Check for a newer VelaLab release. When `force` is false, reuses the 24-hour
/// cache and skips network access if `VELALAB_NO_UPDATE_CHECK=1` is set.
pub async fn check(force: bool) -> Result<UpdateStatus> {
    let now = Utc::now();
    if !force {
        if disabled_by_env() {
            let current = env!("CARGO_PKG_VERSION").to_owned();
            return Ok(UpdateStatus {
                tag: format!("v{current}"),
                latest: current.clone(),
                current,
                vsix: String::new(),
                download: "https://velalab.ccicc.icu/#download".into(),
                release: "https://github.com/cciccicu/VelaLab/releases/latest".into(),
                notes: Vec::new(),
                available: false,
                cached: true,
                checked_at: now.to_rfc3339(),
            });
        }
        if let Some(entry) = read_cache()
            && now.signed_duration_since(entry.checked_at) < Duration::hours(CACHE_TTL_HOURS)
        {
            return Ok(into_status(entry.manifest, entry.checked_at, true));
        }
    }

    let client = reqwest::Client::builder()
        .timeout(StdDuration::from_secs(TIMEOUT_SECS))
        .user_agent(format!("VelaLab/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .context("初始化检查更新客户端失败")?;
    let response = client
        .get(VERSION_URL)
        .send()
        .await
        .context("连接更新服务失败，请检查网络")?
        .error_for_status()
        .context("更新服务返回异常状态")?;
    let text = response.text().await.context("读取版本信息失败")?;
    let manifest: Manifest = serde_json::from_str(&text).context("解析版本信息失败")?;
    write_cache(&CacheEntry {
        checked_at: now,
        manifest: manifest.clone(),
    });
    Ok(into_status(manifest, now, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_prefixes_and_prereleases() {
        assert_eq!(parse_semver("0.4.3"), Some((0, 4, 3)));
        assert_eq!(parse_semver("v0.4.3-alpha.1"), Some((0, 4, 3)));
        assert!(is_newer("0.4.3", "0.4.2"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(!is_newer("0.4.2", "0.4.2"));
        assert!(!is_newer("0.4.1", "0.4.2"));
        assert!(!is_newer("invalid", "0.4.2"));
    }
}
