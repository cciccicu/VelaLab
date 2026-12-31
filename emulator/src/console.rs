//! Firmware log selection and parsing for live and saved records.
mod exfat;
mod nand;
pub(crate) mod navigation;

use crate::{Device, Storage, guest::GuestLogCursor};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs::File,
    io::{Read, Seek, SeekFrom},
};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum LogSource {
    /// 快应用 Console、运行时与 JS 异常
    Quickapp,
    /// 系统页面管理器、快应用状态和路由事件
    Navigation,
    /// 固件保存的全部系统日志
    System,
}

#[derive(Debug, Serialize)]
pub struct LogBatch {
    pub path: String,
    pub live: bool,
    pub entries: VecDeque<LogEntry>,
    pub cursor: Option<GuestLogCursor>,
    /// The previous position was lost or ambiguous. Entries may overlap the last batch.
    pub gap: bool,
    /// The read window or requested number of entries limited the result.
    pub truncated: bool,
}

#[derive(Debug, Serialize)]
pub struct LogEntry {
    pub time: String,
    pub task: i32,
    pub level: Option<String>,
    pub core: String,
    pub tag: Option<String>,
    pub message: String,
}

impl LogEntry {
    /// Severity belongs to the firmware. A JS traceback can arrive as INFO.
    pub fn is_error(&self) -> bool {
        matches!(
            self.level.as_deref(),
            Some("ERROR" | "ALERT" | "FATAL" | "CRIT" | "EMERG")
        ) || self.message.starts_with("[jse_dump_obj:")
            // S3/S4 QuickApp wraps exceptions thrown by lifecycle hooks
            // without an OS severity, followed by ordinary JS stack lines.
            || (self.tag.as_deref() == Some("quickapp")
                && self.message.trim_start().starts_with("===Error:==="))
            || [
                "Uncaught ",
                "Unhandled promise",
                "Assertion failed",
                "PANIC!!!",
                crate::faults::EXCEPTION,
            ]
            .iter()
            .any(|marker| self.message.contains(marker))
    }
}

const MAX_BYTES: usize = 16 << 20;

fn word(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap())
}

fn read_at(file: &mut File, pos: u64, buf: &mut [u8]) -> Result<()> {
    file.seek(SeekFrom::Start(pos))?;
    file.read_exact(buf)?;
    Ok(())
}

pub(crate) fn validate_lines(lines: usize) -> Result<()> {
    ensure!(
        (1..=500).contains(&lines),
        crate::ErrorCode::InvalidArgument.with_message("日志条数应在 1 到 500 之间")
    );
    Ok(())
}

impl Device {
    /// Continuations always require a live reader. A failed live read must
    /// never appear to succeed by returning an older snapshot.
    pub async fn read_log(
        &self,
        source: LogSource,
        lines: usize,
        errors_only: bool,
        previous: Option<&GuestLogCursor>,
    ) -> Result<LogBatch> {
        if let Some(run) = self.active_run()?
            && run.endpoints.guest.is_some()
        {
            return self
                .bind_session(run.session)
                .read_log(source, lines, errors_only, previous)
                .await;
        }
        validate_lines(lines)?;
        ensure!(
            previous.is_none(),
            crate::ErrorCode::SessionChanged.with_message("续读日志需要运行中的设备和调试服务")
        );
        let device = self.clone();
        tokio::task::spawn_blocking(move || device.saved_log(source, lines, errors_only)).await?
    }

    /// Snapshot in file order. A device clock adjustment can move timestamps backwards.
    fn saved_log(&self, source: LogSource, lines: usize, errors_only: bool) -> Result<LogBatch> {
        self.check_identity()?;
        let emmc = |base, partition, folder, name| {
            let path = format!("{partition}:/{folder}/{name}");
            let mut file = File::open(self.path.join("emmc.img"))?;
            let data = exfat::read(&mut file, base, partition, folder, name)
                .with_context(|| format!("读取固件日志 {path} 失败"))?;
            Ok::<_, anyhow::Error>((path, data))
        };
        let (path, data) = match self.model.storage {
            Storage::Yaffs { .. } | Storage::IndexedYaffs { .. } | Storage::Resource { .. } => {
                let layout = crate::provision::nand::installed(&self.path, self.model.storage)?;
                let mut file = File::open(self.path.join("nand.img"))?;
                (
                    "/data/log/tmp.log".into(),
                    nand::read(&mut file, layout.data)
                        .context("读取固件日志 /data/log/tmp.log 失败")?,
                )
            }
            Storage::XringEmmc { .. } => {
                let board = self.model.xring.as_ref().context("缺少玄戒分区表")?;
                if board.writable_mib.iter().any(|&(p, _)| p == "ramlog") {
                    emmc(crate::xring::RPMB, "ramlog", "offlinelog", "tmp.log")?
                } else {
                    emmc(crate::xring::RPMB, "user_data", "log", "last.log")?
                }
            }
            Storage::DualNorEmmc { log_partition, .. } => {
                emmc(0, log_partition, "offlinelog", "tmp.log")?
            }
            Storage::Emmc { .. } => emmc(0, "userlog", "offlinelog", "tmp.log")?,
        };
        let mut entries = parse(&data, source, lines + 1, errors_only)?;
        let truncated = entries.len() > lines;
        if truncated {
            entries.pop_front();
        }
        Ok(LogBatch {
            path,
            live: false,
            entries,
            cursor: None,
            gap: false,
            truncated,
        })
    }
}

fn field(line: &str) -> Option<(&str, &str)> {
    let (value, rest) = line.strip_prefix('[')?.split_once(']')?;
    Some((value.trim(), rest.strip_prefix(' ').unwrap_or(rest)))
}

fn token(line: &str) -> Option<(&str, &str)> {
    line.trim_start().split_once(' ')
}

fn header(line: &str) -> Option<LogEntry> {
    let (time, task, level, core, rest) = if line.starts_with('[') {
        let (time, rest) = field(line)?;
        let (task, rest) = field(rest)?;
        let (first, rest) = field(rest)?;
        // Older builds omit severity between the task number and CPU name.
        if matches!(
            first,
            "DEBUG" | "INFO" | "WARN" | "ERROR" | "FATAL" | "ALERT" | "NOTICE" | "CRIT" | "EMERG"
        ) {
            let (core, rest) = field(rest)?;
            (time, task, Some(first.to_owned()), core, rest)
        } else {
            (time, task, None, first, rest)
        }
    } else {
        // Watch S5 also uses "MM/DD HH:MM:SS.ffffff  PID CPU [tag] message".
        let (date, rest) = token(line)?;
        let (clock, rest) = token(rest)?;
        let time = line.trim_start().get(..date.len() + 1 + clock.len())?;
        let (task, rest) = token(rest)?;
        let (core, rest) = token(rest)?;
        (time, task, None, core, rest)
    };
    // The TEE can emit negative clock fields before its clock has been set.
    if !time.contains('/') || !time.contains(' ') || time.matches(':').count() != 2 {
        return None;
    }
    let (tag, message) = match field(rest) {
        Some((tag, msg)) if !tag.contains('[') => {
            (Some(tag.to_owned()), msg.strip_prefix(": ").unwrap_or(msg))
        }
        _ => (None, rest),
    };
    Some(LogEntry {
        time: time.into(),
        task: task.parse().ok()?,
        level,
        core: core.into(),
        tag,
        message: message.into(),
    })
}

pub(crate) fn parse(
    data: &[u8],
    source: LogSource,
    limit: usize,
    errors_only: bool,
) -> Result<VecDeque<LogEntry>> {
    Ok(parse_from(data, source, limit, errors_only, 0)?.0)
}

/// The live reader replays the last record as context. Emit it only if
/// another line extended it. Return its byte length for the next read.
pub(crate) fn parse_from(
    data: &[u8],
    source: LogSource,
    limit: usize,
    errors_only: bool,
    replay: usize,
) -> Result<(VecDeque<LogEntry>, usize)> {
    let mut entries = VecDeque::<LogEntry>::new();
    let mut recognized = false;
    let mut current: Option<LogEntry> = None;
    let mut offset = 0;
    let mut last_header = 0;
    let mut changed = false;
    // A continuation line can identify an exception in an INFO entry.
    // Filter complete entries before applying the requested tail length.
    let mut finish = |entry: Option<LogEntry>| {
        if let Some(entry) = entry.filter(|e| !errors_only || e.is_error()) {
            if entries.len() == limit {
                entries.pop_front();
            }
            entries.push_back(entry);
        }
    };
    // Count original bytes even when a damaged UTF-8 sequence is replaced.
    for bytes in data.split_inclusive(|&b| b == b'\n') {
        let start = offset;
        offset += bytes.len();
        let text = String::from_utf8_lossy(bytes);
        let line = text.trim_end_matches(['\r', '\n']);
        if let Some(entry) = header(line) {
            recognized = true;
            if let Some(error) = current.as_mut()
                && entry.tag.as_deref() == Some("AIOTJS")
                && let Some((origin, frame)) = field(&entry.message)
                && origin.starts_with("jse_dump_obj:")
                && frame.trim_start().starts_with("at ")
                && error.tag == entry.tag
                && error.task == entry.task
                && error.core == entry.core
                && error.message.starts_with("[jse_dump_obj:")
            {
                error.message.push('\n');
                error.message.push_str(frame);
                changed |= start >= replay;
                continue;
            }
            if changed {
                finish(current.take());
            }
            last_header = start;
            changed = start >= replay;
            let keep = match source {
                LogSource::System => true,
                LogSource::Quickapp => {
                    matches!(entry.tag.as_deref(), Some("quickapp" | "AIOTJS" | "qapp"))
                }
                LogSource::Navigation => navigation::includes(&entry),
            };
            current = keep.then_some(entry);
        } else if let Some(entry) = &mut current
            && !line.is_empty()
        {
            // A JS backtrace can have several unprefixed lines.
            entry.message.push('\n');
            entry.message.push_str(line);
            changed |= start >= replay;
        }
    }
    if changed {
        finish(current);
    }
    ensure!(recognized || data.is_empty(), "未识别出固件日志格式");
    Ok((entries, data.len() - last_header))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifecycle_error_keeps_location_and_native_frames_across_cursor() -> Result<()> {
        let prefix = concat!(
            "[12/29 14:05:45] [103] [ap] [quickapp] ===Error:=== page's lifecycle hook ",
            "function onShow executed error:  TypeError: not a function\n",
        );
        let frames = concat!(
            "    at start (@aiot/index:204)\n",
            "    at apply (native)\n",
            "    at onShow (pages/index.js:220:8)\n",
        );
        let log = format!(
            "{prefix}{frames}[12/29 14:05:46] [103] [INFO] [ap] [quickapp] normal\n\
             [12/29 14:05:47] [42] [ap] [other] ===Error:=== example\n"
        );
        let first = parse(prefix.as_bytes(), LogSource::Quickapp, 1, true)?;
        assert_eq!(first.len(), 1);
        let (next, _) = parse_from(log.as_bytes(), LogSource::System, 1, true, prefix.len())?;
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].task, 103);
        assert_eq!(next[0].level, None);
        assert_eq!(
            next[0].message,
            format!("{}\n{}", first[0].message, frames.trim_end())
        );
        let done = parse_from(
            log.as_bytes(),
            LogSource::Quickapp,
            3,
            true,
            prefix.len() + frames.len(),
        )?;
        assert!(done.0.is_empty());
        Ok(())
    }
}
