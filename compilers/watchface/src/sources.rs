//! Names for native two-byte sources, in project byte order. The related
//! Lua keys are for discovery. Firmware, hardware, permissions and synced
//! data still determine whether a particular value is available.
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueType {
    Integer,
    Decimal,
    Text,
}

#[derive(Debug, Serialize)]
pub struct DataSource {
    pub name: &'static str,
    pub code: &'static str,
    /// Name in a native description.xml / manifest.xml. Raw project
    /// codes ("0811") and XML words ("1108") have opposite byte order.
    pub manifest: Option<&'static str>,
    /// Lua topics are a separate vocabulary. None means that we have
    /// no safe, directly usable subscription to recommend.
    pub dataman: Option<&'static str>,
    pub value_type: ValueType,
    /// Fixed labels indexed by the raw reading. Duplicate labels may
    /// correspond to different clock rules and retain separate indices.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub abbreviations: Option<&'static [&'static str]>,
}

impl DataSource {
    pub(crate) fn native_code(&self) -> anyhow::Result<[u8; 2]> {
        Ok(u16::from_str_radix(self.code, 16)?.to_be_bytes())
    }
}

const fn native(
    name: &'static str,
    code: &'static str,
    manifest: Option<&'static str>,
) -> DataSource {
    DataSource {
        name,
        code,
        manifest,
        dataman: None,
        value_type: ValueType::Integer,
        abbreviations: None,
    }
}

const fn source(name: &'static str, code: &'static str, key: &'static str) -> DataSource {
    DataSource {
        dataman: Some(key),
        ..native(name, code, Some(key))
    }
}

const fn decimal(name: &'static str, code: &'static str, key: &'static str) -> DataSource {
    DataSource {
        value_type: ValueType::Decimal,
        ..source(name, code, key)
    }
}

// Native %s fields may have similarly named Lua topics which return
// numbers, not strings. Do not suggest using them as text subscriptions.
const fn text(name: &'static str, code: &'static str, key: &'static str) -> DataSource {
    DataSource {
        value_type: ValueType::Text,
        ..native(name, code, Some(key))
    }
}

pub(crate) const WORLD_CITY: [u8; 2] = [0x40, 0x14];

// The menu and clock can disagree about offsets, including RIO and
// summer NYC. Only the index and abbreviation agree across both paths.
const ZONES: &[&str] = &[
    "GMT", "WLG", "SYD", "TYO", "SEL", "BJS", "HKG", "SIN", "BKK", "DEL", "ISB", "DXB", "MOW",
    "CAI", "CPT", "PAR", "LON", "NYC", "CHI", "LAX", "HNL", "ATH", "THR", "RGN", "RIO", "NZDT",
    "IDLE", "NZT", "AESST", "EAST", "GST", "EEST", "CEST", "EET", "PAR", "LON", "CET", "FWT",
    "WEST", "WET", "NYC", "CHI", "LAX",
];

/// A separate icon index on recent renderers. Even when the current
/// conditions are unknown it selects a different frame for day and night.
pub(crate) const WEATHER_ICON: [u8; 2] = [0x78, 0x32];

pub(crate) fn unknown_weather(code: [u8; 2]) -> Option<std::ops::Range<i32>> {
    match code {
        [0x30, 0x31] => Some(99..100),
        WEATHER_ICON => Some(38..40),
        _ => None,
    }
}

pub(crate) fn by_code([a, b]: [u8; 2]) -> Option<&'static DataSource> {
    let code = format!("{a:02X}{b:02X}");
    DATA_SOURCES.iter().find(|s| s.code == code)
}

pub(crate) fn value_type(code: [u8; 2]) -> Option<ValueType> {
    by_code(code).map(|s| s.value_type)
}

/// Local time, calendar, adjacent dates and world time are sampled from
/// the clock. They are available when the firmware creates a new branch.
pub(crate) fn clock(code: [u8; 2]) -> bool {
    matches!(code[1], 0x11..=0x14)
}

/// Number of independently addressable decimal columns. The consecutive
/// source IDs after the value are ordered from units to the highest place.
pub(crate) fn digits(code: [u8; 2]) -> Option<u8> {
    match code {
        [0x08 | 0x10 | 0x18 | 0x28 | 0x30, 0x11 | 0x14]
        | [0x20, 0x11]
        | [0x10 | 0x18 | 0x30, 0x12]
        | [0x28 | 0x30 | 0x38 | 0x40 | 0x58 | 0x60, 0x13]
        | [0x08, 0x24] => Some(2),
        [0x08, 0x12] => Some(4),
        [0x08, 0x21 | 0x23] => Some(5),
        [0x08, 0x29] => Some(3),
        _ => None,
    }
}

/// Small domains can be displayed as a single field when no independent
/// place values exist. Never index a sheet with an unrestricted sensor value.
pub(crate) fn last_index(code: [u8; 2]) -> Option<u8> {
    // A tens column has a smaller domain than an arbitrary decimal place.
    match code {
        [0x0a | 0x32, 0x11 | 0x14] => return Some(2),
        [0x2a, 0x11 | 0x14] | [0x12 | 0x32, 0x12] => return Some(1),
        [0x12 | 0x1a, 0x11 | 0x14] => return Some(5),
        [0x1a, 0x12] | [0x2a | 0x32 | 0x3a | 0x42 | 0x5a | 0x62, 0x13] => return Some(3),
        _ => {}
    }
    let [a, b] = code;
    let place = a & 7;
    if place > 0 && digits([a - place, b]).is_some_and(|n| place <= n) {
        return Some(9);
    }
    match code {
        WORLD_CITY => Some((ZONES.len() - 1) as u8),
        [0x08, 0x41] | [0x28 | 0x60, 0x31] => Some(100),
        [0x08 | 0x30, 0x11 | 0x14] | [0x08, 0x51] | [0xb0 | 0xc0, 0x31] => Some(23),
        [0x10 | 0x18, 0x11 | 0x14] | [0x10, 0x51] | [0xb8 | 0xc8, 0x31] => Some(59),
        [0x20, 0x11] => Some(99),
        [0x10 | 0x20, 0x34] | [0x28, 0x11 | 0x14] | [0x10 | 0x30, 0x12] => Some(12),
        [0x20, 0x12] | [0x48 | 0x50, 0x13] => Some(7),
        [0x18 | 0x38, 0x12] | [0x28 | 0x30 | 0x38 | 0x40 | 0x58 | 0x60, 0x13] => Some(31),
        [0x20, 0x13] => Some(8),
        [0x08 | 0x10 | 0x18, 0x13] | [0x20, 0x14] => Some(1),
        _ => None,
    }
}

pub const DATA_SOURCES: &[DataSource] = &[
    source("@hour", "0811", "timeHour"),
    source("@hour_ones", "0911", "timeHourLow"),
    source("@hour_tens", "0A11", "timeHourHigh"),
    source("@minute", "1011", "timeMinute"),
    source("@minute_ones", "1111", "timeMinuteLow"),
    source("@minute_tens", "1211", "timeMinuteHigh"),
    source("@second", "1811", "timeSecond"),
    source("@second_ones", "1911", "timeSecondLow"),
    source("@second_tens", "1A11", "timeSecondHigh"),
    source("@centisecond", "2011", "timeCentiSecond"),
    source("@centisecond_ones", "2111", "timeCentiSecondLow"),
    source("@centisecond_tens", "2211", "timeCentiSecondHigh"),
    source("@hour12", "2811", "timeHour12H"),
    native("@hour12_ones", "2911", None),
    native("@hour12_tens", "2A11", None),
    native("@hour24", "3011", Some("timeHour24H")),
    native("@hour24_ones", "3111", None),
    native("@hour24_tens", "3211", None),
    source("@year", "0812", "dateYear"),
    source("@year_ones", "0912", "dateYearDigit1"),
    source("@year_tens", "0A12", "dateYearDigit2"),
    source("@year_hundreds", "0B12", "dateYearDigit3"),
    source("@year_thousands", "0C12", "dateYearDigit4"),
    DataSource {
        // The native selection indexes the raw month. Do not shift January to zero.
        abbreviations: Some(&[
            "---", "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV",
            "DEC",
        ]),
        ..source("@month", "1012", "dateMonth")
    },
    source("@month_ones", "1112", "dateMonthLow"),
    source("@month_tens", "1212", "dateMonthHigh"),
    source("@day", "1812", "dateDay"),
    source("@day_ones", "1912", "dateDayLow"),
    source("@day_tens", "1A12", "dateDayHigh"),
    DataSource {
        abbreviations: Some(&["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"]),
        ..source("@weekday", "2012", "dateWeek")
    },
    source("@lunar_year", "2812", "dateLunarYear"),
    source("@lunar_month", "3012", "dateLunarMonth"),
    native("@lunar_month_ones", "3112", Some("dateLunarMonthLow")),
    native("@lunar_month_tens", "3212", Some("dateLunarMonthHigh")),
    source("@lunar_day", "3812", "dateLunarDay"),
    text("@lunar_year_text", "4012", "dateLunarStringYear"),
    text("@lunar_month_text", "4812", "dateLunarStringMonth"),
    text("@lunar_day_text", "5012", "dateLunarStringDay"),
    text("@weekday_cn_short", "5812", "dateWeekStringShortCN"),
    text("@weekday_cn", "5912", "dateWeekStringFullCN"),
    text("@weekday_en", "5A12", "dateWeekStringFullPascalEN"),
    text("@weekday_en_upper", "5B12", "dateWeekStringFullUpperEN"),
    text("@weekday_en_lower", "5C12", "dateWeekStringFullLowerEN"),
    text("@weekday_en_short", "5D12", "dateWeekStringShortPascalEN"),
    text(
        "@weekday_en_short_upper",
        "5E12",
        "dateWeekStringShortUpperEN",
    ),
    text(
        "@weekday_en_short_lower",
        "5F12",
        "dateWeekStringShortLowerEN",
    ),
    text("@month_cn", "6012", "dateMonthStringShortCN"),
    text("@month_en", "6112", "dateMonthStringFullPascalEN"),
    text("@month_en_upper", "6212", "dateMonthStringFullUpperEN"),
    text("@month_en_lower", "6312", "dateMonthStringFullLowerEN"),
    text("@month_en_short", "6412", "dateMonthStringShortPascalEN"),
    text(
        "@month_en_short_upper",
        "6512",
        "dateMonthStringShortUpperEN",
    ),
    text(
        "@month_en_short_lower",
        "6612",
        "dateMonthStringShortLowerEN",
    ),
    native("@sexagenary_year", "6812", Some("dateSexagenaryCycle")),
    native("@moon_phase", "7012", Some("dateMoon")),
    native("@moon_tomorrow", "7812", Some("dateMoonTomorrow")),
    native("@moon_in_2d", "8012", Some("dateMoonAfterTomorrow")),
    native("@moon_in_3d", "8812", Some("dateMoonThreeTomorrow")),
    // Despite the historic XML names, on q66 these three advance
    // with tomorrow's phase at offsets +4, +5 and +6.
    native("@moon_in_4d", "9012", Some("dateMoonFourDaysAgo")),
    native("@moon_in_5d", "9812", Some("dateMoonFiveDaysAgo")),
    native("@moon_in_6d", "A012", Some("dateMoonSixDaysAgo")),
    native("@is_am", "0813", Some("miscIsAM")),
    source("@is_pm", "1013", "miscIsPM"),
    source("@is_24h", "1813", "miscIs24H"),
    // Hourly samples on q66 first show states 0..8 at 00, 05, 07,
    // 09, 11, 13, 15, 17 and 19 local time.
    native("@day_period", "2013", None),
    native("@tomorrow_day", "2813", None),
    native("@tomorrow_day_ones", "2913", None),
    native("@tomorrow_day_tens", "2A13", None),
    native("@yesterday_day", "3013", None),
    native("@yesterday_day_ones", "3113", None),
    native("@yesterday_day_tens", "3213", None),
    native("@day_in_2d", "3813", None),
    native("@day_in_2d_ones", "3913", None),
    native("@day_in_2d_tens", "3A13", None),
    native("@day_2d_ago", "4013", None),
    native("@day_2d_ago_ones", "4113", None),
    native("@day_2d_ago_tens", "4213", None),
    native("@tomorrow_weekday", "4813", None),
    native("@yesterday_weekday", "5013", None),
    native("@day_3d_ago", "5813", None),
    native("@day_3d_ago_ones", "5913", None),
    native("@day_3d_ago_tens", "5A13", None),
    native("@day_in_3d", "6013", None),
    native("@day_in_3d_ones", "6113", None),
    native("@day_in_3d_tens", "6213", None),
    native("@world_hour", "0814", Some("dualtimeHour")),
    native("@world_hour_ones", "0914", None),
    native("@world_hour_tens", "0A14", None),
    native("@world_minute", "1014", Some("dualtimeMinute")),
    native("@world_minute_ones", "1114", None),
    native("@world_minute_tens", "1214", None),
    native("@world_second", "1814", Some("dualtimeSecond")),
    native("@world_second_ones", "1914", None),
    native("@world_second_tens", "1A14", None),
    native("@world_is_pm", "2014", None),
    native("@world_hour12", "2814", Some("dualtimeHour12H")),
    native("@world_hour12_ones", "2914", None),
    native("@world_hour12_tens", "2A14", None),
    native("@world_hour24", "3014", Some("dualtimeHour24H")),
    native("@world_hour24_ones", "3114", None),
    native("@world_hour24_tens", "3214", None),
    DataSource {
        abbreviations: Some(ZONES),
        ..native("@world_city", "4014", Some("dualtimeCity"))
    },
    source("@steps", "0821", "healthStepCount"),
    source("@steps_ones", "0921", "healthStepCountDigit1"),
    source("@steps_tens", "0A21", "healthStepCountDigit2"),
    source("@steps_hundreds", "0B21", "healthStepCountDigit3"),
    source("@steps_thousands", "0C21", "healthStepCountDigit4"),
    source("@steps_ten_thousands", "0D21", "healthStepCountDigit5"),
    source("@step_progress", "1021", "healthStepProgress"),
    decimal("@distance_km", "1821", "healthStepKiloMeter"),
    source("@step_target", "2021", "healthStepTarget"),
    source("@heart_rate", "0822", "healthHeartRate"),
    source("@heart_zone", "1022", "healthHeartRateZone"),
    source("@heart_min", "1822", "healthHeartRateMin"),
    source("@heart_max", "2022", "healthHeartRateMax"),
    source("@calories", "0823", "healthCalorieValue"),
    native("@calories_ones", "0923", Some("healthCalorieValueDigit1")),
    native("@calories_tens", "0A23", Some("healthCalorieValueDigit2")),
    native(
        "@calories_hundreds",
        "0B23",
        Some("healthCalorieValueDigit3"),
    ),
    native(
        "@calories_thousands",
        "0C23",
        Some("healthCalorieValueDigit4"),
    ),
    native(
        "@calories_ten_thousands",
        "0D23",
        Some("healthCalorieValueDigit5"),
    ),
    source("@calorie_progress", "1023", "healthCalorieProgress"),
    source("@calorie_target", "1823", "healthCalorieTarget"),
    source("@stands", "0824", "healthStandCount"),
    native("@stands_ones", "0924", Some("healthStandCountDigit1")),
    native("@stands_tens", "0A24", Some("healthStandCountDigit2")),
    source("@stand_progress", "1024", "healthStandProgress"),
    source("@stand_target", "1824", "healthStandTarget"),
    source("@spo2", "0825", "healthOxygenSpO2"),
    native("@spo2_max", "1025", Some("healthOxygenSpO2Max")),
    native("@spo2_min", "1825", Some("healthOxygenSpO2Min")),
    source("@stress", "0826", "healthPressureIndex"),
    native("@stress_max", "1026", Some("healthPressureMax")),
    native("@stress_min", "1826", Some("healthPressureMin")),
    decimal("@sleep_duration", "0828", "healthSleepDuration"),
    source("@sleep_minutes", "0028", "healthSleepDurationMinute"),
    source("@sleep_score", "1028", "healthSleepScore"),
    source("@sleep_progress", "1828", "healthSleepTargetProgress"),
    source("@sleep_quality", "2028", "healthSleepQuality"),
    source("@exercise_minutes", "0829", "healthExerciseDuration"),
    native(
        "@exercise_minutes_ones",
        "0929",
        Some("healthExerciseDurationDigit1"),
    ),
    native(
        "@exercise_minutes_tens",
        "0A29",
        Some("healthExerciseDurationDigit2"),
    ),
    native(
        "@exercise_minutes_hundreds",
        "0B29",
        Some("healthExerciseDurationDigit3"),
    ),
    source("@exercise_progress", "1029", "healthExerciseProgress"),
    source("@exercise_target", "1829", "healthExerciseTarget"),
    source("@energy", "082A", "healthEnergyConsumed"),
    source("@recovery_time", "082B", "healthMiscRecoveryTime"),
    source("@running_power", "102B", "healthMiscRunPowerIndex"),
    source("@vitality_today", "182B", "healthMiscTodayVitalityValue"),
    source("@vitality_week", "202B", "healthMiscSevenDaysVitalityValue"),
    native(
        "@menstrual_countdown",
        "082D",
        Some("healthMenstrualCountdown"),
    ),
    native("@uva_today", "082E", Some("healthUvabUvaToday")),
    native("@uvb_today", "102E", Some("healthUvabUvbToday")),
    source("@temperature_unit", "0831", "weatherTemperatureUnit"),
    source("@feels_like", "1831", "weatherCurrentTemperatureFeel"),
    source("@temperature", "2031", "weatherCurrentTemperature"),
    source("@humidity", "2831", "weatherCurrentHumidity"),
    source("@weather", "3031", "weatherCurrentWeather"),
    source("@wind_angle", "3831", "weatherCurrentWindAngle"),
    source("@wind_speed", "4031", "weatherCurrentWindSpeed"),
    source("@wind_level", "4831", "weatherCurrentWindLevel"),
    source("@aqi", "5031", "weatherCurrentAirQualityIndex"),
    source("@air_quality", "5831", "weatherCurrentAirQualityLevel"),
    source("@rain_chance", "6031", "weatherCurrentChanceOfRain"),
    source("@air_pressure", "6831", "weatherCurrentPressure"),
    source("@visibility", "7031", "weatherCurrentVisibility"),
    source("@uv", "7831", "weatherCurrentUVIndex"),
    source("@dress_index", "8031", "weatherCurrentDressIndex"),
    source("@wind_direction", "A831", "weatherCurrentWindDirection"),
    source("@sunrise_hour", "B031", "weatherCurrentSunRiseHour"),
    source("@sunrise_minute", "B831", "weatherCurrentSunRiseMinute"),
    source("@sunset_hour", "C031", "weatherCurrentSunSetHour"),
    source("@sunset_minute", "C831", "weatherCurrentSunSetMinute"),
    source(
        "@temperature_f",
        "D031",
        "weatherCurrentTemperatureFahrenheit",
    ),
    source("@today_high", "1832", "weatherTodayTemperatureMax"),
    source("@today_low", "2032", "weatherTodayTemperatureMin"),
    native("@today_weather_from", "2832", None),
    native("@today_weather_to", "3032", None),
    native("@today_aqi", "5832", None),
    source(
        "@today_high_f",
        "6832",
        "weatherTodayTemperatureMaxFahrenheit",
    ),
    source(
        "@today_low_f",
        "7032",
        "weatherTodayTemperatureMinFahrenheit",
    ),
    native("@weather_icon", "7832", None),
    source("@tomorrow_high", "1833", "weatherTomorrowTemperatureMax"),
    source("@tomorrow_low", "2033", "weatherTomorrowTemperatureMin"),
    source(
        "@tomorrow_high_f",
        "6833",
        "weatherTomorrowTemperatureMaxFahrenheit",
    ),
    source(
        "@tomorrow_low_f",
        "7033",
        "weatherTomorrowTemperatureMinFahrenheit",
    ),
    native("@sunrise_hour12", "1034", Some("weatherSunRiseHour12H")),
    native("@sunset_hour12", "2034", Some("weatherSunSetHour12H")),
    source("@battery", "0841", "systemStatusBattery"),
    source("@charging", "1041", "systemStatusCharge"),
    source("@dnd", "1841", "systemStatusDisturb"),
    source("@bluetooth", "2041", "systemStatusBluetooth"),
    source("@wifi", "2841", "systemStatusWifi"),
    source("@locked", "3041", "systemStatusScreenLock"),
    source("@altitude", "0842", "systemSensorFusionAltitude"),
    native("@compass", "5042", Some("systemSensorCompass")),
    native(
        "@barometer",
        "5842",
        Some("systemSensorAtmosphericPressure"),
    ),
    native("@wrist_roll", "6042", Some("systemSensorWristRoll")),
    native("@wrist_pitch", "6842", Some("systemSensorWristPitch")),
    source("@alarm_hour", "0851", "appAlarmHour"),
    source("@alarm_minute", "1051", "appAlarmMinute"),
    // The sport event carries a state and a level, not a raw training
    // load. Its recovery time is measured in hours, unlike the older
    // unqualified healthMiscRecoveryTime field on a different topic.
    native("@training_state", "2852", None),
    native("@training_load_level", "3052", None),
    DataSource {
        value_type: ValueType::Decimal,
        ..native("@recovery_hours", "3852", None)
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    #[test]
    fn named_sources_and_digit_columns_agree() {
        let mut codes = HashMap::new();
        let mut names = HashSet::new();
        for source in DATA_SOURCES {
            let code = u16::from_str_radix(source.code, 16).unwrap().to_be_bytes();
            assert_eq!(codes.insert(code, source.name), None, "{}", source.code);
            assert!(names.insert(source.name), "{}", source.name);
        }
        for (&[base, group], name) in &codes {
            let Some(n) = digits([base, group]) else {
                continue;
            };
            for i in 1..=n {
                let column = [base + i, group];
                let field = codes
                    .get(&column)
                    .unwrap_or_else(|| panic!("{name} digit {i}"));
                assert!(
                    field.starts_with(name),
                    "{name} digit {i} resolves to {field}"
                );
                // Check against the meaning of the field, independently
                // of the numeric source IDs used to look up its image set.
                let expected = match (name.trim_start_matches('@').trim_start_matches("world_"), i)
                {
                    ("hour" | "hour24", 2) => 2,
                    ("month" | "lunar_month" | "hour12", 2) => 1,
                    ("minute" | "second", 2) => 5,
                    (
                        "day" | "tomorrow_day" | "yesterday_day" | "day_in_2d" | "day_2d_ago"
                        | "day_in_3d" | "day_3d_ago",
                        2,
                    ) => 3,
                    _ => 9,
                };
                assert_eq!(last_index(column), Some(expected), "{field}");
            }
        }
    }
}
