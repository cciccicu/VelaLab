//! Cache the original OTA under the release filename. Each release pins its own URL.
use crate::CreateProgress;
use anyhow::{Context, Result, ensure};
use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;
use tokio::io::{AsyncWriteExt, BufWriter};

pub(crate) mod cache;
pub(crate) mod catalog;
pub(crate) mod layout;

#[derive(Debug)]
pub struct Firmware {
    pub version: &'static str,
    pub url: &'static str,
    pub quick_app_note: Option<QuickAppNote>,
    pub(crate) bytes: u64,
    pub(crate) sha256: &'static str,
    pub(crate) layout: &'static layout::Layout,
    /// Local-only releases are never fetched or reused from the download cache.
    pub(crate) local_only: bool,
}

impl serde::Serialize for Firmware {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("Firmware", 3)?;
        state.serialize_field("version", &self.version)?;
        state.serialize_field("url", if self.local_only { "" } else { self.url })?;
        state.serialize_field("quick_app_note", &self.quick_app_note)?;
        state.end()
    }
}

/// Only a verified firmware revision can disable a quick-app operation.
#[derive(Debug, Clone, Copy, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickAppNote {
    NoService,
    LaunchCrash,
    /// Third-party apps appear in the install list but not in the stock launcher.
    LimitedLauncher,
}

impl std::fmt::Display for QuickAppNote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoService => write!(
                f,
                "固件未提供可用的快应用服务，无法查询、安装、卸载或启动快应用"
            ),
            Self::LimitedLauncher => write!(
                f,
                "第三方快应用可写入安装清单，但无法从原厂界面启动，卸载结果尚未确认"
            ),
            Self::LaunchCrash => write!(
                f,
                "固件初始化快应用界面时会崩溃重启，已禁用快应用启动命令。仍可查询、安装或卸载快应用"
            ),
        }
    }
}

impl Firmware {
    pub(crate) fn filename(&self) -> &'static str {
        self.url.rsplit('/').next().expect("static release URL")
    }

    pub fn local_only(&self) -> bool {
        self.local_only
    }
}

// An existing cache entry is read in place. New downloads stay private
// until the OTA importer has successfully consumed them.
pub(super) async fn fetch(
    cache: &Path,
    firmware: &Firmware,
    report: &mut (dyn FnMut(CreateProgress) + Send),
) -> Result<(PathBuf, Option<NamedTempFile>)> {
    ensure!(
        !firmware.local_only,
        "固件 {} 仅支持从本地导入原厂全量 OTA，不支持下载或使用缓存",
        firmware.version
    );
    let name = firmware.filename();
    let path = cache.join(name);
    if path.try_exists()? {
        ensure!(path.is_file(), "固件缓存不是文件 {}", path.display());
        report(CreateProgress::Cached);
        return Ok((path, None));
    }

    fs::create_dir_all(cache).with_context(|| format!("创建固件缓存 {}", cache.display()))?;
    let tmp = NamedTempFile::new_in(cache)?;
    report(CreateProgress::Connecting);
    let client = reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(30))
        // A large OTA can take longer than half an hour on a slow link.
        .read_timeout(Duration::from_secs(120))
        .build()?;
    let mut response = client
        .get(firmware.url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(reqwest::Error::without_url)
        .with_context(|| {
            format!(
                "无法下载固件 {name}，可手动下载并选择本地 OTA 文件：{}",
                firmware.url
            )
        })?;
    let total = Some(firmware.bytes);
    let mut file = BufWriter::with_capacity(
        128 * 1024,
        tokio::fs::File::from_std(tmp.as_file().try_clone()?),
    );
    let start = Instant::now();
    let mut bytes = 0u64;
    let mut samples = VecDeque::from([(start, 0)]);
    report(CreateProgress::Download {
        bytes,
        total,
        bytes_per_second: 0,
        finished: false,
    });
    let period = Duration::from_millis(300);
    let mut tick = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            chunk = response.chunk() => {
                let Some(chunk) = chunk.map_err(reqwest::Error::without_url)
                    .with_context(|| format!("固件 {name} 下载中断（已接收 {bytes}/{} 字节），可手动下载并选择本地 OTA 文件：{}", firmware.bytes, firmware.url))? else { break };
                file.write_all(&chunk).await.context("写入固件缓存")?;
                bytes += chunk.len() as u64;
            }
            _ = tick.tick() => {
                // Keep sampling during stalls so the displayed rate falls back to zero.
                let (then, previous) = samples[0];
                let bytes_per_second = ((bytes - previous) as f64 / then.elapsed().as_secs_f64()) as u64;
                report(CreateProgress::Download { bytes, total, bytes_per_second, finished: false });
                samples.push_back((Instant::now(), bytes));
                if samples.len() > 7 {
                    samples.pop_front();
                }
            }
        }
    }
    file.flush().await.context("写入固件缓存")?;
    let bytes_per_second = (bytes as f64 / start.elapsed().as_secs_f64()) as u64;
    report(CreateProgress::Download {
        bytes,
        total,
        bytes_per_second,
        finished: true,
    });
    Ok((path, Some(tmp)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn files_are_pinned_and_shareable_without_changing_public_metadata() {
        let mut files = HashMap::new();
        let mut sizes = HashMap::new();
        for model in crate::model::registered() {
            for fw in model.versions {
                let name = fw.filename();
                assert!(!name.is_empty() && !name.contains(['\\', ':']));
                assert_eq!(Path::new(name).file_name(), Some(name.as_ref()));
                assert!(fw.bytes > 0);
                assert!(hex::decode_to_slice(fw.sha256, &mut [0u8; 32]).is_ok());
                if let Some((bytes, sha)) =
                    files.insert(name.to_ascii_lowercase(), (fw.bytes, fw.sha256))
                {
                    assert_eq!(
                        (bytes, sha),
                        (fw.bytes, fw.sha256),
                        "conflicting cache key {name}"
                    );
                }
                if let Some(bytes) = sizes.insert(fw.sha256, fw.bytes) {
                    assert_eq!(bytes, fw.bytes);
                }
                let json = serde_json::to_value(fw).unwrap();
                assert_eq!(json.as_object().unwrap().len(), 3);
                assert_eq!(
                    json["url"],
                    if fw.local_only { "" } else { fw.url },
                    "local-only firmware must not expose a download URL"
                );
                assert_eq!(json["version"], fw.version);
                assert!(json.get("quick_app_note").is_some());
            }
        }
    }
}
