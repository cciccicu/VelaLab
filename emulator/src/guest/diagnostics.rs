//! Scheduled samples from the live VFS. A PID can disappear between
//! enumeration and reading its reports. Keep that distinct from a link error.
use super::{Client, Device, GuestError, GuestInfo, Op, files::path_bytes, word};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::time::Duration;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct GuestTask {
    pub pid: u32,
    pub group: Option<u32>,
    pub name: String,
    pub state: String,
    pub priority: String,
    #[serde(flatten)]
    pub usage: GuestUsage,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct GuestUsage {
    pub cpu_load: Option<String>,
    pub stack_used_bytes: Option<u32>,
    pub stack_bytes: Option<u32>,
    /// Whether the reported usable stack lies entirely in the service's
    /// work RAM. Never infer the allocation from the task name.
    pub stack_in_extension: Option<bool>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct GuestTasks {
    pub entries: Vec<GuestTask>,
    pub missing: Vec<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct GuestHeap {
    pub name: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub free_bytes: u64,
    pub largest_free_bytes: u64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct GuestStorage {
    pub path: String,
    pub fs_type: u32,
    pub block_bytes: u32,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub available_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct GuestPreferences {
    pub locale: Option<String>,
    /// Persisted firmware settings. The live local clock may lag a change.
    pub time_zone: Option<String>,
    pub time_zone_offset: Option<i32>,
    pub tutorial: Option<bool>,
    pub setup_errno: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct GuestDiagnostics {
    #[serde(flatten)]
    pub preferences: GuestPreferences,
    pub info: GuestInfo,
    pub kernel: String,
    pub cpu_load: Option<String>,
    pub service: GuestUsage,
    pub heaps: Vec<GuestHeap>,
    pub host_time_ms: i64,
    pub qemu_pid: u32,
    pub qemu_rss_bytes: u64,
    /// Cumulative CPU time of the host process across all its threads.
    pub qemu_cpu_ms: u64,
}

fn line(text: &str) -> Result<String> {
    let text = text.trim();
    ensure!(
        !text.is_empty() && !text.chars().any(char::is_control),
        "设备报告字段无效"
    );
    Ok(text.to_owned())
}

fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(label, _)| label.trim() == key)
        .map(|(_, s)| s.trim())
}

fn heaps(text: &str) -> Result<Vec<GuestHeap>> {
    let mut lines = text.lines().filter(|row| !row.trim().is_empty());
    let header: Vec<_> = lines
        .next()
        .context("设备内存报告为空")?
        .split_whitespace()
        .collect();
    ensure!(
        header.starts_with(&["total", "used", "free"]),
        "未知的内存报告列"
    );
    let largest = header
        .iter()
        .position(|&k| matches!(k, "largest" | "maxfree"))
        .context("缺少最大空闲块列")?;
    let mut heaps = Vec::new();
    for row in lines {
        // Vela reports either "name: total used ..." or "... nfree name".
        let (name, columns) = if header.last() == Some(&"name") {
            let mut fields = row.split_whitespace();
            let values = fields.by_ref().take(header.len() - 1).collect::<Vec<_>>();
            (fields.collect::<Vec<_>>().join(" "), values)
        } else {
            let (name, fields) = row.split_once(':').context("设备内存池缺少名称")?;
            (name.into(), fields.split_whitespace().collect())
        };
        ensure!(columns.len() > largest, "设备内存报告缺少数据");
        heaps.push(GuestHeap {
            name: line(&name)?,
            total_bytes: columns[0].parse()?,
            used_bytes: columns[1].parse()?,
            free_bytes: columns[2].parse()?,
            largest_free_bytes: columns[largest].parse()?,
        });
    }
    ensure!(!heaps.is_empty(), "设备内存池为空");
    Ok(heaps)
}

type Report = Result<String, GuestError>;

fn reports(mut buf: &[u8], count: usize) -> Result<Vec<Report>> {
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        ensure!(buf.len() >= 4, "设备报告头缺失");
        let len = word(buf, 0) as i32;
        buf = &buf[4..];
        if len < 0 {
            out.push(Err(GuestError(len)));
        } else {
            let (part, rest) = buf.split_at_checked(len as usize).context("设备报告截断")?;
            out.push(Ok(std::str::from_utf8(part)?.to_owned()));
            buf = rest;
        }
    }
    ensure!(buf.is_empty(), "设备报告含多余数据");
    Ok(out)
}

fn optional(report: &Report) -> Result<Option<&str>> {
    match report {
        Ok(s) => Ok(Some(s)),
        Err(GuestError(-2 | -38)) => Ok(None),
        Err(e) => Err(GuestError(e.0).into()),
    }
}

impl GuestUsage {
    fn parse(load: &Report, stack: &Report, ram: u32) -> Result<Self> {
        let stack = optional(stack)?.unwrap_or_default();
        let stack_bytes: Option<u32> = field(stack, "StackSize").map(str::parse).transpose()?;
        let stack_in_extension = field(stack, "StackBase")
            .and_then(|s| s.strip_prefix("0x"))
            .and_then(|s| u32::from_str_radix(s, 16).ok())
            .zip(stack_bytes)
            .map(|(start, len)| {
                start >= ram + 0x5000
                    && len > 0
                    && start
                        .checked_add(len)
                        .is_some_and(|end| end <= ram + 0x7000)
            });
        Ok(Self {
            cpu_load: optional(load)?.map(line).transpose()?,
            stack_bytes,
            stack_used_bytes: field(stack, "StackUsed").map(str::parse).transpose()?,
            stack_in_extension,
        })
    }
}

impl GuestTask {
    fn parse(pid: u32, batch: &[Report], ram: u32) -> Result<Option<Self>> {
        let Some(status) = optional(&batch[0])? else {
            return Ok(None);
        };
        Ok(Some(Self {
            pid,
            group: field(status, "Group").map(str::parse).transpose()?,
            name: line(field(status, "Name").context("缺少任务名")?)?,
            state: line(field(status, "State").context("缺少任务状态")?)?,
            priority: line(field(status, "Priority").context("缺少任务优先级")?)?,
            usage: GuestUsage::parse(&batch[1], &batch[2], ram)?,
        }))
    }
}

impl Client {
    pub(super) async fn preferences(&mut self, limit: Duration) -> Result<GuestPreferences> {
        let prefs = self.exchange_for(Op::Settings, 0, &[], limit).await?;
        let fields: Vec<_> = std::str::from_utf8(&prefs)?.split('\0').collect();
        let [locale, guide, zone, offset] = fields[..] else {
            anyhow::bail!("系统设置格式无效")
        };
        let tutorial = match guide {
            "false" | "0" => Some(false),
            "true" | "1" => Some(true),
            _ => None,
        };
        Ok(GuestPreferences {
            locale: (!locale.is_empty()).then(|| line(locale)).transpose()?,
            time_zone: (!zone.is_empty()).then(|| line(zone)).transpose()?,
            time_zone_offset: (!offset.is_empty()).then(|| offset.parse()).transpose()?,
            tutorial,
            setup_errno: (self.reply_arg != 0).then_some(self.reply_arg),
        })
    }

    async fn reports(&mut self, paths: &[impl AsRef<str>]) -> Result<Vec<Report>> {
        let mut bytes = vec![];
        for path in paths {
            bytes.extend(path_bytes(path.as_ref())?);
        }
        ensure!(bytes.len() <= 512, "设备报告请求过长");
        let body = self.exchange(Op::Reports, 0, &bytes).await?;
        reports(&body, paths.len())
    }

    async fn pids(&mut self) -> Result<Vec<u32>> {
        let mut ids: Vec<u32> = self
            .list("/proc")
            .await?
            .into_iter()
            .filter_map(|e| e.name.parse().ok())
            .collect();
        ids.sort_unstable();
        ensure!(!ids.is_empty(), "固件未提供任务表");
        Ok(ids)
    }

    // status.Name can be truncated. Match argv[0] exactly without
    // exporting command arguments or mistaking a common prefix for an app.
    pub(super) async fn processes(&mut self) -> Result<Vec<(u32, String)>> {
        let mut out = Vec::new();
        for chunk in self.pids().await?.chunks(16) {
            let paths: Vec<_> = chunk
                .iter()
                .map(|pid| format!("/proc/{pid}/cmdline"))
                .collect();
            for (&pid, report) in chunk.iter().zip(self.reports(&paths).await?) {
                let cmd = match report {
                    Ok(cmd) => cmd,
                    Err(GuestError(-2)) => continue,
                    Err(e) => return Err(e).with_context(|| format!("读取任务 {pid} 的完整名称")),
                };
                if let Some(name) = cmd
                    .split([' ', '\0', '\n', '\r', '\t'])
                    .next()
                    .filter(|s| !s.is_empty())
                {
                    out.push((pid, name.to_owned()));
                }
            }
        }
        ensure!(!out.is_empty(), "固件未提供完整任务名称");
        Ok(out)
    }

    pub(super) async fn tasks(&mut self) -> Result<GuestTasks> {
        let ram = self.device.guest_profile()?.layout.ram;
        let ids = self.pids().await?;
        let mut entries = Vec::with_capacity(ids.len());
        let mut missing = Vec::new();
        // Even ten-digit PIDs fit in the 512-byte path buffer, and a
        // small batch lets the scheduler serve other tasks during a scan.
        for chunk in ids.chunks(6) {
            let paths = chunk
                .iter()
                .flat_map(|id| ["status", "loadavg", "stack"].map(|f| format!("/proc/{id}/{f}")))
                .collect::<Vec<_>>();
            let records = self.reports(&paths).await?;
            for (&id, batch) in chunk.iter().zip(records.chunks_exact(3)) {
                match GuestTask::parse(id, batch, ram)
                    .with_context(|| format!("解析设备任务 {id}"))?
                {
                    Some(task) => entries.push(task),
                    None => missing.push(id),
                }
            }
        }
        ensure!(!entries.is_empty(), "没有可读的设备任务报告");
        Ok(GuestTasks { entries, missing })
    }
}

impl Device {
    pub async fn guest_tasks(&self) -> Result<GuestTasks> {
        self.guest().await?.tasks().await
    }

    pub async fn guest_diagnostics(&self) -> Result<GuestDiagnostics> {
        let run = self.active()?;
        let (mut client, hello) = self.greeting(getrandom::u32()?, super::SLOT_WAIT).await?;
        let host_time_ms = chrono::Utc::now().timestamp_millis();
        // /proc/self is evaluated in the native service, not a shell.
        // Sample its load before collecting the larger heap report or
        // enumerating other tasks, on the same frame as the system load.
        let [cpu, load, stack, version, mem]: [Report; 5] = client
            .reports(&[
                "/proc/cpuload",
                "/proc/self/loadavg",
                "/proc/self/stack",
                "/proc/version",
                "/proc/meminfo",
            ])
            .await?
            .try_into()
            .unwrap();
        let preferences = client.preferences(Duration::from_secs(12)).await?;
        let pid = Pid::from_u32(run.pid);
        let mut sys = System::new()?;
        sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
        let process = sys.process(pid).context("QEMU 已退出")?;
        self.active_in(&run.session)?;
        ensure!(
            process.start_time() == run.created as u64,
            crate::WorkerError::changed()
        );
        Ok(GuestDiagnostics {
            preferences,
            info: self.info_from_reply(&hello)?,
            kernel: line(&version?)?,
            cpu_load: optional(&cpu)?.map(line).transpose()?,
            service: GuestUsage::parse(&load, &stack, self.guest_profile()?.layout.ram)?,
            heaps: heaps(&mem?)?,
            host_time_ms,
            qemu_pid: run.pid,
            qemu_rss_bytes: process.memory(),
            qemu_cpu_ms: process.accumulated_cpu_time(),
        })
    }

    pub async fn guest_storage(&self, path: &str) -> Result<GuestStorage> {
        self.guest().await?.storage(path).await
    }
}

impl Client {
    pub(super) async fn storage(&mut self, path: &str) -> Result<GuestStorage> {
        let b = self.exchange(Op::Storage, 0, &path_bytes(path)?).await?;
        ensure!(b.len() == 40, "设备存储报告格式无效");
        let block_bytes = word(&b, 2);
        let bytes = |i: usize| -> Result<u64> {
            u64::from_le_bytes(b[i..i + 8].try_into()?)
                .checked_mul(block_bytes as u64)
                .context("设备存储容量溢出")
        };
        Ok(GuestStorage {
            path: path.into(),
            fs_type: word(&b, 0),
            block_bytes,
            total_bytes: bytes(16)?,
            free_bytes: bytes(24)?,
            available_bytes: bytes(32)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_heap_columns_by_name() -> Result<()> {
        let first = "total used free largest nused nfree\nKmem: 4096 1000 3096 1200 1 4\n";
        let last = "total used free maxused maxfree nused nfree name\n4096 1000 3096 1400 1200 1 4 GImageCache[42  ]\n";
        assert_eq!(heaps(first)?[0].largest_free_bytes, 1200);
        assert_eq!(heaps(last)?[0].largest_free_bytes, 1200);
        assert!(heaps("total used\n12 34\n").is_err());
        Ok(())
    }

    #[test]
    fn missing_pid_does_not_hide_bad_frames() -> Result<()> {
        let data = [(-2_i32).to_le_bytes(); 3].concat();
        assert!(GuestTask::parse(7, &reports(&data, 3)?, 0x2a000000)?.is_none());
        assert!(reports(&data, 2).is_err());
        assert!(reports(&data[1..], 3).is_err());
        let task = GuestTask::parse(
            17,
            &[
                Ok("Name: velalab\nPriority: 101\nState: Running\nGroup: 17\n".into()),
                Ok(" 0.2%\n".into()),
                Ok("StackAlloc: private\nStackSize: 6104\nStackUsed: 1024".into()),
            ],
            0x2a000000,
        )?
        .unwrap();
        assert_eq!(task.usage.stack_bytes, Some(6104));
        assert_eq!(task.usage.stack_in_extension, None);
        assert!(!serde_json::to_string(&task)?.contains("private"));
        Ok(())
    }

    #[test]
    fn stack_location_requires_the_full_reported_range() -> Result<()> {
        let sample = |base: &str, size: u32| {
            GuestUsage::parse(
                &Err(GuestError(-2)),
                &Ok(format!("StackBase: {base}\nStackSize: {size}")),
                0x2a000000,
            )
        };
        assert_eq!(sample("0x2a005828", 6104)?.stack_in_extension, Some(true));
        assert_eq!(sample("0x2a005828", 6105)?.stack_in_extension, Some(false));
        assert_eq!(sample("0xffffffff", 1024)?.stack_in_extension, Some(false));
        assert_eq!(sample("unavailable", 1024)?.stack_in_extension, None);
        Ok(())
    }
}
