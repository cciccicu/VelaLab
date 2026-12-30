use crate::{DeviceAction, Server};
use emulator::phone::{City, Cursor, Setting};
use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;
use velalab_device_io::phone::{Layout, Notice, Query, Unit, Weather};

pub(super) mod events;

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Companion {
    /// 在外部客户端断开后连接内置伴侣。
    Builtin {},
    /// 断开内置伴侣，仍可查看本次运行收到的事件。
    Disconnect {},
    /// 释放连接并打开本机 AstroBox，需在外部确认连接。
    Astrobox {},
    /// 请求系统信息，返回入队前的收包游标。
    Request {
        query: Query,
    },
    /// 查看本次运行保留的入站事件。首次可传 queued.before，续读传上一批的 cursor。
    Events {
        cursor: Option<Cursor>,
    },
    /// 通知至少要有标题或正文。默认来源 velalab、编号 1。
    Notify(Notice),
    /// 按来源和编号撤回通知，需与推送时的 source、id 一致。
    Withdraw {
        source: String,
        id: u32,
    },
    /// 从手机侧发起设置变更。phone_dnd 表示手机当下状态。
    Configure(Configure),
    /// 用当前连接最新 app_order 事件的 cursor 和从 0 开始的完整下标排列，包含隐藏应用。操作后重新查询。
    ReorderApps {
        snapshot: Cursor,
        indices: Vec<usize>,
    },
    /// 推送一份天气实况、逐日或逐时预报。
    SendWeather {
        weather: Weather,
    },
    /// 请求天气地点列表，从 events 读取 cities 上报。
    WeatherLocations {},
    AddWeatherLocation {
        location_key: String,
        name: String,
    },
    /// 从设备移除天气地点。用 weather_locations 查询对应编号和名称。
    RemoveWeatherLocation {
        location_key: String,
        name: String,
    },
    /// 请求温标和预警设置，从 events 读取 weather_config 上报。
    WeatherConfig {},
    SetWeatherConfig {
        unit: Unit,
        alerts: bool,
    },
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "setting", rename_all = "snake_case", deny_unknown_fields)]
enum Configure {
    AppLayout {
        layout: Layout,
    },
    SyncDnd {
        enabled: bool,
    },
    PhoneDnd {
        enabled: bool,
    },
    Notifications {
        auto_screen: bool,
        only_lockscreen: bool,
        only_wear: Option<bool>,
    },
}

impl From<Configure> for Setting {
    fn from(value: Configure) -> Self {
        match value {
            Configure::AppLayout { layout } => Self::AppLayout(layout.into()),
            Configure::SyncDnd { enabled } => Self::SyncDnd(enabled),
            Configure::PhoneDnd { enabled } => Self::PhoneDnd(enabled),
            Configure::Notifications {
                auto_screen,
                only_lockscreen,
                only_wear,
            } => Self::Notifications {
                auto_screen,
                only_lockscreen,
                only_wear,
            },
        }
    }
}

#[tool_router(router = companion_tools, vis = "pub(super)")]
impl Server {
    /// 管理手机连接，模拟系统查询、通知、天气和设置。queued 只表示请求入队。把 queued.before 传给 events 的 cursor，按 link 和 reply.type 核对设备上报，留意 missed。快应用通信使用 device_interconnect。
    #[tool(annotations(destructive_hint = true))]
    async fn device_companion(
        &self,
        Parameters(p): Parameters<DeviceAction<Companion>>,
    ) -> CallToolResult {
        self.on_session(&p.instance, |session| async move {
            let phone = session.companion();
            let ack = match p.action {
                Companion::Builtin {} => {
                    phone.connect().await?;
                    return Ok(json!({"bluetooth":"connected"}));
                }
                Companion::Disconnect {} => {
                    phone.disconnect().await?;
                    return Ok(json!({"bluetooth":"disconnected"}));
                }
                Companion::Astrobox {} => {
                    phone.open_astrobox().await?;
                    return Ok(json!({"bluetooth":"astrobox"}));
                }
                Companion::Events { cursor } => {
                    return Ok(json!(events::Batch::from(
                        phone.events(cursor.as_ref()).await?
                    )));
                }
                Companion::Request { query } => phone.request(query.into()).await?,
                Companion::Notify(n) => phone.post_notice(n.into()).await?,
                Companion::Withdraw { source, id } => phone.withdraw_notice(&source, id).await?,
                Companion::Configure(c) => phone.configure(c.into()).await?,
                Companion::ReorderApps { snapshot, indices } => {
                    phone.reorder_apps(&snapshot, &indices).await?
                }
                Companion::SendWeather { weather } => phone.send_weather(weather.into()).await?,
                Companion::WeatherLocations {} => phone.request_weather_locations().await?,
                Companion::AddWeatherLocation { location_key, name } => {
                    phone
                        .add_weather_location(City { location_key, name })
                        .await?
                }
                Companion::RemoveWeatherLocation { location_key, name } => {
                    phone
                        .remove_weather_location(City { location_key, name })
                        .await?
                }
                Companion::WeatherConfig {} => phone.request_weather_config().await?,
                Companion::SetWeatherConfig { unit, alerts } => {
                    phone.set_weather_config(unit.into(), alerts).await?
                }
            };
            Ok(json!({"queued":ack}))
        })
        .await
    }
}
