//! Native taps carry either a system route, a workout number,
//! an app-table reference or the name of an installed quick app.
use anyhow::{Result, bail, ensure};

use super::Action;

impl Action {
    pub(super) fn lua(path: &str) -> Result<Self> {
        let file = super::resource(path)?;
        ensure!(
            file.ends_with(".lua"),
            "跳转目标应为 .lua 脚本，收到 {file:?}"
        );
        Ok(Self::Lua(file))
    }

    pub(super) fn app(package: &str) -> Result<Self> {
        Ok(Self::QuickApp(
            crate::profiles::app_name(package)?.to_owned(),
        ))
    }

    pub(super) fn workout(activity: &str) -> Result<Self> {
        Ok(Self::Workout(crate::workouts::parse(activity)?))
    }

    pub(super) fn parse(name: &str) -> Result<Self> {
        if let Some(path) = name.strip_prefix("lua:") {
            return Self::lua(path);
        }
        if let Some((key, package)) = name.split_once(':')
            && key.eq_ignore_ascii_case("app")
        {
            return Self::app(package);
        }
        let lowercase = name.to_ascii_lowercase();
        let name = lowercase.as_str();
        if let Some(activity) = name.strip_prefix("workout:") {
            return Self::workout(activity);
        }
        Ok(Self::Shortcut(match name {
            "launcher" => 0x01,
            "steps" | "calories" | "standing" | "moving" => 0x13,
            "hrm" => 0x05,
            "spo2" => 0x0e,
            "stress" | "pressure" => 0x03,
            "sleep" => 0x0c,
            "weather" => 0x21,
            "alarm" => 0x28,
            "timer" => 0x26,
            "stopwatch" => 0x20,
            "cards" => 0x2b,
            "music" => 0x15,
            "compass" => 0x18,
            "calendar" => 0x45,
            "flashlight" => 0x1a,
            "photo" => 0x1c,
            "findphone" => 0x27,
            "voice" => 0x2d,
            "wechat" => 0x25,
            "alipay" => 0x1e,
            "scheduler" => 0x1b,
            "breath" => 0x04,
            "contact" => 0x2e,
            "todo" => 0x3c,
            "tomato" => 0x3a,
            "worldclock" => 0x3b,
            "timezone" => return Ok(Self::TimeZone),
            "phone" => 0x23,
            "mihome" => 0x3f,
            "women" => 0x1f,
            "vitality" => 0x36,
            "settings" => 0x16,
            "checktool" => 0x41,
            "sportsrecord" => 0x1d,
            "recorder" => 0x29,
            "barometer" => 0x2a,
            "sportscourse" => 0x2f,
            "temperature" => 0x30,
            "share" => 0x31,
            "bloodpressure" => 0x34,
            "ecg" => 0x35,
            "trainingstatus" => 0x39,
            "glucose" => 0x42,
            "sms" => 0x46,
            "amap" => 0x47,
            "navigation" => 0x48,
            "intercom" => 0x4e,
            "research" => 0x51,
            "uv" => 0x5e,
            "workout" => 0x0f,
            _ => bail!("不支持的点击跳转目标 {name:?}"),
        }))
    }
}
