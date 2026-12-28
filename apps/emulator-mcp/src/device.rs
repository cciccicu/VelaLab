//! Live controls use the existing worker. Firmware commands never start an instance.
use crate::{Server, device_reply, error_response, instances};
use anyhow::Result;
use base64::{Engine, engine::general_purpose::STANDARD};
use emulator::{Button, Device, Status, parse_time};
use rmcp::{
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock},
    tool, tool_router,
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::time::{Duration, sleep, timeout};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Instance {
    pub instance: String,
}

fn wait_for_boot() -> bool {
    true
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Start {
    instance: String,
    /// 等到固件就绪。首次配对确认可在返回后操作。
    #[serde(default = "wait_for_boot")]
    wait: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Stop {
    instance: String,
    /// 仅在无响应时强制停止
    #[serde(default)]
    force: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Restart {
    instance: String,
    #[serde(default)]
    force: bool,
    #[serde(default = "wait_for_boot")]
    wait: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct StatusQuery {
    instance: String,
    /// 排障时附加进程、显示、硬件和退出详情
    #[serde(default)]
    diagnostics: bool,
}

fn default_lines() -> usize {
    40
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Logs {
    instance: String,
    /// quickapp 读取 Console、JS 异常及调用栈，system 读取全部系统日志。省略时返回串口、模拟器和蓝牙输出。
    source: Option<emulator::LogSource>,
    #[serde(default = "default_lines")]
    #[schemars(range(min = 1, max = 500))]
    lines: usize,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Screenshot {
    instance: String,
    /// 返回完整矩形画布，保留屏幕轮廓外的像素。
    #[serde(default)]
    raw: bool,
}

fn page_size() -> usize {
    100
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Tree {
    instance: String,
    /// 仅保留文本包含此字符串的控件
    text: Option<String>,
    /// 等待指定文本出现的最长毫秒数。默认 0 仅取一次。正数需要非空 text。
    #[serde(default)]
    timeout_ms: u32,
    /// 从匹配结果的第几项开始，首项为 0
    #[serde(default)]
    offset: usize,
    #[serde(default = "page_size")]
    #[schemars(range(min = 1))]
    limit: usize,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetTime {
    instance: String,
    /// HH:MM、YYYY-MM-DD HH:MM:SS 或带偏移的 RFC 3339。设备沿用宿主机时区。
    time: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetSensor {
    instance: String,
    /// 如 {"type":"acceleration","value":[0,0,1000]}。先用 device_sensors 查看此机型支持的输入。
    input: emulator::SensorInput,
}

#[derive(serde::Serialize, JsonSchema)]
pub(super) struct SensorReply {
    instance: String,
    inputs: emulator::SensorInputs,
}

fn press_duration() -> u32 {
    100
}
fn swipe_duration() -> u32 {
    300
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Input {
    Wake {},
    Tap {
        x: u16,
        y: u16,
        #[serde(default = "press_duration")]
        #[schemars(range(min = 1, max = 10000))]
        duration_ms: u32,
    },
    Swipe {
        x: u16,
        y: u16,
        to_x: u16,
        to_y: u16,
        #[serde(default = "swipe_duration")]
        #[schemars(range(min = 1, max = 10000))]
        duration_ms: u32,
    },
    Button {
        button: Button,
        #[serde(default = "press_duration")]
        #[schemars(range(min = 1, max = 10000))]
        duration_ms: u32,
    },
    Crown {
        /// 正数向下，负数向上，一次 1 到 64 步
        #[schemars(range(min=-64,max=64))]
        steps: i16,
    },
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Inputs {
    instance: String,
    /// 本次请求的点按和滑动允许经过屏幕轮廓外，坐标仍须在画布内。
    #[serde(default)]
    raw: bool,
    /// 按顺序发送，例如 [{"type":"tap","x":120,"y":210}]。需判断新画面时请分次调用。
    #[schemars(length(min = 1))]
    actions: Vec<Input>,
}

impl Input {
    async fn apply(self, d: &Device) -> Result<Value> {
        match self {
            Self::Wake {} => {
                let wake = d.wake().await?;
                Ok(json!({"type":"wake","panel_visible":wake.panel_visible}))
            }
            Self::Tap { x, y, duration_ms } => {
                d.tap([x, y], duration_ms).await?;
                Ok(json!({"type":"tap"}))
            }
            Self::Swipe {
                x,
                y,
                to_x,
                to_y,
                duration_ms,
            } => {
                d.swipe([x, y], [to_x, to_y], duration_ms).await?;
                Ok(json!({"type":"swipe"}))
            }
            Self::Button {
                button,
                duration_ms,
            } => {
                d.button(button, duration_ms).await?;
                Ok(json!({"type":"button"}))
            }
            Self::Crown { steps } => {
                d.crown(steps).await?;
                Ok(json!({"type":"crown"}))
            }
        }
    }
}

fn status(s: Status, diagnostics: bool) -> Result<Value> {
    let mut out = instances::summary(&s.device)?;
    out["boot"] = json!(s.boot);
    out["boot_generation"] = json!(s.boot_generation);
    out["bluetooth"] = json!(s.bluetooth);
    if let Some(error) = &s.worker_error {
        out["worker_error"] = json!(error);
    }
    out["panel_visible"] = json!(s.probe.as_ref().map(|p| p.panel_visible));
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
    if diagnostics {
        out["diagnostics"] = json!(s);
    }
    Ok(out)
}

impl Server {
    pub(super) async fn on_device<F: Future<Output = Result<Value>>>(
        &self,
        name: &str,
        operation: impl FnOnce(Device) -> F,
    ) -> CallToolResult {
        let result = match self.host.device(name) {
            Ok(device) => operation(device).await,
            Err(e) => Err(e),
        };
        device_reply(name, result, "device_operation_failed")
    }
}

#[tool_router(router = device_tools, vis = "pub(super)")]
impl Server {
    /// 启动实例，自动连接并校时一次。首次配对可能需要查看设备画面并确认。
    #[tool(annotations(destructive_hint = false))]
    async fn device_start(&self, Parameters(p): Parameters<Start>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            status(
                d.start(emulator::StartOptions {
                    wait: p.wait,
                    debug: false,
                })
                .await?,
                false,
            )
        })
        .await
    }

    /// 停止指定实例，保留存档。设备无响应时可强制停止。
    #[tool(annotations(destructive_hint = true))]
    async fn device_stop(&self, Parameters(p): Parameters<Stop>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            let stopped = d.stop(p.force).await?;
            Ok(json!({"instance":d.name(),"stopped":stopped.stopped,"reason":stopped.reason}))
        })
        .await
    }

    /// 保留存档重启，重新连接并校时。不会安装或激活模块。
    #[tool(annotations(destructive_hint = true))]
    async fn device_restart(&self, Parameters(p): Parameters<Restart>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            status(
                d.restart(
                    p.force,
                    emulator::StartOptions {
                        wait: p.wait,
                        debug: false,
                    },
                )
                .await?,
                false,
            )
        })
        .await
    }

    /// 分别查询进程、固件启动、屏幕、蓝牙和校时状态。time_sent 是最近发送的时间。
    #[tool(annotations(read_only_hint = true))]
    async fn device_status(&self, Parameters(p): Parameters<StatusQuery>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            status(d.status().await?, p.diagnostics)
        })
        .await
    }

    /// 读取日志，无需设备响应。快应用调试选 source=quickapp。固件写盘可能有延迟。
    #[tool(annotations(read_only_hint = true))]
    async fn device_logs(&self, Parameters(p): Parameters<Logs>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            if let Some(source) = p.source {
                let log = tokio::task::spawn_blocking(move || d.firmware_log(source, p.lines)).await??;
                return Ok(serde_json::to_value(log)?);
            }
            let logs = tokio::task::spawn_blocking(move || d.logs(p.lines)).await??;
            Ok(json!({"instance":logs.instance,"firmware":logs.uart,"emulator":logs.qemu,"bluetooth":logs.companion}))
        }).await
    }

    /// 获取设备实时 PNG 画面和尺寸。屏幕轮廓外默认透明，坐标与设备像素一致。熄屏时可用 device_input 唤醒。
    #[tool(annotations(read_only_hint = true))]
    async fn device_screenshot(&self, Parameters(p): Parameters<Screenshot>) -> CallToolResult {
        let shot = async {
            self.host
                .device(&p.instance)?
                .with_raw_screen(p.raw)
                .screenshot(None)
                .await
        }
        .await;
        match shot {
            Ok(shot) => {
                let mut result = CallToolResult::structured(json!(shot));
                result
                    .content
                    .push(ContentBlock::image(STANDARD.encode(&shot.png), "image/png"));
                result
            }
            Err(e) => device_reply(&p.instance, Err(e), "screenshot_failed"),
        }
    }

    /// 读取当前页面控件，可等待指定文本出现。bounds 为 [左,上,右,下] 像素，节点 ID 仅当次有效。
    #[tool(annotations(read_only_hint = true))]
    async fn device_widget_tree(&self, Parameters(p): Parameters<Tree>) -> CallToolResult {
        if p.limit == 0 || (p.timeout_ms > 0 && p.text.as_deref().is_none_or(str::is_empty)) {
            return device_reply(
                &p.instance,
                Err(anyhow::anyhow!("limit 必须为正数，等待时需指定非空 text")),
                "invalid_argument",
            );
        }
        let text = &p.text;
        let read = self.on_device(&p.instance, |d| async move {
            loop {
                let mut tree = d.inspect().await?;
                if let Some(text) = text {
                    tree.nodes.retain(|n| n.text.as_ref().is_some_and(|s| s.contains(text)));
                }
                let total = tree.nodes.len();
                if p.timeout_ms == 0 || total > 0 {
                    let nodes = tree.nodes.into_iter().skip(p.offset).take(p.limit).collect::<Vec<_>>();
                    let end = p.offset + nodes.len();
                    return Ok(json!({"instance":d.name(),"screen":tree.screen,"total":total,"offset":p.offset,
                        "next_offset":(end<total).then_some(end),"nodes":nodes}));
                }
                sleep(Duration::from_millis(150)).await;
            }
        });
        if p.timeout_ms == 0 {
            return read.await;
        }
        match timeout(Duration::from_millis(p.timeout_ms.into()), read).await {
            Ok(result) => result,
            Err(_) => CallToolResult::structured_error(json!({
                "error":"widget_timeout","instance":p.instance,"text":p.text,"timeout_ms":p.timeout_ms,
                "message":"在指定时间内未观测到匹配的控件"
            })),
        }
    }

    /// 顺序发送唤醒、点按、滑动、按键或表冠输入。触摸默认限于屏幕可视区域。失败即停，sent 表示已发送数量，画面变化需另查。
    #[tool(annotations(destructive_hint = false))]
    async fn device_input(&self, Parameters(p): Parameters<Inputs>) -> CallToolResult {
        if p.actions.is_empty() {
            return device_reply(
                &p.instance,
                Err(anyhow::anyhow!("至少指定一个输入动作")),
                "invalid_argument",
            );
        }
        let device = match self.host.device(&p.instance) {
            Ok(d) => d.with_raw_screen(p.raw),
            Err(e) => return device_reply(&p.instance, Err(e), "input_failed"),
        };
        let mut results = Vec::new();
        for action in p.actions {
            match action.apply(&device).await {
                Ok(step) => results.push(step),
                Err(e) => {
                    let mut error = error_response(e, "input_failed");
                    error["instance"] = json!(p.instance);
                    error["sent"] = json!(results.len());
                    error["failed_index"] = json!(results.len());
                    error["results"] = Value::Array(results);
                    return CallToolResult::structured_error(error);
                }
            }
        }
        CallToolResult::structured(
            json!({"instance":p.instance,"sent":results.len(),"results":results}),
        )
    }

    /// 读取模拟硬件的输入与采样计数。readings 为空表示仅支持电源与电量，baro_pa 为空时不支持气压。
    #[tool(annotations(read_only_hint = true))]
    async fn device_sensors(&self, Parameters(p): Parameters<Instance>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            Ok(serde_json::to_value(SensorReply {
                instance: d.name().to_owned(),
                inputs: d.sensor_inputs().await?,
            })?)
        })
        .await
    }

    /// 更新模拟传感器或供电。成功表示硬件已接受输入，采样和应用响应由固件决定。
    #[tool(annotations(destructive_hint = false))]
    async fn device_set_sensor(&self, Parameters(p): Parameters<SetSensor>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            d.set_sensor(p.input).await?;
            Ok(json!({"instance":d.name(),"accepted":true}))
        })
        .await
    }

    /// 手动设置设备时间。重连保留手动时间，下次开机重新同步宿主时间。
    #[tool(annotations(destructive_hint = false))]
    async fn device_set_time(&self, Parameters(p): Parameters<SetTime>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            let time = d.set_time(parse_time(&p.time)?).await?;
            Ok(json!({"instance":d.name(),"time_sent":time}))
        })
        .await
    }
}
