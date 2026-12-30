//! MCP reports identify the observed event directly, including unsolicited updates.
use emulator::phone::{
    self, App, City, Cursor, HourMinute, Notification, Reading, Reply, Sport, Vibration,
};
use schemars::JsonSchema;
use serde::Serialize;

#[derive(Serialize, JsonSchema)]
pub(crate) struct Batch {
    cursor: Cursor,
    missed: u64,
    events: Vec<Event>,
}

#[derive(Serialize, JsonSchema)]
struct Event {
    cursor: Cursor,
    link: u64,
    time: String,
    #[schemars(extend("enum" = ["system","notification","weather"]))]
    service: &'static str,
    command: u32,
    reply: Report,
}

impl From<phone::Batch> for Batch {
    fn from(batch: phone::Batch) -> Self {
        let events = batch
            .events
            .into_iter()
            .map(|event| Event {
                cursor: event.cursor,
                link: event.link,
                time: event.time.to_rfc3339(),
                service: match event.service {
                    phone::Service::System => "system",
                    phone::Service::Notification => "notification",
                    phone::Service::Weather => "weather",
                },
                command: event.command,
                reply: event.reply.into(),
            })
            .collect();
        Self {
            cursor: batch.cursor,
            missed: batch.missed,
            events,
        }
    }
}

#[derive(Serialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Report {
    Battery {
        percent: u32,
        charging: Option<i32>,
    },
    BasicStatus {
        battery: Option<u32>,
        charging: bool,
        wearing: bool,
        sleeping: bool,
    },
    StatusChanged {
        charging: Option<i32>,
        wearing: Option<i32>,
        sleeping: Option<i32>,
    },
    Wear {
        state: i32,
    },
    Storage {
        used: u64,
        total: u64,
    },
    Preferences {
        notification: Option<Notification>,
        sync_dnd: Option<bool>,
        wear_mode: Option<i32>,
        disconnect_alert: Option<bool>,
    },
    Quiet {
        mode: i32,
        start: Option<HourMinute>,
        end: Option<HourMinute>,
        repeat_days: Option<u32>,
    },
    AppLayout {
        layout: i32,
        supported: Option<u32>,
    },
    Vibration {
        items: Vec<Vibration>,
    },
    AppOrder {
        items: Vec<App>,
    },
    Sports {
        items: Vec<Sport>,
        shortcut: Option<i32>,
    },
    ListTooLong {
        count: usize,
    },
    ErrorCode {
        code: i32,
    },
    WeatherConfig {
        unit: Option<i32>,
        alerts: Option<i32>,
    },
    Cities {
        items: Vec<City>,
    },
    Data,
    Empty,
}

impl From<Reply> for Report {
    fn from(reply: Reply) -> Self {
        match reply {
            Reply::System(reading) => match reading {
                Reading::Battery { percent, charging } => Self::Battery { percent, charging },
                Reading::Status {
                    battery,
                    charging,
                    wearing,
                    sleeping,
                } => Self::BasicStatus {
                    battery,
                    charging,
                    wearing,
                    sleeping,
                },
                Reading::Changed {
                    charging,
                    wearing,
                    sleeping,
                } => Self::StatusChanged {
                    charging,
                    wearing,
                    sleeping,
                },
                Reading::Wearing(state) => Self::Wear { state },
                Reading::Storage { used, total } => Self::Storage { used, total },
                Reading::Preferences {
                    notification,
                    sync_dnd,
                    wear_mode,
                    disconnect_alert,
                } => Self::Preferences {
                    notification,
                    sync_dnd,
                    wear_mode,
                    disconnect_alert,
                },
                Reading::Timing {
                    mode,
                    start,
                    end,
                    repeat_days,
                } => Self::Quiet {
                    mode,
                    start,
                    end,
                    repeat_days,
                },
                Reading::AppLayout { layout, supported } => Self::AppLayout { layout, supported },
                Reading::Vibration(items) => Self::Vibration { items },
                Reading::AppOrder(items) => Self::AppOrder { items },
                Reading::Sports { items, shortcut } => Self::Sports { items, shortcut },
                Reading::ListTooLong { count } => Self::ListTooLong { count },
            },
            Reply::ErrorCode(code) => Self::ErrorCode { code },
            Reply::WeatherConfig { unit, alerts } => Self::WeatherConfig { unit, alerts },
            Reply::Cities(items) => Self::Cities { items },
            Reply::Data => Self::Data,
            Reply::Empty => Self::Empty,
        }
    }
}
