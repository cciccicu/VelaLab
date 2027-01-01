use crate::{Server, reply};
use official::{Action, Backend};
use rmcp::{
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock},
    tool, tool_router,
};
use serde_json::json;

#[tool_router(router = official_tools,vis = "pub(super)")]
impl Server {
    /// 小米 AIoT IDE 官方模拟器（不建议使用）。仅支持快应用，不支持 Canopus。通用 SDK 镜像的系统接口和外设行为可能与目标机型不同。
    /// presets 查镜像和 DPI，list 查设备。create 指定 name 和 image，start 默认等到就绪。
    /// 其余操作按 name 连接。install 使用本机 RPK 绝对路径，launch 使用包名。inspect 启动调试后可用 tree、heap、detach。
    /// 日志用 cursor 续读。截图直接返回图片。kill 仅用于强制关机。真机固件实例请使用 emulator_instances 和 device_*。
    #[tool(annotations(read_only_hint = false))]
    async fn official_emulator(&self, Parameters(action): Parameters<Action>) -> CallToolResult {
        let image = matches!(action, Action::Screenshot { .. });
        let result = async { Backend::local()?.execute(action, None).await }.await;
        match result {
            Ok(mut value) => {
                let png = if image {
                    value.as_object_mut().and_then(|obj| obj.remove("png"))
                } else {
                    None
                };
                let mut response = CallToolResult::structured(json!({"result":value}));
                if let Some(data) = png.and_then(|v| v.as_str().map(str::to_owned)) {
                    response
                        .content
                        .push(ContentBlock::image(data, "image/png"));
                }
                response
            }
            Err(e) => match e.downcast_ref::<official::Failure>() {
                Some(failure) => CallToolResult::structured_error(
                    json!({"error":failure.code,"message":failure.message}),
                ),
                None => reply(Err(e), "official_emulator_failed"),
            },
        }
    }
}
