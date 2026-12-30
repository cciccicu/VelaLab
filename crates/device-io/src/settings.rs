//! Names and values used at the command boundary. Firmware limits stay in the emulator.
use emulator::{
    ErrorCode, OperationError,
    settings::{ScreenTimeout, Setting, SettingKey, TimeWindow},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Deserialize, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Auto {
    Automatic,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum Value {
    Switch(bool),
    Number(u32),
    Automatic(Auto),
    Window(TimeWindow),
}

// Keep the two client spellings and both conversions exhaustive over Rust's typed settings.
macro_rules! keys {
    (modes: [$($mode:ident),*], windows: [$($window:ident),*], switches: [$($switch:ident),* $(,)?]) => {
        #[derive(Clone, Copy, clap::ValueEnum, Deserialize, Serialize)]
        #[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
        #[serde(rename_all = "snake_case")]
        pub enum Key { ScreenTimeout, ReturnHome, $($mode,)* $($window,)* $($switch,)* }

        impl From<SettingKey> for Key {
            fn from(key: SettingKey) -> Self {
                match key {
                    SettingKey::ScreenTimeout => Self::ScreenTimeout,
                    SettingKey::ReturnHome => Self::ReturnHome,
                    $(SettingKey::$mode => Self::$mode,)*
                    $(SettingKey::$window => Self::$window,)*
                    $(SettingKey::$switch => Self::$switch,)*
                }
            }
        }

        impl From<Key> for SettingKey {
            fn from(key: Key) -> Self {
                match key {
                    Key::ScreenTimeout => Self::ScreenTimeout,
                    Key::ReturnHome => Self::ReturnHome,
                    $(Key::$mode => Self::$mode,)*
                    $(Key::$window => Self::$window,)*
                    $(Key::$switch => Self::$switch,)*
                }
            }
        }

        impl Key {
            pub fn setting(self, value: Value) -> Result<Setting, OperationError> {
                Ok(match (self, value) {
                    (Self::ScreenTimeout, Value::Automatic(_)) => Setting::ScreenTimeout(ScreenTimeout::Automatic),
                    (Self::ScreenTimeout, Value::Number(ms)) => Setting::ScreenTimeout(ScreenTimeout::Milliseconds(ms)),
                    (Self::ReturnHome, Value::Number(ms)) => Setting::ReturnHomeMs(ms),
                    $((Self::$mode, Value::Number(n)) => Setting::$mode(n.try_into().map_err(|_| ErrorCode::InvalidArgument.with_message("模式值或亮度超出范围"))?),)*
                    $((Self::$window, Value::Window(v)) => Setting::$window(v),)*
                    $((Self::$switch, Value::Switch(v)) => Setting::$switch(v),)*
                    _ => return Err(ErrorCode::InvalidArgument.with_message("设置值类型不匹配，请用 list 查看允许的类型和范围")),
                })
            }
        }

        impl From<Setting> for Value {
            fn from(value: Setting) -> Self {
                match value {
                    Setting::ScreenTimeout(ScreenTimeout::Automatic) => Self::Automatic(Auto::Automatic),
                    Setting::ScreenTimeout(ScreenTimeout::Milliseconds(ms)) | Setting::ReturnHomeMs(ms) => Self::Number(ms),
                    $(Setting::$mode(v) => Self::Number(v.into()),)*
                    $(Setting::$window(v) => Self::Window(v),)*
                    $(Setting::$switch(v) => Self::Switch(v),)*
                }
            }
        }
    };
}

keys! {
    modes: [Brightness, AlwaysOn, WristTilt, VibrationMode, GnssMode],
    windows: [AlwaysOnHours, WristHours, QuietHours],
    switches: [
        AutoBrightness, DoubleTap, Palm, VibrationDisabled, OffBody, NotifyScreen,
        NotifyLockedPhone, NotifyWristDrop, NotifyOnlyWorn, NotifyRaiseWrist, NotifyHangWrist,
        SyncDnd, WatchfaceEdit, QuickGesture, SlideUp, ManualDnd, QuietEnabled, QuietAllDay,
        ControlLabels, CrownSide, WristSide, RedDot, Screenshot, VibrateLauncher, VibrateBack,
        SingleTap, Sunlight, NotifyCenter,
    ]
}
