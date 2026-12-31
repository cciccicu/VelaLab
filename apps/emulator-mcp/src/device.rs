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
    /// 暂停本次运行。宿主上的等待期限继续计时。
    Pause {},
    /// 继续本次已暂停的运行。
    Resume {},
    Start {
        #[serde(default = "wait_for_boot")]
        wait: bool,
        /// 仅 wait 为 true 时可指定，超时后后台继续启动。
        #[schemars(range(min = 1))]
        timeout_seconds: Option<u64>,
        /// 仅本次开放 GDB 和串口。配合已启用的调试服务可使用 device_shell 和读写系统设置。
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
        /// 仅本次开放调试端口。重启后需要 Shell 或读写系统设置时仍须传 true。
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
    HourCycle,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct StatusQuery {
    instance: String,
    /// 额外查询任务表、寄存器、调试连接或设备 12/24 小时时制。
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
    /// 消息包含的文字。与 tag 一起在最近 500 条指定来源的记录中筛选。
    contains: Option<String>,
    /// 精确匹配固件标签，例如 quickapp 只看该标签的 Console，AIOTJS 查看框架。
    tag: Option<String>,
    /// 附带每条记录的任务、处理器及日志路径。
    #[serde(default)]
    details: bool,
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
    /// 开机、停机、重启、暂停或继续。默认等待固件就绪，自动连接并校时一次，超时仍在后台启动。使用 Shell 或读写系统设置需启用调试服务并在本次启动传 debug:true。
    #[tool(annotations(destructive_hint = true))]
    async fn device_lifecycle(
        &self,
        Parameters(p): Parameters<DeviceAction<Lifecycle>>,
    ) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            match p.action {
                Lifecycle::Pause {} => {
                    Ok(json!({"paused":true,"changed":d.session()?.pause().await?}))
                }
                Lifecycle::Resume {} => {
                    Ok(json!({"paused":false,"changed":d.session()?.resume().await?}))
                }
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

    /// 查看运行、屏幕、蓝牙、校时、资源和故障摘要。running 为 false 时 session 和故障记录属于上次运行。config 是保存的配置，debug 表示本次调试端口是否开放。缺失原因见 issues。
    #[tool(annotations(read_only_hint = true))]
    async fn device_status(&self, Parameters(p): Parameters<StatusQuery>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            let with_storage = p.storage.is_some();
            let view = d
                .overview(emulator::OverviewOptions {
                    tasks: p.include.contains(&Detail::Tasks),
                    registers: p.include.contains(&Detail::Registers),
                    hour_cycle: p.include.contains(&Detail::HourCycle),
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
            if p.include.contains(&Detail::HourCycle) {
                out["hour_cycle"] = json!(view.hour_cycle.map(u8::from));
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
            let mut issues = view.issues;
            if let Some(error) = issues.remove("gdb_script") {
                issues.insert("debug_connection".into(), error);
            }
            out["issues"] = json!(issues);
            Ok(out)
        })
        .await
    }

    /// 默认读取最近一次运行的串口、模拟器和蓝牙日志，running 为 false 表示历史记录。指定 source 读取分类日志，live 为 true 时可用 cursor 续读，留意 gap 和 truncated。
    #[tool(annotations(read_only_hint = true))]
    async fn device_logs(&self, Parameters(p): Parameters<Logs>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            if let Some(source) = p.source {
                anyhow::ensure!(
                    (1..=500).contains(&p.lines),
                    emulator::ErrorCode::InvalidArgument.with_message("日志条数应在 1 到 500 之间")
                );
                let count = if p.contains.is_some() || p.tag.is_some() {
                    500
                } else {
                    p.lines
                };
                let mut log = d
                    .read_log(source, count, p.errors_only, p.cursor.as_ref())
                    .await?;
                log.entries.retain(|e| {
                    p.contains.as_ref().is_none_or(|q| e.message.contains(q))
                        && p.tag.as_ref().is_none_or(|t| e.tag.as_ref() == Some(t))
                });
                if log.entries.len() > p.lines {
                    log.entries.drain(..log.entries.len() - p.lines);
                    log.truncated = true;
                }
                let mut out = serde_json::to_value(log)?;
                if !p.details {
                    let obj = out.as_object_mut().unwrap();
                    obj.remove("path");
                    for item in obj["entries"].as_array_mut().unwrap() {
                        item.as_object_mut().unwrap().retain(|key, value| {
                            !value.is_null() && key != "task" && key != "core"
                        });
                    }
                }
                out["source"] = json!(source);
                return Ok(out);
            }
            anyhow::ensure!(
                p.cursor.is_none()
                    && !p.errors_only
                    && p.contains.is_none()
                    && p.tag.is_none()
                    && !p.details,
                emulator::ErrorCode::InvalidArgument
                    .with_message("续读、详情或筛选日志需要指定 source")
            );
            tokio::task::spawn_blocking(move || {
                let logs = d.logs(p.lines)?;
                Ok(json!({"session":logs.session,"running":logs.running,
                    "firmware":logs.uart,"emulator":logs.qemu,"bluetooth":logs.companion}))
            })
            .await?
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
