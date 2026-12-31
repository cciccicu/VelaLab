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

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ModelQuery {
    /// 按机型名称、设备代号或表盘目标查找，如 n67。省略时列出全部机型。
    query: Option<String>,
    /// 列出可选版本、按键与屏幕细节。指定 query 时也会返回这些字段。
    #[serde(default)]
    details: bool,
    /// 附带各机型可模拟的硬件输入、单位和范围。建议先用 query 缩小范围。
    #[serde(default)]
    include_hardware: bool,
}

fn matcher(query: &str) -> impl Fn(&Model, &str) -> bool {
    let query = normalize(query);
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

fn models(filter: ModelQuery) -> Result<Value> {
    let matches = matcher(filter.query.as_deref().unwrap_or_default());
    let mut models = Vec::with_capacity(MODELS.len());
    for model in MODELS.iter().filter(|m| matches(m, "")) {
        let default = model.versions.first().context("设备未设置默认固件")?;
        let mut entry = json!({
            "model": model.board,
            "model_name": model.name,
            "default_version": default.version,

            "screen": model.screen,
            "shape": model.shape,
            "watchface_target": model.astrobox_id,
            "experimental": model.experimental,
        });
        if filter.details
            || filter.include_hardware
            || filter.query.as_ref().is_some_and(|q| !q.trim().is_empty())
        {
            entry["versions"] = json!(model.versions.iter().map(|f| f.version).collect::<Vec<_>>());
            entry["corner_radius"] = json!(model.corner_radius);
            entry["buttons"] = json!(model.buttons);
            entry["crown"] = json!(model.crown);
        }
        if filter.include_hardware {
            entry["hardware"] = json!(model.hardware());
        }
        let notes = model.quick_app_notes();
        if !notes.is_empty() {
            entry["quick_app_notes"] = json!(notes);
        }
        models.push(entry);
    }
    Ok(json!({"models": models}))
}

fn describe(
    instance: &str,
    display_name: &str,
    model: &Model,
    version: &str,
    running: bool,
) -> Value {
    json!({
        "instance": instance,
        "display_name": display_name,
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
        &info.display_name,
        Model::find(&info.model)?,
        &info.version,
        info.pid.is_some(),
    ))
}

async fn list(host: &Host, filter: Filter) -> Result<Value> {
    let host = host.clone();
    let devices = tokio::task::spawn_blocking(move || host.devices()).await??;
    let matches = matcher(filter.query.as_deref().unwrap_or_default());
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
        if matches(model, &info.instance) || normalize(&info.display_name).contains(&query) {
            instances.push(describe(
                &info.instance,
                &info.display_name,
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
    /// 设备显示名称，可以包含中文和空格。操作设备时始终使用 instance。
    #[serde(
        default,
        deserialize_with = "supplied",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "String")]
    display_name: Option<String>,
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
            display_name: c.display_name,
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
    /// 从已关机的 instance 克隆出独立实例 destination。
    Clone {
        instance: String,
        destination: String,
        display_name: Option<String>,
    },
    /// 永久清除指定关机实例的数据并用原厂固件重建。必须明确确认。
    Reset {
        instance: String,
        confirm: bool,
        ota: Option<PathBuf>,
    },
    List(Filter),
    /// 创建后保持关机。
    Create {
        /// 稳定的实例标识，例如 band10。显示名称由 config.display_name 设置。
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

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(extend("type" = "object"))]
enum Firmware {
    List {
        model: Option<String>,
    },
    /// 删除已核验的受管缓存。同一份固件可能被多个型号共用。
    Remove {
        model: String,
        version: String,
    },
}

#[tool_router(router = instance_tools, vis = "pub(super)")]
impl Server {
    /// 统计当前固件缓存，按完整包去重。remove 仅移除指定机型、版本的受管全量包，不会删除本地源文件。
    #[tool(annotations(destructive_hint = true))]
    async fn emulator_firmware(&self, Parameters(p): Parameters<Firmware>) -> CallToolResult {
        let host = self.host.clone();
        let result = tokio::task::spawn_blocking(move || -> anyhow::Result<Value> {
            Ok(match p {
                Firmware::List { model } => {
                    let mut cache = host.firmware_cache()?;
                    cache.files.retain(|_, e| match &model {
                        Some(board) => e.versions.iter().any(|v| v.board == board),
                        None => e.state != emulator::CacheState::Missing,
                    });
                    cache.cached_bytes = cache.files.values().map(|e| e.cached_bytes).sum();
                    json!({"cache":cache})
                }
                Firmware::Remove { model, version } => {
                    json!({"removal":host.remove_cached_firmware(&model, &version)?})
                }
            })
        })
        .await;
        reply(
            result.unwrap_or_else(|e| Err(e.into())),
            "firmware_cache_failed",
        )
    }

    /// 查找机型及默认固件。用 query 看具体机型的可选版本。创建实例使用 model。
    #[tool(annotations(read_only_hint = true))]
    async fn emulator_models(&self, Parameters(p): Parameters<ModelQuery>) -> CallToolResult {
        reply(models(p), "model_query_failed")
    }

    /// list 列出实例，create 从原厂固件创建关机实例，clone 克隆关机实例，reset 清除数据并恢复出厂，delete 永久删除实例。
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
                        created.display_name.as_deref().unwrap_or(&instance),
                        Model::from_identity(&created)?,
                        &created.version,
                        false,
                    ))
                };
                device_reply(&instance, create.await, "instance_create_failed")
            }
            Instances::Clone { instance, destination, display_name } => {
                self.on_device(&instance, |d| async move {
                    let id = destination.clone();
                    let copy = tokio::task::spawn_blocking(move || d.offline()?.clone_to(&id, display_name)).await??;
                    Ok(json!({"destination":destination,"model":copy.board,"version":copy.version}))
                }).await
            }
            Instances::Reset { instance, confirm, ota } => {
                self.on_device(&instance, |d| async move {
                    anyhow::ensure!(confirm,"恢复出厂设置需要 confirm:true");
                    let reset = tokio::task::spawn_blocking(move || d.offline()?.factory_reset(ota.as_deref())).await??;
                    Ok(json!({"reset":true,"cleanup_error":reset.cleanup_error.map(|e|e.to_string())}))
                }).await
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

    /// 停机时修改显示名称、调试服务和开发初始化设置。未传字段保持原值，removed 会删除服务配置。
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
