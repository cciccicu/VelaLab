use crate::{DeviceAction, Server};
use base64::{Engine, engine::general_purpose::STANDARD};
use emulator::{
    ErrorCode,
    interconnect::{Cursor, PeerState},
};
use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Target {
    Astrobox,
    Builtin,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetCompanion {
    instance: String,
    target: Target,
}

#[derive(Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
enum Payload {
    Text { text: String },
    Binary { base64: String },
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Interconnect {
    /// 仅当前内置伴侣连接生效。uninstalled 只模拟手机侧未安装的状态。
    SetPeer(Peer),
    /// 从内置伴侣向快应用发送数据。text 和 base64 二选一。
    #[schemars(extend("not" = {"required":["text","base64"]}))]
    Send {
        package: String,
        #[serde(flatten)]
        data: Payload,
    },
    /// 按包名读取本次运行双向记录。missed 是筛选前缺失的条数。
    Messages(Messages),
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Peer {
    package: String,
    state: PeerState,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Messages {
    package: Option<String>,
    /// 将上次返回的 cursor 原样传回。省略时读取本次运行保留的记录。
    cursor: Option<Cursor>,
}

#[tool_router(router = interconnect_tools, vis = "pub(super)")]
impl Server {
    /// astrobox 释放内置伴侣并打开本机 AstroBox，连接结果由外部确认。在 AstroBox 断开后用 builtin 切回。
    #[tool(annotations(destructive_hint = false))]
    async fn device_switch_companion(
        &self,
        Parameters(p): Parameters<SetCompanion>,
    ) -> CallToolResult {
        self.on_session(&p.instance, |session| async move {
            let state = match p.target {
                Target::Astrobox => {
                    session.open_astrobox().await?;
                    "astrobox"
                }
                Target::Builtin => {
                    session.resume_companion().await?;
                    "connected"
                }
            };
            Ok(json!({"bluetooth":state}))
        })
        .await
    }

    /// 使用内置伴侣发送 Interconnect 消息、读取双向记录或设置指定包的手机端状态。queued 和 queued_state 表示本地入队。
    #[tool(annotations(destructive_hint = false))]
    async fn device_interconnect(
        &self,
        Parameters(p): Parameters<DeviceAction<Interconnect>>,
    ) -> CallToolResult {
        self.on_session(&p.instance, |session| async move {
            Ok(match p.action {
                Interconnect::SetPeer(Peer { package, state }) => {
                    session.set_interconnect_peer(&package, state).await?;
                    json!({"session":session.id(),"package":package,"queued_state":state})
                }
                Interconnect::Send { package, data } => {
                    let bytes = match data {
                        Payload::Text { text } => text.into_bytes(),
                        Payload::Binary { base64 } => STANDARD.decode(base64).map_err(|e| {
                            ErrorCode::InvalidArgument.with_message(format!("base64 格式错误，{e}"))
                        })?,
                    };
                    let id = session.send_interconnect(&package, bytes).await?;
                    json!({"session":session.id(),"queued":id})
                }
                Interconnect::Messages(Messages { package, cursor }) => {
                    let batch = session
                        .interconnect_messages(package.as_deref(), cursor.as_ref())
                        .await?;
                    json!(batch)
                }
            })
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::from_value;

    #[test]
    fn send_selects_one_payload_only() {
        type Message = DeviceAction<Interconnect>;
        let mut request = json!({"instance":"a","action":"send","package":"demo"});
        assert!(from_value::<Message>(request.clone()).is_err());
        request["text"] = json!("hello");
        assert!(from_value::<Message>(request.clone()).is_ok());
        request["base64"] = json!("YQ==");
        assert!(from_value::<Message>(request).is_err());
    }
}
