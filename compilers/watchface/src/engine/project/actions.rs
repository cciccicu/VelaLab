//! Native taps carry either a system route, a workout number,
//! an app-table reference or the name of an installed quick app.
use anyhow::{Result, bail, ensure};

#[derive(Clone)]
pub(in crate::engine) enum Action {
    Shortcut(u16),
    Workout(u32),
    QuickApp(String),
    Lua(String),
}

impl Action {
    pub(super) fn lua(path: &str) -> Result<Self> {
        let file = super::resource(path)?;
        ensure!(
            file.ends_with(".lua"),
            "跳转目标应为 .lua 脚本，收到 {file:?}"
        );
        Ok(Self::Lua(file))
    }

    pub(super) fn parse(name: &str) -> Result<Self> {
        if let Some(path) = name.strip_prefix("lua:") {
            return Self::lua(path);
        }
        if let Some((key, package)) = name.split_once(':')
            && key.eq_ignore_ascii_case("app")
        {
            ensure!(
                package.len() <= 255
                    && package.contains('.')
                    && package.split('.').all(|part| !part.is_empty()
                        && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')),
                "快应用目标应为安装包名，例如 app:org.vela.keytrial"
            );
            return Ok(Self::QuickApp(package.to_owned()));
        }
        let lowercase = name.to_ascii_lowercase();
        let name = lowercase.as_str();
        if let Some(activity) = name.strip_prefix("workout:") {
            return Ok(Self::Workout(match activity {
                "run" => 1,
                "walk" => 2,
                "treadmill" => 3,
                "trekking" => 4,
                "trail_run" => 5,
                "cycling" => 6,
                "pool_swim" => 9,
                "hiking" => 15,
                "snowboarding" => 708,
                "skiing" => 709,
                _ => bail!("未知的运动项目 {activity:?}，例如 workout:run 或 workout:walk"),
            }));
        }
        Ok(Self::Shortcut(match name {
            "launcher" => 0x13,
            "steps" | "calories" | "standing" | "moving" => 0x133,
            "hrm" => 0x53,
            "spo2" => 0xe3,
            "stress" | "pressure" => 0x33,
            "sleep" => 0xc3,
            "weather" => 0x213,
            "alarm" => 0x283,
            "timer" => 0x263,
            "stopwatch" => 0x203,
            "cards" => 0x2b3,
            "music" => 0x153,
            "compass" => 0x183,
            "calendar" => 0x453,
            "flashlight" => 0x1a3,
            "photo" => 0x1c3,
            "findphone" => 0x273,
            "voice" => 0x2d3,
            "wechat" => 0x253,
            "alipay" => 0x1e3,
            "scheduler" => 0x1b3,
            "breath" => 0x43,
            "contact" => 0x2e3,
            "todo" => 0x3c3,
            "tomato" => 0x3a3,
            "worldclock" => 0x3b3,
            "phone" => 0x233,
            "mihome" => 0x3f3,
            "women" => 0x1f3,
            "vitality" => 0x363,
            "settings" => 0x163,
            "checktool" => 0x413,
            "workout" => 0x00f3,
            _ => bail!("不支持的点击跳转目标 {name:?}"),
        }))
    }
}
