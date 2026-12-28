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

pub(crate) fn value_type([a, b]: [u8; 2]) -> Option<ValueType> {
    let code = format!("{a:02X}{b:02X}");
    DATA_SOURCES
        .iter()
        .find(|s| s.code == code)
        .map(|s| s.value_type)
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
    native("@hour24", "3011", Some("timeHour24H")),
    source("@year", "0812", "dateYear"),
    source("@year_ones", "0912", "dateYearDigit1"),
    source("@year_tens", "0A12", "dateYearDigit2"),
    source("@year_hundreds", "0B12", "dateYearDigit3"),
    source("@year_thousands", "0C12", "dateYearDigit4"),
    source("@month", "1012", "dateMonth"),
    source("@month_ones", "1112", "dateMonthLow"),
    source("@month_tens", "1212", "dateMonthHigh"),
    source("@day", "1812", "dateDay"),
    source("@day_ones", "1912", "dateDayLow"),
    source("@day_tens", "1A12", "dateDayHigh"),
    source("@weekday", "2012", "dateWeek"),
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
    native("@tomorrow_day", "2813", None),
    native("@yesterday_day", "3013", None),
    native("@world_hour", "0814", None),
    native("@world_minute", "1014", None),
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
    source("@alarm_hour", "0851", "appAlarmHour"),
    source("@alarm_minute", "1051", "appAlarmMinute"),
];
