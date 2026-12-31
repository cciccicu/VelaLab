//! On-demand observations. Status subscriptions never poll the guest or the radio.
use crate::{
    Device, DeviceConfig, Status,
    faults::FaultReport,
    guest::{GuestDiagnostics, GuestStorage, GuestTasks},
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::collections::BTreeMap;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Default, Debug)]
pub struct OverviewOptions {
    pub tasks: bool,
    pub registers: bool,
    pub gdb_script: bool,
    pub hour_cycle: bool,
    pub storage: Option<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct HostResources {
    pub pid: u32,
    pub rss_bytes: u64,
    /// Cumulative CPU time of all QEMU threads.
    pub cpu_ms: u64,
}

#[derive(Debug, Serialize)]
pub struct Overview {
    pub status: Status,
    pub gdb_script: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hour_cycle: Option<crate::HourCycle>,
    pub config: Option<DeviceConfig>,
    pub resources: Option<HostResources>,
    pub diagnostics: Option<GuestDiagnostics>,
    pub faults: Option<FaultReport>,
    pub tasks: Option<GuestTasks>,
    pub storage: Option<GuestStorage>,
    pub issues: BTreeMap<String, crate::OperationError>,
}

pub(crate) fn observe<T>(
    issues: &mut BTreeMap<String, crate::OperationError>,
    key: &str,
    result: Result<T>,
) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            issues.insert(key.into(), crate::OperationError::classify(&error));
            None
        }
    }
}

impl crate::Session {
    pub fn host_resources(&self) -> Result<HostResources> {
        let run = self.active()?;
        let pid = Pid::from_u32(run.pid);
        let mut sys = System::new()?;
        sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
        let process = sys
            .process(pid)
            .context("无法读取 QEMU 进程资源，进程可能已退出或当前环境无权查看")?;
        self.active()?;
        ensure!(
            process.start_time() == run.created as u64,
            crate::OperationError::changed()
        );
        Ok(HostResources {
            pid: run.pid,
            rss_bytes: process.memory(),
            cpu_ms: process.accumulated_cpu_time(),
        })
    }
}
impl Device {
    pub async fn overview(&self, options: OverviewOptions) -> Result<Overview> {
        let status = self.status().await?;
        let mut issues = BTreeMap::new();
        let config = observe(&mut issues, "config", self.config());
        let mut resources = None;
        let mut diagnostics = None;
        let mut gdb_script = None;
        let mut hour_cycle = None;
        let mut tasks = None;
        let mut storage = None;
        let faults = if status.session.is_some() {
            let report = self
                .fault_report(options.registers, Some(&mut issues))
                .await;
            observe(&mut issues, "faults", report)
        } else {
            None
        };
        let running = status.device.pid.is_some();
        let paused = status.probe.as_ref().is_some_and(crate::Probe::paused);
        if running {
            let session = self.bind_session(status.session.clone().context("运行实例缺少会话")?);
            resources = observe(&mut issues, "resources", session.host_resources());
            if options.gdb_script {
                gdb_script = observe(&mut issues, "gdb_script", session.gdb_script());
            }
            // Host observations work while paused. The guest cannot service requests.
            if !paused {
                if session.active()?.endpoints.guest_tools {
                    diagnostics = observe(&mut issues, "diagnostics", session.diagnostics().await);
                }
                if options.hour_cycle {
                    hour_cycle =
                        observe(&mut issues, "hour_cycle", session.hour_cycle().await).flatten();
                }
                if options.tasks {
                    tasks = observe(&mut issues, "tasks", session.tasks().await);
                }
                if let Some(path) = &options.storage {
                    storage = observe(&mut issues, "storage", session.storage(path).await);
                }
            }
            session.active()?;
        }
        if !running || paused {
            let unavailable = if running {
                crate::ErrorCode::Busy.with_message("设备已暂停，继续运行后可查询")
            } else {
                crate::OperationError::classify(&crate::InstanceError::NotRunning.into())
            };
            for (requested, key) in [
                (options.tasks, "tasks"),
                (options.storage.is_some(), "storage"),
                (options.registers && !running, "registers"),
                (options.gdb_script && !running, "gdb_script"),
                (options.hour_cycle, "hour_cycle"),
            ] {
                if requested {
                    issues.insert(key.into(), unavailable.clone());
                }
            }
        }
        Ok(Overview {
            status,
            gdb_script,
            hour_cycle,
            config,
            resources,
            diagnostics,
            faults,
            tasks,
            storage,
            issues,
        })
    }
}
