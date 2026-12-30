//! App-facing companion values. The companion crate owns all packet handling.
use chrono::{DateTime, FixedOffset, Local};
use emulator::phone;
use serde::Deserialize;

macro_rules! choices {
    ($ty:ident { $($item:ident),+ $(,)? }) => {
        #[derive(Clone, Copy, clap::ValueEnum, Deserialize)]
        #[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
        #[serde(rename_all = "snake_case")]
        pub enum $ty { $($item,)+ }

        impl From<$ty> for phone::$ty {
            fn from(value: $ty) -> Self {
                match value { $($ty::$item => Self::$item,)+ }
            }
        }
    }
}

choices!(Query {
    Battery,
    BasicStatus,
    Wear,
    Storage,
    Preferences,
    Quiet,
    AppLayout,
    Vibration,
    AppOrder,
    Sports,
    DndSync,
    Notifications,
});
choices!(Layout {
    List,
    Grid,
    GridWithText
});
choices!(Unit {
    Celsius,
    Fahrenheit
});

fn source() -> String {
    "velalab".into()
}
fn first_id() -> u32 {
    1
}

#[derive(clap::Args, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Notice {
    /// 通知来源，与 id 共同标识通知
    #[arg(long, default_value_t=source())]
    #[serde(default = "source")]
    source: String,
    #[arg(long, default_value_t=first_id())]
    #[serde(default = "first_id")]
    id: u32,
    /// 省略时使用来源名
    #[arg(long)]
    app_name: Option<String>,
    #[arg(long, default_value = "")]
    #[serde(default)]
    title: String,
    #[arg(long, default_value = "")]
    #[serde(default)]
    subtitle: String,
    #[arg(long, default_value = "")]
    #[serde(default)]
    text: String,
    /// RFC 3339 时间，默认使用宿主机当前时间
    #[arg(long)]
    time: Option<DateTime<FixedOffset>>,
}

impl From<Notice> for phone::Notice {
    fn from(n: Notice) -> Self {
        Self {
            app_name: n.app_name.unwrap_or_else(|| n.source.clone()),
            source: n.source,
            id: n.id,
            title: n.title,
            subtitle: n.subtitle,
            text: n.text,
            time: n.time.unwrap_or_else(|| Local::now().fixed_offset()),
        }
    }
}

#[derive(Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Weather {
    published: DateTime<FixedOffset>,
    city: String,
    name: String,
    location_key: String,
    current_location: bool,
    report: Report,
}

#[derive(Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Report {
    Current {
        condition: u8,
        celsius: i8,
        relative_humidity: u8,
        wind: phone::Wind,
        uv_index: u8,
        air: phone::Air,
        pressure_pa: Option<u32>,
    },
    Daily {
        items: Vec<phone::Forecast>,
    },
    Hourly {
        items: Vec<phone::Forecast>,
    },
}

impl From<Weather> for phone::Weather {
    fn from(w: Weather) -> Self {
        let report = match w.report {
            Report::Current {
                condition,
                celsius,
                relative_humidity,
                wind,
                uv_index,
                air,
                pressure_pa,
            } => phone::Report::Current {
                condition,
                celsius,
                relative_humidity,
                wind,
                uv_index,
                air,
                pressure_pa,
            },
            Report::Daily { items } => phone::Report::Daily(items),
            Report::Hourly { items } => phone::Report::Hourly(items),
        };
        Self {
            published: w.published,
            city: w.city,
            name: w.name,
            location_key: w.location_key,
            current_location: w.current_location,
            report,
        }
    }
}
