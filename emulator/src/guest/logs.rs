//! Each image has one verified online source. Never open a shared,
//! destructive kernel log to discover whether it supports multiple readers.
//! Saved files can rotate in place. Validate the previous overlap before
//! accepting new records from a file or a moving RAM buffer.
use super::{Client, GuestError, Op, Session, files::path_bytes, protocol};
use crate::{
    LogEntry, LogSource,
    console::{self, LogBatch},
    protocol::{self as ipc, Request},
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use tokio::time::{Instant, timeout_at};

const ACTIVE: &[&str] = &[
    "/data/log/tmp.log",
    "/log/offlinelog/tmp.log",
    "/data/log/last.log",
    "/data/offlinelog/tmp.log",
];
const WINDOW: u32 = 256 * 1024;
const OVERLAP: u32 = 192;
const SOURCE: &str = "/dev/kmsg";
const MAX_SNAPSHOT: usize = 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct GuestLogCursor {
    boot: String,
    path: String,
    offset: u32,
    anchor: String,
    // Re-read the last record from the device; don't put log text in a cursor.
    tail: u32,
}

#[derive(Debug, Serialize)]
pub(super) struct GuestLog {
    pub cursor: GuestLogCursor,
    pub entries: VecDeque<LogEntry>,
    /// The previous position was lost or ambiguous.
    pub gap: bool,
    pub truncated: bool,
}

fn digest(buf: &[u8]) -> String {
    hex::encode(Sha256::digest(buf))
}

fn anchor(buf: &[u8]) -> String {
    digest(&buf[buf.len().saturating_sub(OVERLAP as usize)..])
}

impl Client {
    async fn kmsg(&mut self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let mut next = 0;
        loop {
            let reply = self
                .exchange(Op::Kmsg, next, &[])
                .await
                .with_context(|| format!("读取固件日志 {SOURCE}"))?;
            ensure!(
                bytes.len() + reply.data.len() <= MAX_SNAPSHOT,
                "设备日志超过 1 MiB 快照上限"
            );
            bytes.extend_from_slice(&reply.data);
            next = reply.arg;
            if next == 0 {
                break;
            }
            ensure!(!reply.data.is_empty(), protocol("固件日志返回空的中间帧"));
            self.share_slot().await?;
        }
        Ok(bytes)
    }

    async fn active_log(
        &mut self,
        previous: Option<&GuestLogCursor>,
    ) -> Result<(&'static str, u32)> {
        let preferred = ACTIVE
            .iter()
            .copied()
            .find(|p| previous.is_some_and(|v| v.path == *p));
        for path in preferred
            .into_iter()
            .chain(ACTIVE.iter().copied().filter(|p| Some(*p) != preferred))
        {
            match self.stat(path).await {
                Ok(s) if s.regular() => return Ok((path, u32::try_from(s.size)?)),
                Ok(_) => bail!("{path} 不是普通文件"),
                Err(e) if matches!(e.downcast_ref::<GuestError>(), Some(GuestError(-2))) => (),
                Err(e) => return Err(e),
            }
        }
        bail!("固件没有可读的活动日志")
    }

    async fn log_range(&mut self, path: &str, start: u32, end: u32) -> Result<Vec<u8>> {
        let mut data = Vec::with_capacity((end - start) as usize);
        let path = path_bytes(path)?;
        while data.len() < (end - start) as usize {
            let offset = start + data.len() as u32;
            let block = self.exchange(Op::Read, offset, &path).await?.data;
            ensure!(!block.is_empty(), "读取期间日志被截断");
            data.extend_from_slice(&block[..block.len().min((end - offset) as usize)]);
            if data.len() < (end - start) as usize {
                self.share_slot().await?;
            }
        }
        Ok(data)
    }

    pub(super) async fn log(
        &mut self,
        source: LogSource,
        previous: Option<&GuestLogCursor>,
    ) -> Result<GuestLog> {
        if matches!(
            self.session.device.guest_profile()?.log.reader,
            super::profile::LogReader::Ring
        ) {
            let data = self.kmsg().await?;
            return ring_lines(&self.boot, source, &data, previous);
        }
        let (path, end) = self.active_log(previous).await?;
        let boot = self.boot.clone();
        let candidate = previous.filter(|c| {
            c.boot == boot
                && c.path == path
                && c.offset <= end
                && end - c.offset <= WINDOW
                && c.tail <= c.offset.min(WINDOW)
        });
        let start = candidate.map_or_else(
            || end.saturating_sub(WINDOW),
            |c| c.offset.saturating_sub(OVERLAP.max(c.tail)),
        );
        let data = self.log_range(path, start, end).await?;
        if let Some(c) = candidate {
            let n = (c.offset - start) as usize;
            if anchor(&data[..n]) == c.anchor {
                return lines(path, &boot, source, start, Some((n, c)), &data, false);
            }
            let start = end.saturating_sub(WINDOW);
            let data = self.log_range(path, start, end).await?;
            return lines(path, &boot, source, start, None, &data, true);
        }
        lines(path, &boot, source, start, None, &data, previous.is_some())
    }
}

fn ring_position(data: &[u8], cursor: &GuestLogCursor) -> Option<usize> {
    let (snapshot, suffix) = cursor.anchor.split_once(':')?;
    let offset = cursor.offset as usize;
    // An intact prefix identifies the boundary even when every line is identical.
    if data.get(..offset).is_some_and(|p| digest(p) == snapshot) {
        return Some(offset);
    }
    // A moving ring can only shift the old boundary towards the beginning.
    // With multiple candidates, replay the snapshot and signal a gap.
    let mut matches = memchr::memchr_iter(b'\n', data)
        .map(|n| n + 1)
        .take_while(|&n| n < offset)
        .filter(|&n| anchor(&data[..n]) == suffix);
    let pos = matches.next()?;
    matches.next().is_none().then_some(pos)
}

fn ring_lines(
    boot: &str,
    source: LogSource,
    data: &[u8],
    previous: Option<&GuestLogCursor>,
) -> Result<GuestLog> {
    let end = memchr::memrchr(b'\n', data).map_or(0, |n| n + 1);
    let data = &data[..end];
    let resume = previous
        .filter(|c| c.boot == boot && c.path == SOURCE)
        .and_then(|c| {
            let skip = ring_position(data, c)?;
            (skip >= c.tail as usize).then_some((skip, c))
        });
    lines(
        SOURCE,
        boot,
        source,
        0,
        resume,
        data,
        previous.is_some() && resume.is_none(),
    )
}

fn lines(
    path: &str,
    boot: &str,
    source: LogSource,
    start: u32,
    resume: Option<(usize, &GuestLogCursor)>,
    data: &[u8],
    gap: bool,
) -> Result<GuestLog> {
    let (skip, replay) = resume.map_or((0, 0), |(n, c)| (n, c.tail as usize));
    let end = memchr::memrchr(b'\n', data).map_or(skip, |n| n + 1);
    ensure!(
        end >= skip && (end > skip || data.len() - skip < WINDOW as usize),
        "日志单行过长或续读位置无效"
    );
    let body = &data[skip - replay..end];
    let (entries, tail) = console::parse_from(body, source, usize::MAX, false, replay)
        .with_context(|| format!("解析日志 {path}"))?;
    Ok(GuestLog {
        cursor: GuestLogCursor {
            boot: boot.into(),
            path: path.into(),
            offset: start + end as u32,
            anchor: if path == SOURCE {
                format!("{}:{}", digest(&data[..end]), anchor(&data[..end]))
            } else {
                anchor(&data[..end])
            },
            tail: tail as u32,
        },
        entries,
        gap,
        truncated: start > 0 && skip == 0,
    })
}

impl Session {
    /// One bounded batch. The caller chooses when to sample again. The
    /// cursor does not keep the channel, task or instance alive.
    pub async fn read_log(
        &self,
        source: LogSource,
        lines: usize,
        errors_only: bool,
        previous: Option<&GuestLogCursor>,
    ) -> Result<LogBatch> {
        console::validate_lines(lines)?;
        // Acquire the kmsg snapshot lock before the mailbox so two concurrent
        // ring-log readers serialize cleanly while non-log Guest Tools calls
        // can still interleave via share_slot().
        let _kmsg_lock = if matches!(
            self.device.guest_profile()?.log.reader,
            super::profile::LogReader::Ring
        ) {
            let run = self.active()?;
            let wait = if previous.is_some() {
                super::STREAM_WAIT
            } else {
                super::SLOT_WAIT
            };
            let limit = Instant::now() + wait;
            let mut io = timeout_at(limit, ipc::open(&run, Request::LockKmsg))
                .await
                .context("连接模拟器管理进程超时")??;
            timeout_at(limit, ipc::response::<()>(&mut io))
                .await
                .map_err(|_| GuestError(-16))
                .context("另一客户端正在读取固件日志，请稍后重试")??;
            Some(io)
        } else {
            None
        };
        let mut client = if previous.is_some() {
            self.resume_stream().await?
        } else {
            self.guest().await?
        };
        let mut batch = client.log(source, previous).await?;
        if errors_only {
            batch.entries.retain(LogEntry::is_error);
        }
        if batch.entries.len() > lines {
            batch.truncated = true;
            batch.entries.drain(..batch.entries.len() - lines);
        }
        Ok(LogBatch {
            path: batch.cursor.path.clone(),
            live: true,
            entries: batch.entries,
            cursor: Some(batch.cursor),
            gap: batch.gap,
            truncated: batch.truncated,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_keeps_partial_utf8_and_does_not_repeat() -> Result<()> {
        let mut b = concat!(
            "[12/28 17:55:28] [54] [INFO] [ap] [qapp] one\n",
            "[12/28 17:55:29] [40] [ERROR] [ap] [AIOTJS] 文"
        )
        .as_bytes()
        .to_vec();
        b.pop();
        let first = ring_lines("id", LogSource::System, &b, None)?;
        assert_eq!(first.entries.len(), 1);
        b.extend([0x87, b'\n']);
        let second = ring_lines("id", LogSource::Quickapp, &b, Some(&first.cursor))?;
        assert_eq!(second.entries.len(), 1);
        assert_eq!(second.entries[0].message, "文");
        assert!(second.entries[0].is_error());
        assert!(!second.gap);
        let same = ring_lines("id", LogSource::System, &b, Some(&second.cursor))?;
        assert!(same.entries.is_empty() && !same.gap);
        b.extend_from_slice(b"[12/28 17:55:30] [40] [INFO] [ap] [quickapp] console\n");
        let info = ring_lines("id", LogSource::Quickapp, &b, Some(&same.cursor))?;
        assert!(!info.entries[0].is_error());
        b.extend_from_slice(b"Uncaught Error: example\n");
        let error = ring_lines("id", LogSource::Quickapp, &b, Some(&info.cursor))?;
        assert!(error.entries[0].is_error());
        assert_eq!(error.entries[0].message, "console\nUncaught Error: example");
        b.extend_from_slice(b"[12/28 17:55:31] [40] [INFO] [ap] [other] event\n");
        let mixed = ring_lines("id", LogSource::Quickapp, &b, Some(&info.cursor))?;
        assert_eq!(mixed.entries.len(), 1);
        assert_eq!(mixed.entries[0].message, error.entries[0].message);
        let next = ring_lines("id", LogSource::Quickapp, &b, Some(&error.cursor))?;
        assert!(next.entries.is_empty());
        Ok(())
    }

    #[test]
    fn moving_ring_marks_only_a_lost_position_or_new_boot() -> Result<()> {
        let ring = |n| {
            (n..n + 12)
                .map(|i| format!("[12/28 19:00:{i:02}] [1] [INFO] [ap] [quickapp] event-{i}\n"))
                .collect::<String>()
        };
        let before = ring_lines("a", LogSource::System, ring(0).as_bytes(), None)?;
        let next = ring_lines(
            "a",
            LogSource::System,
            &ring(2).as_bytes()[7..],
            Some(&before.cursor),
        )?;
        assert!(!next.gap);
        assert_eq!(next.entries.len(), 2);
        assert_eq!(next.entries[0].message, "event-12");
        assert!(
            ring_lines(
                "a",
                LogSource::System,
                ring(20).as_bytes(),
                Some(&before.cursor)
            )?
            .gap
        );
        assert!(
            ring_lines(
                "b",
                LogSource::System,
                ring(0).as_bytes(),
                Some(&before.cursor)
            )?
            .gap
        );
        Ok(())
    }

    #[test]
    fn saved_cursor_checks_absolute_offset_and_overlap() -> Result<()> {
        let mut data = b"[12/28 17:55:28] [54] [INFO] [ap] [qapp] one\npartial".to_vec();
        let batch = lines("log", "id", LogSource::System, 8192, None, &data, false)?;
        assert!(batch.truncated && !batch.gap);
        let end = data.len() - b"partial".len();
        assert_eq!(batch.cursor.offset, 8192 + end as u32);
        assert_eq!(anchor(&data[..end]), batch.cursor.anchor);
        data[end - 2] ^= 1;
        assert_ne!(anchor(&data[..end]), batch.cursor.anchor);
        Ok(())
    }
}
