//! One caller-supplied report per dispatch. The device decides which
//! locations to retain and which units and labels to present.
use super::check_text;
use anyhow::{Result, ensure};
use chrono::{DateTime, Datelike, FixedOffset, SecondsFormat};
use pb::xiaomi::protocol::{
    self, wear_packet,
    weather::{Payload, WeatherId as Command},
    weather_forecast as forecast,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Weather {
    pub published: DateTime<FixedOffset>,
    pub city: String,
    pub name: String,
    pub location_key: String,
    pub current_location: bool,
    pub report: Report,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Report {
    Current {
        condition: u8,
        celsius: i8,
        relative_humidity: u8,
        wind: Wind,
        uv_index: u8,
        air: Air,
        pressure_pa: Option<u32>,
    },
    Daily(Vec<Forecast>),
    Hourly(Vec<Forecast>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Forecast {
    pub low_c: i8,
    pub high_c: i8,
    pub condition_from: u8,
    pub condition_to: u8,
    pub air: Air,
    pub wind: Option<Wind>,
    pub sunlight: Option<(DateTime<FixedOffset>, DateTime<FixedOffset>)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Air {
    pub index: u16,
    pub label: String,
}

#[derive(Debug, Copy, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Wind {
    pub degrees: u16,
    pub beaufort: u8,
}

fn value(key: impl Into<String>, value: impl Into<i32>) -> protocol::KeyValue {
    // The shared AstroBox KeyValue uses int32. Firmware decodes this field
    // as sint32 for weather only (24 arrived as 12, 63 as -32). Supply the
    // ZigZag varint here. RangeValue already uses sint32 in the schema.
    let n = value.into();
    protocol::KeyValue {
        key: key.into(),
        value: (n << 1) ^ (n >> 31),
    }
}

fn timestamp(at: DateTime<FixedOffset>) -> Result<String> {
    ensure!(
        (1970..=9999).contains(&at.year())
            && at.offset().local_minus_utc() % 60 == 0
            && at.timestamp_subsec_millis() < 1000,
        "天气时间超出设备范围或偏移不是整分钟"
    );
    Ok(at.to_rfc3339_opts(SecondsFormat::Secs, false))
}

fn condition(code: u8) -> Result<u8> {
    ensure!(code <= 33, "天气现象编号应在 0 到 33 之间");
    Ok(code)
}

impl Air {
    fn encode(self) -> Result<protocol::KeyValue> {
        check_text("空气质量描述", &self.label, false)?;
        Ok(value(self.label, self.index))
    }
}

impl Wind {
    fn encode(self) -> Result<protocol::KeyValue> {
        ensure!(
            self.degrees < 360 && self.beaufort <= 17,
            "风向应为 0 到 359 度，风力应为 0 到 17 级"
        );
        Ok(value(self.degrees.to_string(), self.beaufort))
    }
}

impl Forecast {
    fn encode(self) -> Result<forecast::Data> {
        ensure!(self.low_c <= self.high_c, "最低气温高于最高气温");
        let sun_rise_set = match self.sunlight {
            Some((rise, set)) => {
                ensure!(rise < set, "日落时间必须晚于日出");
                Some(protocol::SunRiseSet {
                    sun_rise: timestamp(rise)?,
                    sun_set: timestamp(set)?,
                })
            }
            None => None,
        };
        Ok(forecast::Data {
            aqi: self.air.encode()?,
            weather: Some(protocol::RangeValue {
                from: condition(self.condition_from)?.into(),
                to: condition(self.condition_to)?.into(),
            }),
            temperature: Some(protocol::RangeValue {
                from: self.low_c.into(),
                to: self.high_c.into(),
            }),
            temperature_unit: "℃".to_owned(),
            sun_rise_set,
            wind_info: self.wind.map(Wind::encode).transpose()?,
        })
    }
}

// These are conservative phone-side batch limits. A firmware may display
// only a prefix of a successfully received report.
fn forecast_payload(id: protocol::WeatherId, rows: Vec<Forecast>, limit: usize) -> Result<Payload> {
    ensure!(
        (1..=limit).contains(&rows.len()),
        "预报条数应为 1 到 {limit}"
    );
    let list = rows
        .into_iter()
        .map(Forecast::encode)
        .collect::<Result<_>>()?;
    Ok(Payload::Forecast(protocol::WeatherForecast {
        id,
        data_list: forecast::data::List { list },
    }))
}

impl Weather {
    pub(super) fn packet(self) -> Result<protocol::WearPacket> {
        check_text("城市", &self.city, false)?;
        ensure!(self.city.len() <= 64, "城市名过长");
        location_fields(&self.location_key, &self.name)?;
        let id = protocol::WeatherId {
            pub_time: timestamp(self.published)?,
            city_name: self.city,
            location_name: self.name,
            location_key: self.location_key,
            is_current_location: Some(self.current_location),
        };
        let (command, payload) = match self.report {
            Report::Current {
                condition: code,
                celsius,
                relative_humidity,
                wind,
                uv_index,
                air,
                pressure_pa,
            } => {
                ensure!(relative_humidity <= 100, "相对湿度不能超过 100%");
                if let Some(p) = pressure_pa {
                    ensure!((1..=150_000).contains(&p), "气压超出范围 1 到 150000 Pa");
                }
                (
                    Command::LatestWeather,
                    Payload::Latest(protocol::WeatherLatest {
                        id,
                        weather: condition(code)?.into(),
                        temperature: value("℃", celsius),
                        humidity: value("%", relative_humidity),
                        wind_info: wind.encode()?,
                        uvindex: value("", uv_index),
                        aqi: air.encode()?,
                        alerts_list: protocol::alerts::List::default(),
                        pressure: pressure_pa.map(|p| p as f32),
                    }),
                )
            }
            Report::Daily(rows) => (Command::DailyForecast, forecast_payload(id, rows, 15)?),
            Report::Hourly(rows) => (Command::HourlyForecast, forecast_payload(id, rows, 24)?),
        };
        Ok(wrap(command, Some(payload)))
    }
}

fn wrap(command: Command, payload: Option<Payload>) -> protocol::WearPacket {
    protocol::WearPacket {
        r#type: wear_packet::Type::Weather as i32,
        id: command as u32,
        payload: Some(wear_packet::Payload::Weather(protocol::Weather { payload })),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct City {
    pub location_key: String,
    pub name: String,
}

fn location_fields(key: &str, name: &str) -> Result<()> {
    check_text("地点名", name, true)?;
    check_text("地点编号", key, true)?;
    // The N66 weather data record has a 32-byte key and two 64-byte names.
    ensure!(key.len() <= 32 && name.len() <= 64, "地点编号或名称过长");
    Ok(())
}

impl City {
    fn encode(self) -> Result<protocol::CityKey> {
        location_fields(&self.location_key, &self.name)?;
        Ok(protocol::CityKey {
            location_key: self.location_key,
            city_name: self.name,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    Celsius,
    Fahrenheit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Control {
    Cities,
    Add(City),
    Remove(City),
    ReadConfig,
    SetConfig { unit: Unit, alerts: bool },
}

impl Control {
    pub(super) fn packet(self) -> Result<protocol::WearPacket> {
        use protocol::{OptionalSwitcher, TemperatureUnit};
        Ok(match self {
            Self::Cities => wrap(Command::GetCityKeys, None),
            Self::Add(city) => wrap(Command::AddCityKey, Some(Payload::CityKey(city.encode()?))),
            Self::Remove(city) => wrap(
                Command::RemoveCityKeys,
                Some(Payload::CityKeyList(protocol::city_key::List {
                    list: vec![city.encode()?],
                })),
            ),
            Self::ReadConfig => wrap(Command::GetConfig, None),
            Self::SetConfig { unit, alerts } => {
                let unit = match unit {
                    Unit::Celsius => TemperatureUnit::Centigrade,
                    Unit::Fahrenheit => TemperatureUnit::Fahrenheit,
                };
                let alert = if alerts {
                    OptionalSwitcher::On
                } else {
                    OptionalSwitcher::Off
                };
                wrap(
                    Command::SetConfig,
                    Some(Payload::WeatherConfig(protocol::WeatherConfig {
                        temperature_unit: Some(unit as i32),
                        alert: Some(alert as i32),
                    })),
                )
            }
        })
    }
}

pub(super) fn response(weather: protocol::Weather) -> super::Reply {
    use super::Reply;
    match weather.payload {
        Some(Payload::WeatherConfig(c)) => Reply::WeatherConfig {
            unit: c.temperature_unit,
            alerts: c.alert,
        },
        Some(Payload::CityKeyList(cities)) => Reply::Cities(
            cities
                .list
                .into_iter()
                .map(|c| City {
                    location_key: c.location_key,
                    name: c.city_name,
                })
                .collect(),
        ),
        Some(_) => Reply::Data,
        None => Reply::Empty,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prost::Message;

    #[derive(Clone, PartialEq, Message)]
    struct ReceivedValue {
        #[prost(sint32, required, tag = "2")]
        number: i32,
    }

    #[test]
    fn weather_units_decode_as_signed_varints_on_the_device() -> Result<()> {
        for n in [-128, -17, -1, 0, 1, 24, 53, 63, 100, 128, 65535] {
            let bytes = value("℃", n).encode_to_vec();
            assert_eq!(ReceivedValue::decode(bytes.as_slice())?.number, n);
        }
        Ok(())
    }

    fn report(report: Report) -> Weather {
        Weather {
            published: "2026-12-30T06:07:08-03:30".parse().unwrap(),
            city: "北方".into(),
            name: "测试点".into(),
            location_key: "001234".into(),
            current_location: true,
            report,
        }
    }

    fn air() -> Air {
        Air {
            index: 42,
            label: "优".into(),
        }
    }

    #[test]
    fn location_operations_are_independent_and_config_keeps_switcher_values() -> Result<()> {
        let city = City {
            name: "深圳".into(),
            location_key: "008".into(),
        };
        assert_eq!(Control::Cities.packet()?.id, 5);
        assert_eq!(Control::Add(city.clone()).packet()?.id, 7);
        let remove = Control::Remove(city.clone()).packet()?;
        assert_eq!(remove.id, 8);
        let Some(wear_packet::Payload::Weather(data)) = remove.payload else {
            panic!()
        };
        assert_eq!(
            response(data),
            super::super::Reply::Cities(vec![city.clone()])
        );
        assert!(
            Control::Add(City {
                location_key: "1".repeat(33),
                ..city
            })
            .packet()
            .is_err()
        );
        let set = Control::SetConfig {
            unit: Unit::Fahrenheit,
            alerts: false,
        }
        .packet()?;
        assert_eq!(set.id, 10);
        let Some(wear_packet::Payload::Weather(data)) = set.payload else {
            panic!()
        };
        assert_eq!(
            response(data),
            super::super::Reply::WeatherConfig {
                unit: Some(2),
                alerts: Some(2)
            }
        );
        assert_eq!(Control::ReadConfig.packet()?.id, 9);
        Ok(())
    }

    #[test]
    fn current_round_trip_preserves_signed_temperature_units_and_offset() -> Result<()> {
        let current = Report::Current {
            condition: 14,
            celsius: -17,
            relative_humidity: 53,
            wind: Wind {
                degrees: 355,
                beaufort: 3,
            },
            uv_index: 2,
            air: air(),
            pressure_pa: Some(98_700),
        };
        let packet = report(current.clone()).packet()?;
        assert_eq!((packet.r#type, packet.id), (10, 0));
        let wire = packet.encode_to_vec();
        let Some(wear_packet::Payload::Weather(weather)) =
            protocol::WearPacket::decode(wire.as_slice())?.payload
        else {
            panic!()
        };
        let Some(Payload::Latest(row)) = weather.payload else {
            panic!()
        };
        assert_eq!(row.id.pub_time, "2026-12-30T06:07:08-03:30");
        assert_eq!(row.id.location_key, "001234");
        assert_eq!(row.temperature, value("℃", -17));
        assert_eq!(row.humidity, value("%", 53));
        assert_eq!(row.wind_info, value("355", 3));
        assert_eq!(row.pressure, Some(98_700.0));
        let mut invalid = report(current);
        if let Report::Current {
            relative_humidity, ..
        } = &mut invalid.report
        {
            *relative_humidity = 101;
        }
        assert!(invalid.packet().is_err());
        Ok(())
    }

    #[test]
    fn forecast_checks_the_entire_batch_and_keeps_the_supplied_order() -> Result<()> {
        let row = Forecast {
            low_c: -7,
            high_c: 2,
            condition_from: 7,
            condition_to: 0,
            air: air(),
            wind: None,
            sunlight: None,
        };
        assert!(report(Report::Daily(Vec::new())).packet().is_err());
        assert!(
            report(Report::Daily(vec![row.clone(); 16]))
                .packet()
                .is_err()
        );
        assert!(
            report(Report::Hourly(vec![row.clone(); 25]))
                .packet()
                .is_err()
        );
        let mut second = row.clone();
        second.low_c = 3;
        assert!(
            report(Report::Daily(vec![row.clone(), second.clone()]))
                .packet()
                .is_err()
        );
        second.high_c = 8;
        let rows = vec![row, second];
        assert_eq!(report(Report::Hourly(rows.clone())).packet()?.id, 2);
        let packet = report(Report::Daily(rows)).packet()?;
        assert_eq!(packet.id, 1);
        let Some(wear_packet::Payload::Weather(w)) = packet.payload else {
            panic!()
        };
        let Some(Payload::Forecast(f)) = w.payload else {
            panic!()
        };
        let rows = f.data_list.list;
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].temperature.unwrap().from, -7);
        assert_eq!(rows[0].weather.unwrap().to, 0);
        assert_eq!(rows[1].temperature.unwrap().to, 8);
        Ok(())
    }
}
