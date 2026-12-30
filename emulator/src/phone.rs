//! Phone-side actions and the watch's independent event history.
use crate::{ErrorCode, Session};
use anyhow::{Result, bail, ensure};
use companion::{
    Operation, Outcome,
    phone::{Command, system::ReorderApps, weather::Control},
};
use serde::{Deserialize, Serialize};

pub use companion::phone::{
    Notice, Reply, Service,
    system::{App, HourMinute, Layout, Notification, Query, Reading, Setting, Sport, Vibration},
    weather::{Air, City, Forecast, Report, Unit, Weather, Wind},
};

pub struct Companion<'a>(&'a Session);

impl Session {
    pub fn companion(&self) -> Companion<'_> {
        Companion(self)
    }
}

/// History is local to one run and survives a Bluetooth reconnect.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Cursor {
    pub session: String,
    pub sequence: u64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Queued {
    pub before: Cursor,
    pub link: u64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Event {
    pub cursor: Cursor,
    pub link: u64,
    pub time: chrono::DateTime<chrono::Utc>,
    pub service: Service,
    pub command: u32,
    pub reply: Reply,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Batch {
    pub events: Vec<Event>,
    pub cursor: Cursor,
    pub missed: u64,
}

impl Companion<'_> {
    pub async fn connect(&self) -> Result<()> {
        let Outcome::Connection { connected: true } = self.0.radio(Operation::Connect).await?
        else {
            bail!("内置伴侣未连接");
        };
        Ok(())
    }

    pub async fn disconnect(&self) -> Result<()> {
        let Outcome::Connection { connected: false } = self.0.radio(Operation::Disconnect).await?
        else {
            bail!("断开内置伴侣响应无效");
        };
        Ok(())
    }

    /// Opens the OS URL handler. This does not confirm an AstroBox connection.
    pub async fn open_astrobox(&self) -> Result<()> {
        let Outcome::AstroBoxOpened = self.0.radio(Operation::OpenAstroBox).await? else {
            bail!("AstroBox 接管响应无效");
        };
        Ok(())
    }

    fn cursor(&self, sequence: u64) -> Cursor {
        Cursor {
            session: self.0.id().to_owned(),
            sequence,
        }
    }

    fn sequence(&self, cursor: &Cursor) -> Result<u64> {
        ensure!(
            cursor.session == self.0.id(),
            ErrorCode::SessionChanged.with_message("伴侣游标属于另一次运行")
        );
        Ok(cursor.sequence)
    }

    async fn enqueue(&self, command: Command) -> Result<Queued> {
        let Outcome::PhoneQueued { before, link } =
            self.0.radio(Operation::Phone(Box::new(command))).await?
        else {
            bail!("伴侣入队响应无效");
        };
        Ok(Queued {
            before: self.cursor(before),
            link,
        })
    }

    /// Reads retained events even when disconnected. A later event is
    /// not necessarily a response to the command that returned the cursor.
    pub async fn events(&self, after: Option<&Cursor>) -> Result<Batch> {
        let after = after.map(|c| self.sequence(c)).transpose()?.unwrap_or(0);
        let Outcome::PhoneEvents { batch } = self.0.radio(Operation::PhoneEvents { after }).await?
        else {
            bail!("伴侣收包响应无效");
        };
        Ok(Batch {
            events: batch
                .events
                .into_iter()
                .map(|e| Event {
                    cursor: self.cursor(e.sequence),
                    link: e.link,
                    time: e.time,
                    service: e.service,
                    command: e.command,
                    reply: e.reply,
                })
                .collect(),
            cursor: self.cursor(batch.next),
            missed: batch.lost,
        })
    }

    pub async fn post_notice(&self, notice: Notice) -> Result<Queued> {
        self.enqueue(Command::Post(notice)).await
    }

    pub async fn withdraw_notice(&self, source: &str, id: u32) -> Result<Queued> {
        self.enqueue(Command::Withdraw {
            source: source.to_owned(),
            id,
        })
        .await
    }

    pub async fn send_weather(&self, weather: Weather) -> Result<Queued> {
        self.enqueue(Command::Weather(weather)).await
    }

    pub async fn request_weather_locations(&self) -> Result<Queued> {
        self.enqueue(Command::WeatherControl(Control::Cities)).await
    }

    pub async fn add_weather_location(&self, city: City) -> Result<Queued> {
        self.enqueue(Command::WeatherControl(Control::Add(city)))
            .await
    }

    pub async fn remove_weather_location(&self, city: City) -> Result<Queued> {
        self.enqueue(Command::WeatherControl(Control::Remove(city)))
            .await
    }

    pub async fn request_weather_config(&self) -> Result<Queued> {
        self.enqueue(Command::WeatherControl(Control::ReadConfig))
            .await
    }

    pub async fn set_weather_config(&self, unit: Unit, alerts: bool) -> Result<Queued> {
        self.enqueue(Command::WeatherControl(Control::SetConfig { unit, alerts }))
            .await
    }

    pub async fn request(&self, query: Query) -> Result<Queued> {
        self.enqueue(Command::Query(query)).await
    }

    pub async fn configure(&self, setting: Setting) -> Result<Queued> {
        self.enqueue(Command::Configure(setting)).await
    }

    /// Pass the latest AppOrder event cursor from this connection.
    /// Each reorder consumes the snapshot. Request the updated order again.
    pub async fn reorder_apps(&self, snapshot: &Cursor, indices: &[usize]) -> Result<Queued> {
        self.enqueue(Command::ReorderApps(ReorderApps {
            snapshot: self.sequence(snapshot)?,
            indices: indices.to_vec(),
        }))
        .await
    }
}
