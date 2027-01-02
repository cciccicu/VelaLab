use crate::{Server, device_reply, reply};
use anyhow::{Context, Result};
use emulator::{ConfigUpdate, DebugService, DevelopmentSetup, DeviceInfo, Host, Model};
use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Filter {
    /// 按板型代号或 AstroBox 资源 ID 精确筛选，省略时列出所有实例。
    model: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ModelQuery {
    /// 板型代号或 AstroBox 资源 ID，如 o66、o66gl、xmb10。共享资源 ID 选择标准版。
    model: Option<String>,
    /// 未指定 model 时，展开所有板型和固件。
    #[serde(default)]
    details: bool,
    /// 附带可模拟的硬件输入、单位和范围。建议指定 model。
    #[serde(default)]
    include_hardware: bool,
}

fn models(filter: ModelQuery) -> Result<Value> {
    let selected = filter.model.as_deref().map(Model::resolve).transpose()?;
    let presets: Vec<_> = match selected {
        Some(m) => vec![m],
        None => Model::presets(filter.details).collect(),
    };
    let mut models = Vec::with_capacity(presets.len());
    for model in presets {
        let default = model.versions.first().context("设备未设置默认固件")?;
        let mut entry = json!({
            "model": model.board,
            "model_name": model.name,
            "default_version": default.version,
            "canopus": model.canopus_support(),
            "variant_count": model.variants().count(),
            "screen": model.screen,
            "shape": model.shape,
            "astrobox_id": (!model.astrobox_id.is_empty()).then_some(model.astrobox_id),
            "experimental": model.experimental,
            "local_firmware_only": model.requires_local_firmware(),
        });
        if selected.is_some() {
            entry["variants"] = json!(
                model
                    .variants()
                    .map(|v| json!({
                        "model": v.board, "variant": v.variant().label,
                        "default_version": v.versions[0].version, "canopus": v.canopus_support(),
                    }))
                    .collect::<Vec<_>>()
            );
        }
        if filter.details || filter.include_hardware || selected.is_some() {
            entry["primary"] = json!(model.variant().primary);
            entry["alias"] = json!(model.alias());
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
        "astrobox_id": (!model.astrobox_id.is_empty()).then_some(model.astrobox_id),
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
    let selected = filter.model.as_deref().map(Model::resolve).transpose()?;
    let host = host.clone();
    let devices = tokio::task::spawn_blocking(move || host.devices()).await??;
    let mut instances = Vec::new();
    let mut issues = Vec::new();
    for row in devices {
        let info = match row {
            Ok(info) => info,
            Err(issue) => {
                issues.push(issue);
                continue;
            }
        };
        let model = Model::find(&info.model)?;
        if selected.is_none_or(|m| m.board == model.board) {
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
        /// 板型代号或 AstroBox 资源 ID，如 n67 或 xmb9p。共享 ID 选标准版。
        model: String,
        /// 省略时使用 default_version
        version: Option<String>,
        /// 本地原厂全量 OTA 路径。省略时按需下载；仅本地固件机型（local_firmware_only）必须提供。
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
        let host = match self.host() {
            Ok(host) => host,
            Err(e) => return reply(Err(e), "firmware_cache_failed"),
        };
        let result = tokio::task::spawn_blocking(move || -> anyhow::Result<Value> {
            Ok(match p {
                Firmware::List { model } => {
                    let selected = model.as_deref().map(Model::resolve).transpose()?;
                    let mut cache = host.firmware_cache()?;
                    cache.files.retain(|_, e| match selected {
                        Some(m) => e.versions.iter().any(|v| v.board == m.board),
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

    /// 列出机型和 Canopus 开发支持。canopus.default_supported 表示默认固件是否支持，其他固件请从 canopus.versions 选择。用 model 查看固件和同系列变体，details 展开全部板型。
    #[tool(annotations(read_only_hint = true))]
    async fn emulator_models(&self, Parameters(p): Parameters<ModelQuery>) -> CallToolResult {
        reply(models(p), "model_query_failed")
    }

    /// list 列出实例，create 从原厂固件创建关机实例，clone 克隆关机实例，reset 清除数据并恢复出厂，delete 永久删除实例。
    #[tool(annotations(destructive_hint = true))]
    async fn emulator_instances(&self, Parameters(p): Parameters<Instances>) -> CallToolResult {
        match p {
            Instances::List(filter) => {
                let result = match self.host() {
                    Ok(host) => list(&host, filter).await,
                    Err(e) => Err(e),
                };
                reply(result, "instance_list_failed")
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
                        .host()?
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
