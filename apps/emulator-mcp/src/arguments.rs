//! Preserve structured errors for requests rejected before the tool executes.
use crate::Server;
use rmcp::{handler::server::router::tool::ToolRoute, model::CallToolResult};
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) fn wrap(route: &mut ToolRoute<Server>) {
    // Intercept argument errors before rmcp turns them into plain text.
    let call = route.call.clone();
    let actions: Vec<String> = route
        .attr
        .input_schema
        .get("oneOf")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|branch| {
            branch["properties"]["action"]["const"]
                .as_str()
                .map(str::to_owned)
        })
        .collect();
    route.call = Arc::new(move |ctx| {
        let tool = ctx.name.clone();
        let text = |key| {
            ctx.arguments
                .as_ref()?
                .get(key)?
                .as_str()
                .map(str::to_owned)
        };
        let instance = text("instance");
        let action = text("action");
        let unknown_action = action
            .as_ref()
            .is_some_and(|a| !actions.is_empty() && !actions.contains(a));
        let request = call(ctx);
        Box::pin(async move {
            match request.await {
                Err(e) if e.code == rmcp::model::ErrorCode::INVALID_PARAMS => {
                    let mut body =
                        argument_error(&tool, action.as_deref(), unknown_action, &e.message);
                    if let Some(instance) = instance {
                        body["instance"] = json!(instance);
                    }
                    Ok(CallToolResult::structured_error(body).into())
                }
                result => result,
            }
        })
    });
}

fn argument_error(tool: &str, action: Option<&str>, unknown_action: bool, detail: &str) -> Value {
    let detail = detail
        .strip_prefix("failed to deserialize parameters: ")
        .unwrap_or(detail);
    let mut body = json!({"error":"invalid_argument"});
    let mut parts = detail.split('`');
    let message = match (parts.next(), parts.next()) {
        (Some("missing field "), Some(key)) => {
            body["field"] = json!(key);
            format!("缺少必填参数 {key}")
        }
        (Some("unknown field "), Some(key)) => {
            body["field"] = json!(key);
            format!("当前操作不接受参数 {key}，请移除该字段")
        }
        (Some("unknown variant "), Some(value))
            if tool == "device_settings" && matches!(action, Some("get" | "set")) =>
        {
            body["field"] = json!("key");
            format!("未知设置 {value}，请用 device_settings 的 list 查看可用设置")
        }
        (Some("unknown variant "), Some(value)) if unknown_action && Some(value) == action => {
            body["field"] = json!("action");
            format!("{tool} 不支持操作 {value}，请查看 action 可选值")
        }
        (Some("unknown variant "), Some(value)) => {
            format!("{tool} 不支持取值 {value}，请查看该操作的可选值")
        }
        _ if tool == "device_interconnect" && action == Some("send") => {
            "请提供字符串 package，并且只传 text 或 base64 其中一个".into()
        }
        _ if tool == "device_settings" && action == Some("set") => {
            "请用 device_settings 的 list 核对 key 和 value，时长使用整数毫秒或 automatic".into()
        }
        _ if detail.starts_with("invalid type:") || detail.starts_with("invalid value:") => {
            let expected = match detail
                .rsplit_once(", expected ")
                .map(|(_, expected)| expected)
            {
                Some("a boolean") => "布尔值 true 或 false",
                Some("a string") => "字符串",
                Some("a sequence") => "数组",
                Some("a map") => "对象",
                Some("u8" | "u16" | "u32" | "u64" | "usize") => "范围内的非负整数",
                Some("i8" | "i16" | "i32" | "i64" | "isize") => "范围内的整数",
                _ => "符合工具说明的参数类型和取值",
            };
            format!("{tool} 参数格式错误，请使用{expected}")
        }
        _ => format!("{tool} 参数格式错误，请核对该操作的必填项和取值范围"),
    };
    body["message"] = json!(message);
    body
}
