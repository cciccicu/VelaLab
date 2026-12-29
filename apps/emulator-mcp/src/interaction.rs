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
    100
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Tree {
    instance: String,
    /// 仅保留文本包含此字符串的控件
    text: Option<String>,
    /// 等待整页条件满足后，仅输出矩形包含屏幕像素 [x,y] 的节点。不会点击。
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
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Hardware {
    Get {},
    /// value 为必填项，GNSS 显式传 null 表示撤去信号。
    #[serde(deserialize_with = "sensor_update")]
    Set(emulator::HardwareInput),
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
    /// 获取设备实时 PNG 画面和尺寸。屏幕轮廓外默认透明，坐标与设备像素一致。熄屏时可用 device_interact 唤醒。
    #[tool(annotations(read_only_hint = true))]
    async fn device_screenshot(&self, Parameters(p): Parameters<Screenshot>) -> CallToolResult {
        let shot = async {
            self.host
                .device(&p.instance)?
                .session()?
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
            let nodes = tree.nodes.into_iter().skip(p.offset).take(p.limit).collect::<Vec<_>>();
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
                "message":"在指定时间内未观测到匹配的控件树"
            })),
        }
    }

    /// 在同一次开机中按顺序操作，delay 等待宿主毫秒数。失败即停，sent 只统计确认发出的输入动作。failed_delivery 为 unknown 时须先观察设备。
    #[tool(annotations(destructive_hint = false))]
    async fn device_interact(&self, Parameters(p): Parameters<Inputs>) -> CallToolResult {
        let outcome = match self.host.device(&p.instance).and_then(|d| d.session()) {
            Ok(session) => session.with_raw_screen(p.raw).interact(&p.actions).await,
            Err(cause) => Err(cause.into()),
        };
        interaction_result(&p.instance, outcome)
    }

    /// get 查看当前 value、采样数和可写格式 input（单位、范围、分量数）。set 传 type 和 value。GNSS 只读回有无信号，写入坐标或 null。accepted 表示硬件已接受，采样和应用响应由固件决定。
    #[tool(annotations(destructive_hint = false))]
    async fn device_hardware(
        &self,
        Parameters(p): Parameters<DeviceAction<Hardware>>,
    ) -> CallToolResult {
        self.on_session(&p.instance, |session| async move {
            Ok(match p.action {
                Hardware::Get {} => json!({"hardware":session.hardware().await?}),
                Hardware::Set(input) => {
                    session.set_hardware(input).await?;
                    json!({"accepted":true})
                }
            })
        })
        .await
    }

    /// 请求设置时间和宿主时区，保留设备的 12/24 小时显示偏好。返回值表示已入队，下次开机重新同步宿主时间。
    #[tool(annotations(destructive_hint = false))]
    async fn device_set_time(&self, Parameters(p): Parameters<SetTime>) -> CallToolResult {
        self.on_session(&p.instance, |d| async move {
            let time = d.set_time(parse_time(&p.time)?).await?;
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
