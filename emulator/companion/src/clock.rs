// SPDX-License-Identifier: AGPL-3.0-only
//! Translate a host instant and its zone into the device clock request.
use crate::{Outcome, device};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Datelike, Local, SecondsFormat, Timelike};
use corelib::models::sync::{Date, Time, TimeSyncProps, TimeZone};

fn zone_name(name: &str) -> bool {
    !name.split('/').any(|p| matches!(p, "" | "." | ".."))
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/+_-".contains(&b))
}

// On Linux chrono::Local honors TZ, while iana_time_zone reads the system
// default. Firmware can prefer the persisted name over the numeric offset.
#[cfg(target_os = "linux")]
fn named_zone(tz: &str) -> Option<&str> {
    let tz = tz.strip_prefix(':').unwrap_or(tz);
    let name = tz.strip_prefix("/usr/share/zoneinfo/").unwrap_or(tz);
    if !zone_name(name) {
        return None;
    }
    std::path::Path::new("/usr/share/zoneinfo")
        .join(name)
        .is_file()
        .then_some(name)
}

/// Use the same installed zone for initial preferences and the paired clock.
pub fn host_zone() -> Result<String> {
    #[cfg(target_os = "linux")]
    if let Some(tz) = std::env::var_os("TZ") {
        let tz = tz.to_str().context("TZ 不是有效的时区名称")?;
        if matches!(tz, "" | "UTC0" | "GMT0") {
            return Ok("Etc/UTC".to_owned());
        }
        return named_zone(tz)
            .map(str::to_owned)
            .with_context(|| format!("TZ={tz:?} 无法对应设备时区，请使用已安装的 IANA 时区名称"));
    }
    let name = iana_time_zone::get_timezone()?;
    ensure!(zone_name(&name), "宿主机时区名称无效");
    Ok(name)
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn tz_must_name_an_installed_zone() {
    for tz in ["../etc/hosts", "/etc/passwd", "GMT-8:00", "", "foo//bar"] {
        assert_eq!(named_zone(tz), None);
    }
    if std::path::Path::new("/usr/share/zoneinfo/Asia/Shanghai").is_file() {
        for tz in ["Asia/Shanghai", ":/usr/share/zoneinfo/Asia/Shanghai"] {
            assert_eq!(named_zone(tz), Some("Asia/Shanghai"));
        }
    }
}

pub(super) async fn sync_time(
    addr: String,
    now: DateTime<Local>,
    locale: Option<String>,
    is_12_hour_format: Option<bool>,
) -> Result<Outcome> {
    // Firmware persists this ID and loads its zone database at boot.
    // A synthetic "GMT+08:00" makes n67 display UTC after restarting.
    let id = host_zone()?;
    let offset = now.offset().local_minus_utc();
    ensure!(offset % 900 == 0, "设备时区偏移必须是 15 分钟的整数倍");
    ensure!((1..=9999).contains(&now.year()), "年份超出范围");
    ensure!(now.timestamp_subsec_millis() < 1000, "设备不支持闰秒");
    let props = TimeSyncProps {
        date: Date {
            year: now.year() as u32,
            month: now.month(),
            day: now.day(),
        },
        time: Time {
            hour: now.hour(),
            minute: now.minute(),
            second: now.second(),
            millisecond: now.timestamp_subsec_millis(),
        },
        // The Xiaomi clock message uses 15-minute units. Send a fixed
        // offset for this instant, which already includes any DST.
        timezone: TimeZone {
            offset: offset / 900,
            dst_offset: 0,
            id,
        },
        is_12_hour_format,
    };
    device::sync::sync_time(addr.clone(), props)
        .await
        .context("校时请求入队失败")?;
    let time_sent = now.to_rfc3339_opts(SecondsFormat::Millis, false);
    if let Some(locale) = locale {
        device::sync::set_language(addr, locale.clone())
            .await
            .with_context(|| format!("校时 {time_sent} 已入队，语言设置 {locale} 入队失败"))?;
        log::info!(target:"emubt","语言设置已入队 {locale}");
    }
    Ok(Outcome::Time { time_sent })
}
