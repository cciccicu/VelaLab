//! Live scatter reads for widgets and bulk reads for initial discovery.
//! Read only the two memory banks
//! described by the board. Split discovery so the QEMU main loop can service
//! input, status and quit between reads.
use super::memory::{Map, Snapshot, Span};
use crate::qmp;
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;
use std::{path::Path, sync::Arc};

pub(super) const CHUNK: usize = 1 << 20;
pub(super) const MAX_SPANS: usize = 256;

fn split_ranges(ranges: &[Span], bytes: &[u8]) -> Result<Vec<(u32, Vec<u8>)>> {
    let mut rest = bytes;
    let mut blocks = Vec::with_capacity(ranges.len());
    for range in ranges {
        let (block, left) = rest
            .split_at_checked(range.len())
            .context("QMP 返回的内存块短于请求")?;
        blocks.push((range.start, block.to_vec()));
        rest = left;
    }
    ensure!(rest.is_empty(), "QMP 返回了多余的内存数据");
    Ok(blocks)
}

pub(super) struct Buffer {
    filename: String,
    #[cfg(target_os = "linux")]
    file: std::fs::File,
    #[cfg(not(target_os = "linux"))]
    temp: tempfile::TempDir,
}

impl Buffer {
    #[cfg(target_os = "linux")]
    pub fn new(_: &Path) -> Result<Self> {
        use rustix::fs::{MemfdFlags, memfd_create};
        use std::os::fd::AsRawFd;
        // Keep the descriptor reserved for this reader throughout the
        // worker lifetime, even if the client times out during pmemsave.
        let file = memfd_create(c"velalab-panel", MemfdFlags::CLOEXEC)?;
        let filename = format!("/proc/{}/fd/{}", std::process::id(), file.as_raw_fd());
        Ok(Self {
            filename,
            file: file.into(),
        })
    }

    #[cfg(not(target_os = "linux"))]
    pub fn new(dir: &Path) -> Result<Self> {
        // QEMU's working directory is the instance directory. Pass only
        // ASCII relative components to fopen, including on Windows.
        let temp = tempfile::Builder::new().prefix(".panel-").tempdir_in(dir)?;
        let filename = format!(
            "{}/data",
            temp.path()
                .file_name()
                .context("临时目录名无效")?
                .to_string_lossy()
        );
        Ok(Self { filename, temp })
    }

    #[cfg(target_os = "linux")]
    fn read(&self, to: &mut [u8]) -> Result<()> {
        use std::os::unix::fs::FileExt;
        ensure!(
            self.file.metadata()?.len() == to.len() as u64,
            "QMP 返回的内存块长度不符"
        );
        self.file.read_exact_at(to, 0)?;
        self.file.set_len(0)?;
        Ok(())
    }

    #[cfg(not(target_os = "linux"))]
    fn read(&self, to: &mut [u8]) -> Result<()> {
        use std::io::Read;
        let mut file = std::fs::File::open(self.temp.path().join("data"))?;
        ensure!(
            file.metadata()?.len() == to.len() as u64,
            "QMP 返回的内存块长度不符"
        );
        file.read_exact(to)?;
        Ok(())
    }

    pub async fn snapshot(
        &self,
        monitor: &mut qmp::Socket,
        map: Arc<Map>,
        ranges: &[Span],
    ) -> Result<Snapshot> {
        for range in ranges {
            ensure!(
                [&map.sram, &map.psram]
                    .iter()
                    .any(|bank| bank.start <= range.start
                        && range.start < range.end
                        && range.end <= bank.end),
                "观测范围不在 RAM"
            );
        }
        // Sparse pages from one scene should be acquired together. A
        // separate QMP round trip per allocation can span a complete page
        // change, especially during continuous input. Never keep old bytes.
        let blocks =
            if ranges.len() <= MAX_SPANS && ranges.iter().map(Span::len).sum::<usize>() <= CHUNK {
                let list: Vec<_> = ranges
                    .iter()
                    .map(|r| json!({"addr": r.start, "size": r.len()}))
                    .collect();
                let result = monitor
                    .execute("x-query-ram", json!({"ranges":list}))
                    .await
                    .context("QMP 读取活动页面内存失败")?;
                let encoded = result["data"].as_str().context("QMP 缺少页面内存")?;
                split_ranges(ranges, &STANDARD.decode(encoded)?)?
            } else {
                self.bulk(monitor, ranges).await?
            };
        Ok(Snapshot::new(map, blocks))
    }

    // Full discovery reads 34–68 MiB. Keep bulk data off the JSON channel
    // and yield to the main loop between chunks.
    async fn bulk(
        &self,
        monitor: &mut qmp::Socket,
        ranges: &[Span],
    ) -> Result<Vec<(u32, Vec<u8>)>> {
        let mut blocks = Vec::new();
        for range in ranges {
            let mut data = vec![0; range.len()];
            for (i, to) in data.chunks_mut(CHUNK).enumerate() {
                let addr = range.start + (i * CHUNK) as u32;
                monitor
                    .execute(
                        "pmemsave",
                        json!({"val":addr,"size":to.len(),"filename":self.filename}),
                    )
                    .await
                    .context("QMP 读取显示内存失败")?;
                self.read(to)?;
            }
            blocks.push((range.start, data));
        }
        blocks.sort_unstable_by_key(|b| b.0);
        Ok(blocks)
    }
}

#[test]
fn scatter_preserves_addresses_and_validates_entire_payload() -> Result<()> {
    let ranges = [0x11000..0x11004, 0x100000..0x100003];
    let blocks = split_ranges(&ranges, b"1234abc")?;
    assert_eq!(
        blocks,
        [(0x11000, b"1234".to_vec()), (0x100000, b"abc".to_vec())]
    );
    assert!(split_ranges(&ranges, b"1234ab").is_err());
    assert!(split_ranges(&ranges, b"1234abc!").is_err());
    Ok(())
}
