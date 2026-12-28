use crate::{Server, device_reply, reply};
use anyhow::{Context, Result, ensure};
use emulator::{DeviceInfo, Host, MODELS, Model};
use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Filter {
    /// 按设备代号、机型或表盘目标查找。实例列表也可按名称查找。忽略空白和英文大小写。
    query: Option<String>,
}

fn normalize(value: &str) -> String {
    value.replace(char::is_whitespace, "").to_ascii_lowercase()
}

impl Filter {
    fn matcher(&self) -> impl Fn(&Model, &str) -> bool {
        let query = normalize(self.query.as_deref().unwrap_or_default());
        let exact = MODELS
            .iter()
            .any(|m| m.board == query || m.astrobox_id == query);
        move |model, instance| {
            if query.is_empty() || normalize(instance).contains(&query) {
                return true;
            }
            if exact {
                return model.board == query || model.astrobox_id == query;
            }
            normalize(model.name).contains(&query)
                || model.board.contains(&query)
                || model.astrobox_id.contains(&query)
        }
    }
}

fn presets(filter: Filter) -> Result<Value> {
    let matches = filter.matcher();
    let mut presets = Vec::with_capacity(MODELS.len());
    for model in MODELS.iter().filter(|m| matches(m, "")) {
        let default = model.versions.first().context("设备未设置默认固件")?;
        let mut entry = json!({
            "preset": model.board,
            "model": model.name,
            "default_version": default.version,
            "versions": model.versions.iter().map(|f| f.version).collect::<Vec<_>>(),
            "screen": model.screen,
            "shape": model.shape,
            "corner_radius": model.corner_radius,
            "buttons": model.buttons,
            "crown": model.crown,
            "watchface_target": model.astrobox_id,
            "experimental": model.experimental,
        });
        if let Some(note) = model.quick_app_note {
            entry["quick_app_note"] = json!(note.to_string());
        }
        presets.push(entry);
    }
    Ok(json!({"presets": presets}))
}

fn describe(instance: &str, model: &Model, version: &str, running: bool) -> Value {
    json!({
        "instance": instance,
        "preset": model.board,
        "model": model.name,
        "version": version,
        "screen": model.screen,
        "watchface_target": model.astrobox_id,
        "running": running,
    })
}

pub(super) fn summary(info: &DeviceInfo) -> Result<Value> {
    Ok(describe(
        &info.instance,
        Model::find(&info.board)?,
        &info.version,
        info.pid.is_some(),
    ))
}

async fn list(host: &Host, filter: Filter) -> Result<Value> {
    let host = host.clone();
    let devices = tokio::task::spawn_blocking(move || host.devices()).await??;
    let matches = filter.matcher();
    let mut instances = Vec::new();
    for info in devices {
        let model = Model::find(&info.board)?;
        if matches(model, &info.instance) {
            instances.push(describe(
                &info.instance,
                model,
                &info.version,
                info.pid.is_some(),
            ));
        }
    }
    Ok(json!({"instances": instances}))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Create {
    /// emulator_list_presets 返回的小米设备代号，例如 n67
    preset: String,
    /// 新实例名称，首字符为字母或数字
    #[schemars(extend("pattern" = "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,47}$"))]
    instance: String,
    /// 从预设的 versions 中选择，省略时使用 default_version
    version: Option<String>,
    /// 匹配预设与版本的本地原厂全量 OTA 路径，省略时按需下载
    ota: Option<PathBuf>,
    /// 导入未启动过的 Mirage 开发实例目录，与 ota 和 skip_preload 互斥
    mirage: Option<PathBuf>,
    /// 仅 XRING 从固件创建时可用。首次扫描时跳过的预装快应用包名
    #[serde(default)]
    #[schemars(extend("uniqueItems" = true))]
    skip_preload: Vec<String>,
}

impl Create {
    async fn run(self, host: &Host) -> Result<Value> {
        let version = self.version.as_deref();
        let config = if let Some(dir) = self.mirage.as_deref() {
            ensure!(
                self.ota.is_none() && self.skip_preload.is_empty(),
                "mirage 不能与 ota 或 skip_preload 同时使用"
            );
            host.import_mirage(&self.preset, version, &self.instance, dir)
                .await?
        } else {
            host.create(
                &self.preset,
                version,
                &self.instance,
                self.ota.as_deref(),
                &self.skip_preload,
            )
            .await?
        };
        Ok(describe(
            &self.instance,
            Model::from_config(&config)?,
            &config.version,
            false,
        ))
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Delete {
    /// 要删除的已停止实例名称，删除后其存档一并移除
    instance: String,
}

impl Delete {
    async fn run(self, host: &Host) -> Result<Value> {
        let host = host.clone();
        tokio::task::spawn_blocking(move || {
            host.device(&self.instance)?.delete()?;
            Ok(json!({"instance": self.instance, "deleted": true}))
        })
        .await?
    }
}

#[tool_router(router = instance_tools, vis = "pub(super)")]
impl Server {
    /// 列出小米设备预设、可选固件、表盘资源目标及输入能力。
    #[tool(annotations(read_only_hint = true))]
    async fn emulator_list_presets(&self, Parameters(p): Parameters<Filter>) -> CallToolResult {
        reply(presets(p), "preset_query_failed")
    }

    /// 列出本地实例的名称、机型、固件和运行状态，无需设备响应。
    #[tool(annotations(read_only_hint = true))]
    async fn emulator_list_instances(&self, Parameters(p): Parameters<Filter>) -> CallToolResult {
        reply(list(&self.host, p).await, "instance_list_failed")
    }

    /// 按小米代号创建独立实例，按需下载原厂固件。创建后保持关机。
    #[tool(annotations(destructive_hint = false))]
    async fn emulator_create_instance(&self, Parameters(p): Parameters<Create>) -> CallToolResult {
        let name = p.instance.clone();
        device_reply(&name, p.run(&self.host).await, "instance_create_failed")
    }

    /// 永久删除已停止的实例及其全部存档，不代为停机。
    #[tool(annotations(destructive_hint = true))]
    async fn emulator_delete_instance(&self, Parameters(p): Parameters<Delete>) -> CallToolResult {
        let name = p.instance.clone();
        device_reply(&name, p.run(&self.host).await, "instance_delete_failed")
    }
}
