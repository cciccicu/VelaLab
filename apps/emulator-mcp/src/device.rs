//! Session lifecycle, aggregated state and logs.
use crate::{DeviceAction, Server, instances};
use anyhow::Result;
use emulator::{Started, Status};
use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::time::Duration;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Instance {
    instance: String,
}

fn wait_for_boot() -> bool {
    true
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Lifecycle {
    Start {
        #[serde(default = "wait_for_boot")]
        wait: bool,
        /// 仅 wait 为 true 时可指定，超时后后台继续启动。
        #[schemars(range(min = 1))]
        timeout_seconds: Option<u64>,
        /// 仅本次启动开放本地调试端口，允许已启用调试服务的设备使用 Shell。
        #[serde(default)]
        debug: bool,
    },
    /// 停止设备，保留存档。
    Stop {
        #[serde(default)]
        force: bool,
    },
    Restart {
        #[serde(default)]
        force: bool,
        #[serde(default = "wait_for_boot")]
        wait: bool,
        #[schemars(range(min = 1))]
        timeout_seconds: Option<u64>,
        #[serde(default)]
        debug: bool,
    },
}

fn start_options(wait: bool, timeout_seconds: Option<u64>, debug: bool) -> emulator::StartOptions {
    emulator::StartOptions {
        wait,
        wait_timeout: timeout_seconds.map(Duration::from_secs),
        debug,
    }
}

#[derive(Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Detail {
    Tasks,
    Registers,
    DebugConnection,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct StatusQuery {
    instance: String,
    /// 额外查询任务表、寄存器、调试连接。
    #[serde(default)]
    include: Vec<Detail>,
    /// 额外查询的挂载点，如 /data。
    storage: Option<String>,
}

fn default_lines() -> usize {
    40
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Logs {
    instance: String,
    /// quickapp 读取 Console、JS 异常及调用栈，navigation 读取系统视图、应用状态与路由事件，system 读取全部系统日志。省略时返回串口、模拟器和蓝牙输出。
    source: Option<emulator::LogSource>,
    #[serde(default = "default_lines")]
    #[schemars(range(min = 1, max = 500))]
    lines: usize,
    /// 指定 source 时，仅保留固件错误、断言和 JS 异常
    #[serde(default)]
    errors_only: bool,
    /// 上次实时读取返回的 cursor。续读时保持 source 不变。
    cursor: Option<emulator::guest::GuestLogCursor>,
}

fn started(result: Started) -> Result<Value> {
    let mut out = status(&result.status)?;
    if let Some(prefs) = result.guest_preferences {
        out["preferences"] = json!(prefs);
    }
    Ok(out)
}

fn status(s: &Status) -> Result<Value> {
    let mut out = instances::summary(&s.device)?;
    out["instance_id"] = json!(s.device.instance_id);
    out["session"] = json!(s.session);
    out["debug"] = json!(s.debug.is_some());
    out["boot"] = json!(s.boot);
    out["boot_generation"] = json!(s.boot_generation);
    out["bluetooth"] = json!(s.bluetooth);
    if let Some(error) = &s.worker_error {
        out["worker_error"] = json!(error);
    }
    out["screen_state"] = json!(s.probe.as_ref().map(emulator::Probe::screen_state));
    out["qmp"] = json!(s.probe.as_ref().map(|p| &p.qmp));
    out["time_sent"] = json!(s.time_sent);
    if let Some(error) = &s.clock_error {
        out["clock_error"] = json!(error);
    }
    if let Some(error) = &s.qmp_error {
        out["qmp_error"] = json!(error);
    }
    if let Some(exit) = &s.exit {
        out["exit"] = json!(exit);
    }
    Ok(out)
}

#[tool_router(router = device_tools, vis = "pub(super)")]
impl Server {
    /// 开机、停机或重启。开机或重启默认等待固件就绪，自动连接并校时一次。超时不停止启动，失联时可强制停机。
    #[tool(annotations(destructive_hint = true))]
    async fn device_lifecycle(
        &self,
        Parameters(p): Parameters<DeviceAction<Lifecycle>>,
    ) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            match p.action {
                Lifecycle::Start {
                    wait,
                    timeout_seconds,
                    debug,
                } => started(d.start(start_options(wait, timeout_seconds, debug)).await?),
                Lifecycle::Restart {
                    wait,
                    timeout_seconds,
                    debug,
                    force,
                } => started(
                    d.restart(force, start_options(wait, timeout_seconds, debug))
                        .await?,
                ),
                Lifecycle::Stop { force } => {
                    let stopped = d.stop(force).await?;
                    Ok(json!({"stopped":stopped.stopped,"reason":stopped.reason}))
                }
            }
        })
        .await
    }

    /// 查看实例、固件、启动、显示、蓝牙、校时、调试配置、资源和故障摘要。无法读取的部分见 issues。
    #[tool(annotations(read_only_hint = true))]
    async fn device_status(&self, Parameters(p): Parameters<StatusQuery>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            let with_storage = p.storage.is_some();
            let view = d
                .overview(emulator::OverviewOptions {
                    tasks: p.include.contains(&Detail::Tasks),
                    registers: p.include.contains(&Detail::Registers),
                    storage: p.storage,
                    gdb_script: p.include.contains(&Detail::DebugConnection),
                })
                .await?;
            let mut out = status(&view.status)?;
            if p.include.contains(&Detail::DebugConnection) {
                out["debug_connection"] = json!(view.status.debug);
                if let Some(script) = view.gdb_script {
                    out["debug_connection"]["gdb_script"] = json!(script);
                }
            }
            out["config"] = json!(view.config);
            out["resources"] = json!(view.resources);
            out["diagnostics"] = json!(view.diagnostics);
            out["faults"] = json!(view.faults);
            if p.include.contains(&Detail::Tasks) {
                out["tasks"] = json!(view.tasks);
            }
            if with_storage {
                out["storage"] = json!(view.storage);
            }
            out["issues"] = json!(view.issues);
            Ok(out)
        })
        .await
    }

    /// 读取设备、模拟器和蓝牙日志，或指定 source 读取分类日志。实时记录用 cursor 续读，留意 gap、truncated。
    #[tool(annotations(read_only_hint = true))]
    async fn device_logs(&self, Parameters(p): Parameters<Logs>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            if let Some(source) = p.source {
                let log = d
                    .read_log(source, p.lines, p.errors_only, p.cursor.as_ref())
                    .await?;
                let mut out = serde_json::to_value(log)?;
                out["source"] = json!(source);
                return Ok(out);
            }
            anyhow::ensure!(
                p.cursor.is_none() && !p.errors_only,
                emulator::ErrorCode::InvalidArgument.with_message("续读或筛选错误需要指定 source")
            );
            let logs = tokio::task::spawn_blocking(move || d.logs(p.lines)).await??;
            Ok(json!({"firmware":logs.uart,"emulator":logs.qemu,"bluetooth":logs.companion}))
        })
        .await
    }

    /// 为快应用事件请求系统 INFO 日志。需开发初始化，每次开机只生效一次，部分固件会覆盖 DEBUG。
    /// requested 为 false 表示当前固件未配置日志级别控制。
    #[tool(annotations(destructive_hint = false))]
    async fn device_enable_app_events(
        &self,
        Parameters(p): Parameters<Instance>,
    ) -> CallToolResult {
        self.on_session(&p.instance, |d| async move {
            Ok(json!({"requested":d.enable_app_events().await?}))
        })
        .await
    }
}
