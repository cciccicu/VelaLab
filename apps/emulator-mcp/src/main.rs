mod device;
mod guest;
mod instances;
mod outputs;
mod packages;

use clap::Parser;
use emulator::{Host, local_host};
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
use serde_json::{Value, json};

#[derive(Parser)]
#[command(version, about = "VelaLab 模拟器 MCP 服务，默认使用 stdio")]
struct Options {
    /// 在 127.0.0.1 的 /mcp 上提供 Streamable HTTP
    #[arg(long, value_name = "PORT")]
    http: Option<u16>,
}

#[derive(Clone)]
struct Server {
    host: Host,
    router: ToolRouter<Self>,
}

impl Server {
    fn tools() -> ToolRouter<Self> {
        let mut router = Self::instance_tools()
            + Self::device_tools()
            + Self::package_tools()
            + Self::guest_tools();
        for (name, route) in &mut router.map {
            route.attr.output_schema = Some(outputs::schema(name).into());
        }
        router
    }
}

// Preserve a received acknowledgement when a later readback fails.
fn error_response(error: anyhow::Error, default_code: &'static str) -> Value {
    let failure = emulator::install::Failure::from_error(error, default_code);
    let mut body = failure
        .receipt
        .map(packages::partial)
        .unwrap_or_else(|| json!({}));
    body["error"] = json!(failure.error);
    body["message"] = json!(failure.message);
    body
}

fn reply(result: anyhow::Result<Value>, code: &'static str) -> CallToolResult {
    match result {
        Ok(value) => CallToolResult::structured(value),
        Err(error) => CallToolResult::structured_error(error_response(error, code)),
    }
}

fn device_reply(name: &str, result: anyhow::Result<Value>, code: &'static str) -> CallToolResult {
    match result {
        Ok(value) => CallToolResult::structured(value),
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
            .with_instructions("用 emulator_list_instances 查找实例，按实例名操作设备。用 CLI 构建后，将服务端可读的产物绝对路径传给 device_install。安装、启动应用和激活模块分别执行。设备开机自动连接并校时一次。创建开发实例时可指定 tools 语言以启用 Guest Tools 和首次配对确认，普通实例可通过 device_screenshot 和 device_input 手动确认。用 device_status 检查 Tools 设置。")
    }
}

#[tokio::main(worker_threads = 2)]
async fn main() -> anyhow::Result<()> {
    let options = Options::parse();
    let server = Server {
        host: local_host()?,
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
