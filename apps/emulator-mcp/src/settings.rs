use crate::{DeviceAction, Server};
use emulator::settings::{Commit, SettingReading, Values};
use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use velalab_device_io::settings::{Key, Value as Input};

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Settings {
    /// 列出此固件的设置、可写权限和允许的取值。
    List {},
    /// live 和 published 分别表示运行值和已发布的属性。
    Get { key: Key },
    /// 写入一次，等待发布，支持时提交设备设置库全部待写项。
    Set {
        key: Key,
        /// 开关用布尔值，时长用毫秒或 automatic，时段用自午夜起算的本地分钟数。
        value: Input,
    },
}

fn domain(values: Values) -> Value {
    match values {
        Values::Switch => json!({"kind":"switch"}),
        Values::Mode { max } => json!({"kind":"mode","min":0,"max":max}),
        Values::Brightness { min, max } => json!({"kind":"brightness","min":min,"max":max}),
        Values::Milliseconds { choices, automatic } => {
            json!({"kind":"milliseconds","choices":choices,"automatic":automatic})
        }
        Values::LocalTimeWindow => json!({"kind":"local_time_window"}),
    }
}

pub(super) fn reading(r: &SettingReading) -> Value {
    let mut out = json!({"key":Key::from(r.key),"issues":{}});
    for (name, observed) in [("live", &r.live), ("published", &r.published)] {
        out[name] = match observed {
            Ok(v) => json!(v.map(Input::from)),
            Err(e) => {
                out["issues"][name] = json!(e);
                Value::Null
            }
        };
    }
    out
}

#[tool_router(router = settings_tools, vis = "pub(super)")]
impl Server {
    /// list 可在关机时查询固件支持的设置、取值和保存方式。读写需启用调试服务并以 debug:true 启动。get 读取运行值 live 和已发布属性 published。set 等待发布，支持时提交全部待保存设置。save 区分已确认、仅提交和固件自行保存。
    #[tool(annotations(destructive_hint = true))]
    async fn device_settings(
        &self,
        Parameters(p): Parameters<DeviceAction<Settings>>,
    ) -> CallToolResult {
        self.on_device(&p.instance, |device| async move {
            Ok(match p.action {
                Settings::List {} => {
                    let catalog = device.settings_catalog()?;
                    let entries = catalog.entries.into_iter().map(|d| json!({
                        "key": Key::from(d.key), "writable": d.writable, "values":domain(d.values)
                    })).collect::<Vec<_>>();
                    let save_mode = if catalog.can_commit {
                        "submit_all"
                    } else {
                        "firmware_managed"
                    };
                    json!({"entries":entries, "save_mode":save_mode})
                }
                Settings::Get { key } => {
                    let result = device.session()?.settings().read(key.into()).await?;
                    if let (Err(live), Err(published)) = (&result.live, &result.published) {
                        return Err(emulator::ErrorCode::ReadbackFailed
                            .with_message(format!("运行值与属性均读取失败，{live}，{published}"))
                            .into());
                    }
                    reading(&result)
                }
                Settings::Set { key, value } => {
                    let (result, saved) = device
                        .session()?
                        .settings()
                        .write_and_save(key.setting(value)?)
                        .await?;
                    let mut out = reading(&result);
                    out["save"] = json!(match saved {
                        Some(Commit::Confirmed) => "confirmed",
                        Some(Commit::Submitted) => "submitted",
                        None => "firmware_managed",
                    });
                    out
                }
            })
        })
        .await
    }
}
