use crate::{Server, device_reply, reply};
use anyhow::{Context, Result};
use emulator::{ConfigUpdate, DebugService, DevelopmentSetup, DeviceInfo, Host, MODELS, Model};
use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};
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

fn models(filter: Filter) -> Result<Value> {
    let matches = filter.matcher();
    let mut models = Vec::with_capacity(MODELS.len());
    for model in MODELS.iter().filter(|m| matches(m, "")) {
        let default = model.versions.first().context("设备未设置默认固件")?;
        let mut entry = json!({
            "model": model.board,
            "model_name": model.name,
            "default_version": default.version,
            "versions": model.versions.iter().map(|f| f.version).collect::<Vec<_>>(),
            "screen": model.screen,
            "shape": model.shape,
            "corner_radius": model.corner_radius,
            "buttons": model.buttons,
            "crown": model.crown,
            "hardware": model.hardware(),
            "watchface_target": model.astrobox_id,
            "experimental": model.experimental,
        });
        if let Some(note) = model.quick_app_note {
            entry["quick_app_note"] = json!(note.to_string());
        }
        models.push(entry);
    }
    Ok(json!({"models": models}))
}

fn describe(instance: &str, model: &Model, version: &str, running: bool) -> Value {
    json!({
        "instance": instance,
        "model": model.board,
        "model_name": model.name,
        "version": version,
        "screen": model.screen,
        "watchface_target": model.astrobox_id,
        "running": running,
    })
}

pub(super) fn summary(info: &DeviceInfo) -> Result<Value> {
    Ok(describe(
        &info.instance,
        Model::find(&info.model)?,
        &info.version,
        info.pid.is_some(),
    ))
}

async fn list(host: &Host, filter: Filter) -> Result<Value> {
    let host = host.clone();
    let devices = tokio::task::spawn_blocking(move || host.devices()).await??;
    let matches = filter.matcher();
    let mut instances = Vec::new();
    let mut issues = Vec::new();
    let query = normalize(filter.query.as_deref().unwrap_or_default());
    for row in devices {
        let info = match row {
            Ok(info) => info,
            Err(issue) => {
                if normalize(&issue.instance).contains(&query) {
                    issues.push(issue);
                }
                continue;
            }
        };
        let model = Model::find(&info.model)?;
        if matches(model, &info.instance) {
            instances.push(describe(
                &info.instance,
                model,
                &info.version,
                info.pid.is_some(),
            ));
        }
    }
    Ok(json!({"instances": instances, "issues": issues}))
}

// Missing means keep the old setting. Only an explicit null clears setup.
fn supplied<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Config {
    /// 调试服务。停用保留设置，移除同时清除服务设置。
    #[serde(
        default,
        deserialize_with = "supplied",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "DebugService")]
    debug_service: Option<DebugService>,
    /// 授权首次虚拟配对确认和初始语言设置，如 {"language":"zh_CN"}。传 null 取消授权。
    #[serde(
        default,
        deserialize_with = "supplied",
        skip_serializing_if = "Option::is_none"
    )]
    development_setup: Option<Option<DevelopmentSetup>>,
}

impl From<Config> for ConfigUpdate {
    fn from(c: Config) -> Self {
        Self {
            debug_service: c.debug_service,
            development_setup: match c.development_setup {
                None => emulator::SetupChange::Keep,
                Some(None) => emulator::SetupChange::Clear,
                Some(Some(setup)) => emulator::SetupChange::Set(setup),
            },
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(extend("type" = "object"))]
enum Instances {
    List(Filter),
    /// 创建后保持关机。
    Create {
        /// 新实例名称，首字符为字母或数字
        #[schemars(extend("pattern" = "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,47}$"))]
        instance: String,
        /// emulator_models 返回的机型代号，例如 n67
        model: String,
        /// 省略时使用 default_version
        version: Option<String>,
        /// 本地原厂全量 OTA 路径。省略时按需下载。
        ota: Option<PathBuf>,
        config: Option<Config>,
    },
    /// 永久删除已停止的实例及全部存档。
    Delete {
        instance: String,
    },
}

#[derive(Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
struct Configure {
    instance: String,
    #[serde(flatten)]
    config: Config,
}

#[tool_router(router = instance_tools, vis = "pub(super)")]
impl Server {
    /// 按机型或代号查询固件版本、屏幕、可用硬件输入和表盘目标。
    #[tool(annotations(read_only_hint = true))]
    async fn emulator_models(&self, Parameters(p): Parameters<Filter>) -> CallToolResult {
        reply(models(p), "model_query_failed")
    }

    /// list 列出实例，create 从原厂固件创建关机实例，delete 永久删除已停机实例及其存档。
    #[tool(annotations(destructive_hint = true))]
    async fn emulator_instances(&self, Parameters(p): Parameters<Instances>) -> CallToolResult {
        match p {
            Instances::List(filter) => {
                reply(list(&self.host, filter).await, "instance_list_failed")
            }
            Instances::Create {
                instance,
                model,
                version,
                ota,
                config,
            } => {
                let create = async {
                    let settings = ConfigUpdate::from(config.unwrap_or_default());
                    let created = self
                        .host
                        .create(
                            &model,
                            version.as_deref(),
                            &instance,
                            ota.as_deref(),
                            settings,
                        )
                        .await?;
                    Ok(describe(
                        &instance,
                        Model::from_identity(&created)?,
                        &created.version,
                        false,
                    ))
                };
                device_reply(&instance, create.await, "instance_create_failed")
            }
            Instances::Delete { instance } => {
                self.on_device(&instance, |d| async move {
                    tokio::task::spawn_blocking(move || d.delete()).await??;
                    Ok(json!({"deleted":true}))
                })
                .await
            }
        }
    }

    /// 仅在停机时保存调试服务、开发初始化设置。未传字段保持原值，removed 会删除服务配置。
    #[tool(annotations(destructive_hint = true))]
    async fn emulator_config(&self, Parameters(p): Parameters<Configure>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            let config =
                tokio::task::spawn_blocking(move || d.update_config(p.config.into())).await??;
            Ok(json!({"config":config}))
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::from_value;

    #[test]
    fn config_distinguishes_omitted_values_and_explicit_resets() {
        let update: Configure =
            from_value(json!({"instance":"a","debug_service":"disabled"})).unwrap();
        assert!(update.config.development_setup.is_none());
        let reset: Configure =
            from_value(json!({"instance":"a","development_setup":null})).unwrap();
        assert!(matches!(reset.config.development_setup, Some(None)));
        assert!(from_value::<Configure>(json!({"instance":"a","debug_service":null})).is_err());
        assert!(from_value::<Instances>(json!({"action":"list","instance":"other"})).is_err());
    }
}
