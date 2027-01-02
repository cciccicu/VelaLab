//! System preferences of the running firmware. Writes do not commit the database.
pub use super::super::preferences::Key as SettingKey;
use super::super::preferences::{DIMMER_4800, DIMMER_5000};
use super::{Client, DAY, Domain, HOME_DELAYS, Key};
use crate::{ErrorCode, OperationError, Session};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub struct Settings<'a>(&'a Session);

impl Session {
    pub fn settings(&self) -> Settings<'_> {
        Settings(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScreenTimeout {
    Automatic,
    Milliseconds(u32),
}

/// Local minutes since midnight. Overnight intervals are valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TimeWindow {
    pub start_minute: u16,
    pub end_minute: u16,
}

impl TimeWindow {
    fn encode(self) -> Result<u32> {
        let (start, end) = (u32::from(self.start_minute), u32::from(self.end_minute));
        ensure!(
            start < DAY && end < DAY && start != end,
            ErrorCode::InvalidArgument
                .with_message("时段起止必须是不同的本地分钟数，范围 0 到 1439")
        );
        Ok(start * DAY + end)
    }

    fn decode(raw: u32) -> Self {
        Self {
            start_minute: (raw / DAY) as u16,
            end_minute: (raw % DAY) as u16,
        }
    }
}

// Keep the public payload and both directions of each switch in one list.
macro_rules! settings {
    ($($switch:ident),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        pub enum Setting {
            ScreenTimeout(ScreenTimeout),
            ReturnHomeMs(u32),
            Brightness(u8),
            AlwaysOn(u8),
            WristTilt(u8),
            VibrationMode(u8),
            GnssMode(u8),
            AlwaysOnHours(TimeWindow),
            WristHours(TimeWindow),
            QuietHours(TimeWindow),
            $($switch(bool),)+
        }

        impl Setting {
            pub(super) fn decode(key: Key, v: u32) -> Self {
                match key {
                    Key::ScreenTimeout => Self::ScreenTimeout(if v == 0 { ScreenTimeout::Automatic } else { ScreenTimeout::Milliseconds(v) }),
                    Key::ReturnHome => Self::ReturnHomeMs(v),
                    Key::Brightness => Self::Brightness(v as u8),
                    Key::AlwaysOn => Self::AlwaysOn(v as u8),
                    Key::WristTilt => Self::WristTilt(v as u8),
                    Key::VibrationMode => Self::VibrationMode(v as u8),
                    Key::GnssMode => Self::GnssMode(v as u8),
                    Key::AlwaysOnHours => Self::AlwaysOnHours(TimeWindow::decode(v)),
                    Key::WristHours => Self::WristHours(TimeWindow::decode(v)),
                    Key::QuietHours => Self::QuietHours(TimeWindow::decode(v)),
                    $(Key::$switch => Self::$switch(v != 0),)+
                }
            }

            fn encode(self) -> Result<(Key, u32)> {
                Ok(match self {
                    Self::ScreenTimeout(ScreenTimeout::Automatic) => (Key::ScreenTimeout, 0),
                    Self::ScreenTimeout(ScreenTimeout::Milliseconds(v)) => {
                        ensure!(v != 0, ErrorCode::InvalidArgument.with_message("手动息屏时长必须大于 0"));
                        (Key::ScreenTimeout, v)
                    }
                    Self::ReturnHomeMs(v) => (Key::ReturnHome, v),
                    Self::Brightness(v) => (Key::Brightness, v.into()),
                    Self::AlwaysOn(v) => (Key::AlwaysOn, v.into()),
                    Self::WristTilt(v) => (Key::WristTilt, v.into()),
                    Self::VibrationMode(v) => (Key::VibrationMode, v.into()),
                    Self::GnssMode(v) => (Key::GnssMode, v.into()),
                    Self::AlwaysOnHours(v) => (Key::AlwaysOnHours, v.encode()?),
                    Self::WristHours(v) => (Key::WristHours, v.encode()?),
                    Self::QuietHours(v) => (Key::QuietHours, v.encode()?),
                    $(Self::$switch(v) => (Key::$switch, v.into()),)+
                })
            }
        }
    };
}

settings! {
    AutoBrightness, DoubleTap, Palm, VibrationDisabled, OffBody, NotifyScreen,
    NotifyLockedPhone, NotifyWristDrop, NotifyOnlyWorn, NotifyRaiseWrist, NotifyHangWrist,
    SyncDnd, WatchfaceEdit, QuickGesture, SlideUp, ManualDnd, QuietEnabled, QuietAllDay,
    ControlLabels, CrownSide, WristSide, RedDot, Screenshot, VibrateLauncher, VibrateBack,
    SingleTap, Sunlight, NotifyCenter,
}

#[derive(Debug, Serialize)]
pub enum Values {
    Switch,
    Mode {
        max: u8,
    },
    Brightness {
        min: u8,
        max: u8,
    },
    Milliseconds {
        choices: &'static [u32],
        automatic: bool,
    },
    LocalTimeWindow,
}

#[derive(Debug, Serialize)]
pub struct SettingDescriptor {
    pub key: SettingKey,
    pub writable: bool,
    pub values: Values,
}

#[derive(Debug, Serialize)]
pub struct Catalog {
    pub entries: Vec<SettingDescriptor>,
    pub can_commit: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SettingReading {
    pub key: SettingKey,
    /// An unconfigured time window has no live value.
    pub live: Result<Option<Setting>, OperationError>,
    /// Ok(None) means that the property does not exist.
    pub published: Result<Option<Setting>, OperationError>,
}

impl SettingReading {
    pub fn matches(&self, wanted: Setting) -> bool {
        self.live == Ok(Some(wanted)) && self.published == Ok(Some(wanted))
    }
}

#[derive(Debug, Serialize)]
pub struct WriteReceipt {
    pub requested: Setting,
    pub observed: SettingReading,
    #[serde(skip)]
    boot: String,
}

#[derive(Debug, Serialize)]
pub struct PublicationError {
    pub last: SettingReading,
    pub cause: OperationError,
}

impl std::fmt::Display for PublicationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.cause.fmt(f)
    }
}
impl std::error::Error for PublicationError {}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub enum Commit {
    Confirmed,
    Submitted,
}

pub(super) fn values(key: Key, domain: Domain) -> Values {
    match domain {
        Domain::Unsupported => unreachable!(),
        Domain::Switch if key == Key::VibrationMode => Values::Mode { max: 1 },
        Domain::Boolean | Domain::SunlightMode | Domain::FocusNotify | Domain::Switch => Values::Switch,
        Domain::Mode | Domain::WristPolicy => Values::Mode { max: 2 },
        Domain::Brightness31 => Values::Brightness { min: 31, max: 255 },
        Domain::Window | Domain::CompactWindow => Values::LocalTimeWindow,
        Domain::DialDelay | Domain::HomeDelay => Values::Milliseconds {
            choices: &HOME_DELAYS,
            automatic: false,
        },
        Domain::Dimmer4800 => Values::Milliseconds {
            choices: DIMMER_4800,
            automatic: false,
        },
        Domain::Dimmer5000 | Domain::AdaptiveDimmer => Values::Milliseconds {
            choices: DIMMER_5000,
            automatic: domain == Domain::AdaptiveDimmer,
        },
    }
}

impl std::fmt::Display for Values {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Switch => f.write_str("开或关"),
            Self::Mode { max } => write!(f, "0 至 {max}"),
            Self::Brightness { min, max } => write!(f, "{min} 至 {max}"),
            Self::Milliseconds { choices, automatic } => write!(
                f,
                "{choices:?} 毫秒{}",
                if *automatic { "，或自动" } else { "" }
            ),
            Self::LocalTimeWindow => f.write_str("本地时间 00:00 至 23:59"),
        }
    }
}

impl crate::Device {
    /// Supported by this firmware, even when the instance is stopped or Guest Tools are absent.
    pub fn settings_catalog(&self) -> Result<Catalog> {
        let bindings = self.guest_profile()?.controls;
        let entries = bindings
            .descriptors()
            .map(|d| {
                let values = values(d.key, d.domain);
                SettingDescriptor {
                    key: d.key,
                    writable: d.writable,
                    values,
                }
            })
            .collect();
        Ok(Catalog {
            entries,
            can_commit: bindings.property_connect != 0,
        })
    }
}

impl Settings<'_> {
    pub async fn read(&self, key: SettingKey) -> Result<SettingReading> {
        self.0.guest().await?.preference(key, None).await
    }

    async fn dispatch(&self, requested: Setting) -> Result<(Client, SettingReading)> {
        let (key, raw) = requested.encode()?;
        let mut client = self.0.guest().await?;
        let observed = client.preference(key, Some(raw)).await?;
        Ok((client, observed))
    }

    /// Dispatch once and return both immediate observations, even on a property error.
    pub async fn write(&self, requested: Setting) -> Result<WriteReceipt> {
        let (client, observed) = self.dispatch(requested).await?;
        Ok(WriteReceipt {
            requested,
            observed,
            boot: client.boot,
        })
    }

    /// Observe this write without repeating it or committing unrelated changes.
    pub async fn wait_published(
        &self,
        write: &WriteReceipt,
        limit: Duration,
    ) -> Result<SettingReading, PublicationError> {
        let mut last = write.observed.clone();
        // A publication wait owns its budget, including the greeting and
        // any handoff between samples. A slow UI frame must not truncate it.
        let deadline = tokio::time::Instant::now().checked_add(limit);
        let wait = async {
            let mut client = match deadline {
                Some(until) => self.0.guest_until(until).await?,
                None => self.0.guest().await?, // unrepresentable absolute deadline
            };
            ensure!(client.boot == write.boot, OperationError::changed());
            client.observe_setting(write.requested, &mut last).await
        };
        publication(tokio::time::timeout(limit, wait).await, last)
    }

    /// Write once, wait for publication, then flush all pending properties on this boot.
    /// None means the firmware handles persistence itself.
    pub async fn write_and_save(
        &self,
        requested: Setting,
    ) -> Result<(SettingReading, Option<Commit>)> {
        let can_commit = self.0.preference_bindings()?.property_connect != 0;
        let (mut client, mut last) = self.dispatch(requested).await?;
        let wait = client.observe_setting(requested, &mut last);
        let last = publication(
            tokio::time::timeout(self.0.ui_dispatch_wait(), wait).await,
            last,
        )?;
        if !can_commit {
            return Ok((last, None));
        }
        match client
            .commit_preferences()
            .await
            .context("设置已发布，提交设备设置数据库失败")
        {
            Ok(commit) => Ok((last, Some(commit))),
            Err(error) => Err(PublicationError {
                last,
                cause: OperationError::classify(&error),
            }
            .into()),
        }
    }

    /// Requests a database-wide commit of all pending properties.
    pub async fn commit(&self) -> Result<Commit> {
        self.0.guest().await?.commit_preferences().await
    }
}

fn publication(
    result: Result<Result<()>, tokio::time::error::Elapsed>,
    last: SettingReading,
) -> Result<SettingReading, PublicationError> {
    let cause = match result {
        Ok(Ok(())) => return Ok(last),
        Ok(Err(error)) => OperationError::classify(&error),
        Err(_) => {
            if let Err(cause) = &last.published {
                let cause = cause.clone();
                return Err(PublicationError { last, cause });
            }
            ErrorCode::Timeout.with_message("等待属性发布超时")
        }
    };
    Err(PublicationError { last, cause })
}

impl Client {
    async fn observe_setting(
        &mut self,
        requested: Setting,
        last: &mut SettingReading,
    ) -> Result<()> {
        while !last.matches(requested) {
            let live = last.live.as_ref().map_err(Clone::clone)?;
            ensure!(
                *live == Some(requested),
                ErrorCode::ReadbackFailed.with_message("固件当前运行值与请求不同，尚未确认发布")
            );
            tokio::time::sleep(Duration::from_millis(40)).await;
            self.share_slot().await?;
            *last = self.preference(last.key, None).await?;
        }
        Ok(())
    }
}
