use anyhow::{Context, Result};
use emulator::{
    Session,
    interconnect::{Cursor, PeerState},
    phone::{self, City, Notice, Query, Setting, Unit, Weather},
};
use serde::Deserialize;
use serde_json::{Value, to_value};
use std::path::PathBuf;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PhoneRequest {
    Apps,
    History {
        cursor: Option<Cursor>,
    },
    Peer {
        package: String,
        state: PeerState,
    },
    Text {
        package: String,
        text: String,
    },
    File {
        package: String,
        path: PathBuf,
    },
    Astrobox,
    Builtin,
    Disconnect,
    H4,
    Events {
        cursor: Option<phone::Cursor>,
    },
    Post {
        notice: Notice,
    },
    Withdraw {
        source: String,
        id: u32,
    },
    Weather {
        weather: Weather,
    },
    Cities,
    AddCity {
        city: City,
    },
    RemoveCity {
        city: City,
    },
    WeatherConfig,
    SetWeatherConfig {
        unit: Unit,
        alerts: bool,
    },
    Query {
        query: Query,
    },
    Configure {
        setting: Setting,
    },
    Reorder {
        snapshot: phone::Cursor,
        indices: Vec<usize>,
    },
}

impl PhoneRequest {
    pub async fn run(self, session: &Session) -> Result<Value> {
        let phone = session.companion();
        Ok(match self {
            Self::Apps => {
                let apps = session.registered_apps().await?;
                to_value(apps.into_iter().map(|a| a.package).collect::<Vec<_>>())?
            }
            Self::History { cursor } => {
                to_value(session.interconnect_messages(None, cursor.as_ref()).await?)?
            }
            Self::Peer { package, state } => {
                to_value(session.set_interconnect_peer(&package, state).await?)?
            }
            Self::Text { package, text } => to_value(
                session
                    .send_interconnect(&package, text.into_bytes())
                    .await?,
            )?,
            Self::File { package, path } => {
                let data = tokio::task::spawn_blocking(move || {
                    std::fs::read(&path).with_context(|| format!("无法读取 {}", path.display()))
                })
                .await??;
                to_value(session.send_interconnect(&package, data).await?)?
            }
            Self::Astrobox => to_value(phone.open_astrobox().await?)?,
            Self::Builtin => to_value(phone.connect().await?)?,
            Self::Disconnect => to_value(phone.disconnect().await?)?,
            Self::H4 => to_value(session.xring_hci_port().await?)?,
            Self::Events { cursor } => to_value(phone.events(cursor.as_ref()).await?)?,
            Self::Post { notice } => to_value(phone.post_notice(notice).await?)?,
            Self::Withdraw { source, id } => to_value(phone.withdraw_notice(&source, id).await?)?,
            Self::Weather { weather } => to_value(phone.send_weather(weather).await?)?,
            Self::Cities => to_value(phone.request_weather_locations().await?)?,
            Self::AddCity { city } => to_value(phone.add_weather_location(city).await?)?,
            Self::RemoveCity { city } => to_value(phone.remove_weather_location(city).await?)?,
            Self::WeatherConfig => to_value(phone.request_weather_config().await?)?,
            Self::SetWeatherConfig { unit, alerts } => {
                to_value(phone.set_weather_config(unit, alerts).await?)?
            }
            Self::Query { query } => to_value(phone.request(query).await?)?,
            Self::Configure { setting } => to_value(phone.configure(setting).await?)?,
            Self::Reorder { snapshot, indices } => {
                to_value(phone.reorder_apps(&snapshot, &indices).await?)?
            }
        })
    }
}
