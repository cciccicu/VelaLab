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

pub(crate) mod catalog;
pub(crate) mod layout;

#[derive(Debug, serde::Serialize)]
pub struct Firmware {
    pub version: &'static str,
    pub url: &'static str,
    pub quick_app_note: Option<QuickAppNote>,
    #[serde(skip)]
    pub(crate) layout: &'static layout::Layout,
}

/// Only a verified firmware revision can disable a quick-app operation.
#[derive(Debug, Clone, Copy, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickAppNote {
    NoService,
    LaunchCrash,
}

impl std::fmt::Display for QuickAppNote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoService => write!(
                f,
                "固件未提供可用的快应用服务，无法查询、安装、卸载或启动快应用"
            ),
            Self::LaunchCrash => write!(
                f,
                "固件初始化快应用界面时会崩溃重启，已禁用快应用启动命令。仍可查询、安装或卸载快应用"
            ),
        }
    }
}

// An existing cache entry is read in place. New downloads stay private
// until the OTA importer has successfully consumed them.
pub(super) async fn fetch(
    cache: &Path,
    url: &str,
    report: &mut (dyn FnMut(CreateProgress) + Send),
) -> Result<(PathBuf, Option<NamedTempFile>)> {
    let name = url
        .rsplit_once('/')
        .map(|(_, name)| name)
        .filter(|name| !name.is_empty())
        .context("固件地址缺少文件名")?;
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
        .timeout(Duration::from_secs(1800))
        .build()?;
    let mut response = client
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(reqwest::Error::without_url)
        .with_context(|| format!("下载固件 {name} 失败"))?;
    let total = response.content_length().filter(|n| *n > 0);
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
                    .with_context(|| format!("下载固件 {name} 中断"))? else { break };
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
