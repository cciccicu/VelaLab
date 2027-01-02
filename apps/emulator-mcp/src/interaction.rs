//! Inspect the current screen, interact with it, or control simulated inputs.
use crate::{DeviceAction, Server, device_reply, error_body};
use anyhow::Result;
use base64::{Engine, engine::general_purpose::STANDARD};
use emulator::{InputAction, InputStep, InteractionError, parse_time};
use rmcp::{
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock},
    tool, tool_router,
};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, de::Error};
use serde_json::{Value, json};
use tokio::time::{Duration, timeout};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Screenshot {
    instance: String,
    /// 返回完整矩形画布，保留屏幕轮廓外的像素。
    #[serde(default)]
    raw: bool,
}

fn page_size() -> usize {
    40
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Tree {
    instance: String,
    /// 包含底层属性、裁切前边界及可见性。
    #[serde(default)]
    details: bool,
    /// 仅保留文本包含此字符串的控件
    text: Option<String>,
    /// 等待整页条件满足后，仅输出矩形包含页面逻辑坐标 [x,y] 的节点。不会点击。
    at: Option<[u16; 2]>,
    /// 上次完整控件树的 revision。等待内容变化，需指定 timeout_ms。
    after: Option<String>,
    /// 等待指定文本出现或页面变化的毫秒数。指定两项时需同时满足。默认 0 仅取一次。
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
    /// 12 或 24。省略时沿用可读取的固件偏好。
    #[schemars(extend("enum" = [12,24]))]
    hour_cycle: Option<u8>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Hardware {
    Get {},
    /// value 为必填项，GNSS 显式传 null 表示撤去信号。
    #[serde(deserialize_with = "sensor_update")]
    Set(emulator::HardwareInput),
    /// 当前运行挂载的外设。
    Peripherals {},
    /// 面板状态、亮度原始码和传输计数。
    Display {},
    /// 振动计数、最近的波形和最近的拒绝原因。
    Haptic {},
    /// 当前光学通道、读取量和队列。
    Optical {},
    /// 循环提供无符号 24 位 ADC 样本，设备自行添加通道标记。
    OpticalSignal {
        rate_hz: u32,
        #[schemars(length(min = 1))]
        samples: Vec<u32>,
    },
    /// 手动提交已带时隙和接收器标记的 32 位转换字。
    OpticalEnqueue {
        #[schemars(length(min = 1))]
        words: Vec<u32>,
    },
    /// 停止光学循环输入，保留队列。
    OpticalClear {},
}

// Serde's adjacent tag would otherwise accept an absent value for Gnss(None).
fn sensor_update<'de, D: Deserializer<'de>>(d: D) -> Result<emulator::HardwareInput, D::Error> {
    let input = Value::deserialize(d)?;
    if input.get("value").is_none() {
        return Err(D::Error::missing_field("value"));
    }
    serde_json::from_value(input).map_err(D::Error::custom)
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
    actions: Vec<InputAction>,
}

fn interaction_result(
    instance: &str,
    outcome: Result<Vec<InputStep>, InteractionError>,
) -> CallToolResult {
    let (results, failure) = match outcome {
        Ok(results) => (results, None),
        Err(error) => {
            let delivery = error.delivery;
            (error.completed, Some((error.cause, delivery)))
        }
    };
    let sent = results.iter().filter(|step| step.sent()).count();
    if let Some((error, delivery)) = failure {
        let mut body = error_body(json!({}), error, "input_failed");
        body["instance"] = json!(instance);
        body["sent"] = json!(sent);
        body["failed_index"] = json!(results.len());
        body["failed_delivery"] = json!(delivery);
        body["results"] = json!(results);
        return CallToolResult::structured_error(body);
    }
    CallToolResult::structured(json!({"instance":instance,"sent":sent,"results":results}))
}

#[tool_router(router = interaction_tools,vis = "pub(super)")]
impl Server {
    /// 读取实时画面，直接返回 PNG、像素尺寸与采集时间，不写文件。屏幕轮廓外默认透明。熄屏时可用 device_interact 唤醒。
    #[tool(annotations(read_only_hint = true))]
    async fn device_screenshot(&self, Parameters(p): Parameters<Screenshot>) -> CallToolResult {
        let shot = async {
            let frame = self
                .host()?
                .device(&p.instance)?
                .session()?
                .with_raw_screen(p.raw)
                .frame()
                .await?;
            let png = frame.png()?;
            let mut result = CallToolResult::structured(json!({
                "instance":p.instance,"screen":frame.model.screen,
                "captured":frame.captured,"raw":p.raw
            }));
            result
                .content
                .push(ContentBlock::image(STANDARD.encode(png), "image/png"));
            Ok(result)
        }
        .await;
        match shot {
            Ok(result) => result,
            Err(e) => device_reply(&p.instance, Err(e), "screenshot_failed"),
        }
    }

    /// 读取页面控件或等待文本出现。节点 ID 仅当次有效。bounds 为页面逻辑像素 [左,上,右,下]，旋转屏幕后请对照截图换算触点。
    #[tool(annotations(read_only_hint = true))]
    async fn device_widget_tree(&self, Parameters(p): Parameters<Tree>) -> CallToolResult {
        if p.limit == 0
            || p.after.as_ref().is_some_and(|r| {
                p.timeout_ms == 0
                    || r.len() != 64
                    || !r
                        .bytes()
                        .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            })
            || (p.timeout_ms > 0
                && p.after.is_none()
                && p.text.as_deref().is_none_or(str::is_empty))
        {
            return device_reply(
                &p.instance,
                Err(anyhow::anyhow!(
                    "limit 必须为正数，等待时需指定非空 text 或携带上次 revision 的 after 和正数 timeout_ms"
                )),
                "invalid_argument",
            );
        }
        let text = p.text.as_deref();
        let after = p.after.as_deref();
        let read = self.on_session(&p.instance, |session| async move {
            let mut tree = if p.timeout_ms == 0 {
                session.inspect().await?
            } else {
                session.wait_for_widgets(text, after).await?
            };
            if let Some(at) = p.at {
                tree.retain_at(at)?;
            }
            if let Some(text) = text {
                tree.nodes.retain(|n| n.text.as_ref().is_some_and(|s| s.contains(text)));
            }
            let total = tree.nodes.len();
            let nodes = tree.nodes.into_iter().skip(p.offset).take(p.limit).map(|node| {
                let mut out = json!({"id":node.id,"kind":node.kind,"bounds":node.bounds});
                if let Some(parent) = node.parent {out["parent"] = json!(parent);}
                if let Some(text) = node.text {out["text"] = json!(text);}
                if p.details {
                    if !node.properties.is_empty() {out["properties"] = json!(node.properties);}
                    if let Some(rect) = node.unclipped_bounds {out["unclipped_bounds"] = json!(rect);}
                    if let Some(visible) = node.visible {out["visible"] = json!(visible);}
                }
                out
            }).collect::<Vec<_>>();
            let end = p.offset + nodes.len();
            Ok(json!({"screen":tree.screen,"layer":tree.layer,"revision":tree.revision,
                "total":total,"offset":p.offset, "next_offset":(end<total).then_some(end),"nodes":nodes}))
        });
        if p.timeout_ms == 0 {
            return read.await;
        }
        match timeout(Duration::from_millis(p.timeout_ms.into()), read).await {
            Ok(result) => result,
            Err(_) => CallToolResult::structured_error(json!({
                "error":"widget_timeout","instance":p.instance,"text":p.text,"timeout_ms":p.timeout_ms,
                "after":p.after, "message":"等待控件超时。去掉 text 和 after 读取当前页面，或截图确认页面与屏幕状态"
            })),
        }
    }

    /// 按顺序操作设备，触点用截图像素，wake 亮屏，screen_off 灭屏，keep_awake 切换本次开机的调试常亮，delay 按宿主时间等待毫秒数。失败即停。sent 统计实际发送的操作，页面变化需另行观察，尤其是 failed_delivery 为 unknown 时。
    #[tool(annotations(destructive_hint = false))]
    async fn device_interact(
        &self,
        Parameters(p): Parameters<Inputs>,
        ctx: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> CallToolResult {
        let outcome = match self
            .host()
            .and_then(|host| host.device(&p.instance))
            .and_then(|d| d.session())
        {
            Ok(session) => {
                session
                    .with_raw_screen(p.raw)
                    .interact_until(&p.actions, ctx.ct.cancelled())
                    .await
            }
            Err(cause) => Err(cause.into()),
        };
        interaction_result(&p.instance, outcome)
    }

    /// 查询运行中外设或模拟输入。get 查看读数、采样数和输入规格，set 传 type 和 value。GNSS 写坐标或 null，只读回有无信号。accepted 表示硬件已接收，固件采样和应用响应需另行确认。
    #[tool(annotations(destructive_hint = false))]
    async fn device_hardware(
        &self,
        Parameters(p): Parameters<DeviceAction<Hardware>>,
    ) -> CallToolResult {
        self.on_session(&p.instance, |session| async move {
            Ok(match p.action {
                Hardware::Get {} => json!({"hardware":session.hardware().await?}),
                Hardware::Peripherals {} => json!({"peripherals":session.peripherals().await?}),
                Hardware::Display {} => json!({"display":session.display_status().await?}),
                Hardware::Haptic {} => json!({"haptic":session.haptic_status().await?}),
                Hardware::Optical {} => json!({"optical":session.optical().status().await?}),
                Hardware::OpticalSignal { rate_hz, samples } => {
                    session.optical().set_signal(rate_hz, &samples).await?;
                    json!({"accepted":true})
                }
                Hardware::OpticalEnqueue { words } => {
                    session.optical().enqueue_samples(&words).await?;
                    json!({"accepted":true})
                }
                Hardware::OpticalClear {} => {
                    session.optical().clear_signal().await?;
                    json!({"accepted":true})
                }
                Hardware::Set(input) => {
                    session.set_hardware(input).await?;
                    json!({"accepted":true})
                }
            })
        })
        .await
    }

    /// 请求设置时间和宿主时区，可指定 12/24 小时制。返回值表示已入队，下次开机重新同步宿主时间。
    #[tool(annotations(destructive_hint = false))]
    async fn device_set_time(&self, Parameters(p): Parameters<SetTime>) -> CallToolResult {
        self.on_session(&p.instance, |d| async move {
            let time = d
                .set_time(
                    parse_time(&p.time)?,
                    p.hour_cycle
                        .map(emulator::HourCycle::try_from)
                        .transpose()?,
                )
                .await?;
            Ok(json!({"time_sent":time}))
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gnss_signal_loss_requires_explicit_null() {
        let mut request = json!({"instance":"demo","action":"set","type":"gnss"});
        type Update = DeviceAction<Hardware>;
        assert!(serde_json::from_value::<Update>(request.clone()).is_err());
        request["value"] = Value::Null;
        assert!(matches!(
            serde_json::from_value::<Update>(request.clone())
                .unwrap()
                .action,
            Hardware::Set(emulator::HardwareInput::Gnss(None))
        ));
        request["action"] = json!("get");
        assert!(serde_json::from_value::<Update>(request).is_err());
    }

    #[test]
    fn delay_and_noop_wake_count_as_steps_only() {
        let result = interaction_result(
            "demo",
            Err(InteractionError {
                completed: vec![
                    InputStep::Wake { sent: false },
                    InputStep::Tap,
                    InputStep::Delay { duration_ms: 500 },
                ],
                ..anyhow::anyhow!("无效坐标").into()
            }),
        );
        let body = result.structured_content.unwrap();
        assert_eq!(body["sent"], 1);
        assert_eq!(body["failed_index"], 3);
        assert_eq!(body["failed_delivery"], "not_sent");
        assert_eq!(body["results"][2]["type"], "delay");
    }
}
