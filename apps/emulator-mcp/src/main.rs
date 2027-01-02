mod arguments;
mod audio;
mod companion;
mod device;
mod files;
mod instances;
mod interaction;
mod interconnect;
mod official_tools;
mod outputs;
mod packages;
mod settings;

use clap::Parser;
use emulator::{Device, Host, local_host};
use rmcp::{
    ServerHandler, ServiceExt,
    handler::server::router::tool::ToolRouter,
    model::{CallToolResult, Implementation, ServerCapabilities, ServerConfig},
    tool_handler,
    transport::{
        stdio,
        streamable_http_server::{
            StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
        },
    },
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{Arc, RwLock};

/// Keep the instance separate from the action-specific arguments on the wire.
#[derive(Deserialize, JsonSchema)]
#[schemars(extend("unevaluatedProperties" = false))]
struct DeviceAction<T> {
    instance: String,
    #[serde(flatten)]
    action: T,
}

#[derive(Parser)]
#[command(version, about = "VelaLab 模拟器 MCP 服务，默认使用 stdio")]
struct Options {
    /// 在 127.0.0.1 的 /mcp 上提供 Streamable HTTP
    #[arg(long, value_name = "PORT")]
    http: Option<u16>,
}

#[derive(Clone)]
struct Server {
    host: Arc<RwLock<Host>>,
    router: ToolRouter<Self>,
}

impl Server {
    /// Reload the cached Host whenever the configured user data directory changes.
    fn host(&self) -> anyhow::Result<Host> {
        let expected = velalab_paths::instances()?;
        {
            let guard = self.host.read().unwrap();
            if guard.instances_dir() == expected.as_path() {
                return Ok(guard.clone());
            }
        }
        let next = local_host()?;
        *self.host.write().unwrap() = next.clone();
        Ok(next)
    }

    async fn on_device<F: Future<Output = anyhow::Result<Value>>>(
        &self,
        name: &str,
        operation: impl FnOnce(Device) -> F,
    ) -> CallToolResult {
        let result = match self.host().and_then(|host| host.device(name)) {
            Ok(device) => operation(device).await,
            Err(e) => Err(e),
        };
        device_reply(name, result, "device_operation_failed")
    }

    async fn on_session<F: Future<Output = anyhow::Result<Value>>>(
        &self,
        name: &str,
        operation: impl FnOnce(emulator::Session) -> F,
    ) -> CallToolResult {
        self.on_device(
            name,
            |device| async move { operation(device.session()?).await },
        )
        .await
    }

    fn tools() -> ToolRouter<Self> {
        let mut router = Self::instance_tools()
            + Self::official_tools()
            + Self::device_tools()
            + Self::settings_tools()
            + Self::audio_tools()
            + Self::interconnect_tools()
            + Self::companion_tools()
            + Self::package_tools()
            + Self::interaction_tools()
            + Self::file_tools();
        for (name, route) in &mut router.map {
            route.attr.output_schema = Some(outputs::schema(name).into());
            arguments::wrap(route);
        }
        router
    }
}

fn error_body(
    mut body: Value,
    error: emulator::OperationError,
    default_code: &'static str,
) -> Value {
    body["error"] = if error.code == emulator::ErrorCode::DeviceOperationFailed {
        json!(default_code)
    } else {
        json!(error.code)
    };
    body["message"] = json!(error.message);
    body
}

fn error_response(error: anyhow::Error, default_code: &'static str) -> Value {
    if let Some(failure) = error.downcast_ref::<velalab_canopus_development::Failure>() {
        return error_body(
            json!({"completed":false, "development":failure.report}),
            failure.cause.clone(),
            default_code,
        );
    }
    let issue = emulator::OperationError::classify(&error);
    let body = if let Some(app) = error.downcast_ref::<emulator::AppActionError>() {
        json!({"completed":app.completed})
    } else if let Some(e) = error.downcast_ref::<emulator::settings::PublicationError>() {
        json!({"last":settings::reading(&e.last)})
    } else if let Some(failure) = error.downcast_ref::<emulator::install::Failure>() {
        failure
            .receipt
            .as_ref()
            .map(packages::partial)
            .unwrap_or_default()
    } else {
        Value::Null
    };
    error_body(body, issue, default_code)
}

fn reply(result: anyhow::Result<Value>, code: &'static str) -> CallToolResult {
    match result {
        Ok(value) => CallToolResult::structured(value),
        Err(error) => CallToolResult::structured_error(error_response(error, code)),
    }
}

fn device_reply(name: &str, result: anyhow::Result<Value>, code: &'static str) -> CallToolResult {
    match result {
        Ok(mut value) => {
            value["instance"] = json!(name);
            CallToolResult::structured(value)
        }
        Err(error) => {
            let mut body = error_response(error, code);
            body["instance"] = json!(name);
            CallToolResult::structured_error(body)
        }
    }
}

#[tool_handler(router = self.router)]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(
                Implementation::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
                    .with_title("VelaLab 模拟器 MCP"),
            )
            .with_instructions("优先使用真机固件模拟器，用 emulator_instances 的 list 查找实例，按 instance 操作单台设备。用 emulator_models 列出主要设备或传 model 查看固件与变体，emulator_config 保存关机配置，device_lifecycle 开关机，device_status 查状态。device_settings 读写固件设置，device_hardware 管理传感器和外设，device_audio 控制音频，device_companion 模拟手机，device_interconnect 与快应用通信。用 CLI 构建后，把服务端可读路径传给 device_quickapp、device_watchface 或 device_canopus 的 install。启动应用和激活模块需单独执行。固件通常会自动选中新表盘，请看安装回执的 watchface.current，已选中时无需再调用 select。用 device_screenshot、device_widget_tree 观察，device_interact 操作。官方模拟器（不建议使用）的通用镜像与真机固件有差异。需要官方 SDK 环境时用 official_emulator，先用 presets 或 list。")
    }
}

#[tokio::main(worker_threads = 2)]
async fn main() -> anyhow::Result<()> {
    let options = Options::parse();
    let server = Server {
        host: Arc::new(RwLock::new(local_host()?)),
        router: Server::tools(),
    };
    if let Some(port) = options.http {
        let service: StreamableHttpService<Server, LocalSessionManager> =
            StreamableHttpService::new(
                move || Ok(server.clone()),
                Default::default(),
                StreamableHttpServerConfig::default()
                    .with_legacy_session_mode(false)
                    .with_json_response(true),
            );
        let router = axum::Router::new().route_service("/mcp", service);
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await?;
        axum::serve(listener, router).await?;
    } else {
        server.serve(stdio()).await?.waiting().await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
