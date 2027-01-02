//! Firmware-specific bindings and internal transport for native system settings.
use super::{
    Client, UI_WAIT,
    preferences::{
        Accessor, DAY, Domain, GetProperty, HOME_DELAYS, Key, Method, Publish, SetProperty,
    },
    profile::Profile,
    wire::{DEBUG, Op},
};
use anyhow::{Context, Result, ensure};
use std::time::Duration;

pub(super) mod catalog;
pub mod settings;
use settings::{Commit, Setting, SettingReading};
#[cfg(test)]
mod cold_boot;

// Some screen services take the automatic flag and duration together.
// Others toggle the flag separately and may republish the duration themselves.
#[derive(Clone, Copy)]
enum TimeoutPolicy {
    Manual,
    Split {
        automatic: u32,
        republish: Option<u32>,
    },
    Combined {
        republish: u32,
    },
}

/// In the same order as the screen imports in guest/abi.rs.
#[derive(Clone, Copy)]
pub(super) struct Display([u32; 6]);

impl Display {
    const fn new(on: u32, off: u32, create: u32, start: u32, keep: u32, destroy: u32) -> Self {
        Self([on, off, create, start, keep, destroy])
    }

    pub(super) fn imports(self) -> impl Iterator<Item = (&'static str, u32)> {
        [
            "screen_turn_on",
            "screen_turn_off",
            "screen_session_create",
            "screen_session_start",
            "screen_session_set_keepon",
            "screen_session_destroy",
        ]
        .into_iter()
        .zip(self.0)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Bindings {
    ui_loop: u32,
    screen_loop: u32,
    pub(super) display: Display,
    boot_session: u32,
    publish: Option<Publish>,
    enable_all_day: Option<u32>,
    get_bool: Option<GetProperty>,
    set_bool: Option<SetProperty>,
    set_home_delay: Option<u32>,
    mq_open: u32,
    mq_send: u32,
    property_connect: u32,
    flags: u32,
    timeout: TimeoutPolicy,
    accessors: [Accessor; Key::ALL.len()],
}

impl Bindings {
    pub(super) fn boot_state(&self) -> crate::lifecycle::SystemSignals {
        crate::lifecycle::SystemSignals::new(self.ui_loop, self.screen_loop, self.boot_session)
    }

    const fn new(
        ui_loop: u32,
        screen_loop: u32,
        display: Display,
        mq_open: u32,
        mq_send: u32,
        property_connect: u32,
    ) -> Self {
        Self {
            ui_loop,
            screen_loop,
            display,
            boot_session: 0,
            publish: None,
            enable_all_day: None,
            get_bool: None,
            set_bool: None,
            set_home_delay: None,
            mq_open,
            mq_send,
            property_connect,
            flags: 0,
            timeout: TimeoutPolicy::Manual,
            accessors: [Accessor {
                method: Method::Unsupported,
                domain: Domain::Unsupported,
            }; Key::ALL.len()],
        }
    }

    // Offset of the startup session cleared by booting_completed_cb.
    const fn boot_session(mut self, offset: u32) -> Self {
        self.boot_session = self.screen_loop + offset;
        self
    }

    const fn timeout(mut self, policy: TimeoutPolicy) -> Self {
        self.timeout = policy;
        self
    }

    const fn flags(mut self, flags: u32) -> Self {
        self.flags = flags;
        self
    }

    const fn with(mut self, key: Key, domain: Domain, method: Method) -> Self {
        let item = &mut self.accessors[key as usize];
        assert!(matches!(item.method, Method::Unsupported));
        assert!(
            matches!(domain, Domain::CompactWindow) == matches!(method, Method::PackedWindow(..))
        );
        assert!(
            matches!(domain, Domain::Window)
                == matches!(
                    method,
                    Method::Window(..)
                        | Method::CachedWindow(..)
                        | Method::CachedWindowRange(..)
                )
        );
        if matches!(method, Method::SwitchCache(..)) {
            assert!(key.switch_index().is_some());
        }
        if let Method::Toggle(default, _) = method {
            assert!(self.get_bool.is_some() && self.set_bool.is_some());
            assert!(default <= 1 && matches!(domain, Domain::Boolean | Domain::SunlightMode | Domain::FocusNotify));
        }
        *item = Accessor { method, domain };
        self
    }

    fn descriptors(self) -> impl Iterator<Item = Descriptor> {
        Key::ALL
            .iter()
            .copied()
            .zip(self.accessors)
            .filter(|(_, a)| a.domain != Domain::Unsupported)
            .map(|(key, a)| Descriptor {
                key,
                domain: a.domain,
                writable: a.method.writable(),
            })
    }

    pub(super) fn words(self) -> impl Iterator<Item = u32> {
        let thumb = |addr: u32| if addr == 0 { 0 } else { addr | 1 };
        [
            self.ui_loop,
            self.screen_loop,
            thumb(self.mq_open),
            thumb(self.mq_send),
            thumb(self.property_connect),
            self.flags,
            self.boot_session,
        ]
        .into_iter()
        .chain(match self.timeout {
            TimeoutPolicy::Manual => [0, 0],
            TimeoutPolicy::Split {
                automatic,
                republish,
            } => [thumb(automatic), republish.map_or(0, thumb)],
            TimeoutPolicy::Combined { republish } => [0, thumb(republish)],
        })
        .chain(self.accessors.into_iter().flat_map(move |a| {
            // The repr(C, u32) Method discriminant precedes both words.
            let [method, get, set] = match a.method {
                Method::Unsupported => [0, 0, 0],
                Method::Scalar(get, set) => [1, thumb(get), thumb(set)],
                Method::Window(get, set) => [2, thumb(get), thumb(set)],
                Method::CachedWord(data, set) => [3, data, thumb(set)],
                Method::CachedByte(data, set) => [4, data, thumb(set)],
                Method::CachedWindow(data, set) => [5, data, set.map_or(0, thumb)],
                Method::Indexed(access, selector) => [6, thumb(access), selector],
                Method::SwitchCache(get, set) => [7, thumb(get), thumb(set)],
                Method::Named(get, set) => [8, thumb(get), thumb(set)],
                Method::Timeout(data, set) => [9, data, thumb(set)],
                Method::Property(get, set) => [10, thumb(get), set.map_or(0, thumb)],
                Method::ReadByte(data) => [11, data, 0],
                Method::PackedWindow(data, set) => [12, data, set.map_or(0, thumb)],
                Method::SplitSwitch(data, set) => [13, data, thumb(set)],
                Method::OptionSwitch(data, set) => [14, data, thumb(set)],
                Method::ReadWord(data) => [15, data, 0],
                Method::DialPreset(get, set) => [16, thumb(get), thumb(set)],
                Method::Toggle(default, apply) => [17, default, apply.map_or(0, thumb)],
                Method::CachedWindowRange(data, set) => [18, data, set.map_or(0, thumb)],
            };
            [method, get, set, a.domain as u32]
        }))
        .chain([
            self.publish.map_or(0, thumb),
            self.set_home_delay.map_or(0, thumb),
            self.enable_all_day.map_or(0, thumb),
            self.get_bool.map_or(0, thumb),
            self.set_bool.map_or(0, thumb),
        ])
    }
}

// Bound only after Profile::verify. An unlisted AP gets no callable slots.
pub(super) fn bindings(profile: &Profile, flags: u32) -> Bindings {
    let controls = profile.controls;
    if flags & DEBUG != 0 {
        return *controls;
    }
    // Boot readiness and wake use the UI loop even without a debug port.
    // Keep settings accessors and the database connection out of this mode.
    Bindings::new(
        controls.ui_loop,
        controls.screen_loop,
        controls.display,
        controls.mq_open,
        controls.mq_send,
        0,
    )
    .boot_session(controls.boot_session - controls.screen_loop)
    .flags(controls.flags & super::preferences::WIDE_TOPIC)
}

#[derive(Debug, PartialEq)]
struct Descriptor {
    key: Key,
    domain: Domain,
    writable: bool,
}

// The transport keeps the system loop result independent of the property read.
fn property_value(domain: Domain, text: &str) -> Result<u32> {
    let v = match domain {
        Domain::DialDelay => {
            let bytes = text.as_bytes();
            ensure!(
                bytes.len() == 64 && bytes[0] == b'3' && bytes[2..].iter().all(|v| *v == b'0'),
                "返回表盘预设格式无效"
            );
            *HOME_DELAYS
                .get(bytes[1].wrapping_sub(b'0') as usize)
                .context("返回表盘预设编号无效")?
        }
        Domain::Boolean | Domain::SunlightMode | Domain::FocusNotify => u32::from(text.parse::<bool>()?),
        Domain::Window | Domain::CompactWindow => {
            let packed = text.parse::<u64>()?;
            let bits = if domain == Domain::Window { 16 } else { 8 };
            let mask = (1 << bits) - 1;
            let minute = |v: u64| -> Result<u32> {
                let (hour, min) = (v >> bits, v & mask);
                ensure!(hour < 24 && min < 60, "时段格式无效");
                Ok((hour * 60 + min) as u32)
            };
            minute(packed >> (bits * 2))? * DAY + minute(packed & ((1 << (bits * 2)) - 1))?
        }
        _ => text.parse()?,
    };
    ensure!(domain.accepts(v), "属性值 {v} 超出固件范围");
    Ok(v)
}

fn published_value(key: Key, domain: Domain, data: &[u8]) -> Result<Option<Setting>> {
    let (status, text) = data.split_first_chunk::<4>().context("设置回读缺少状态")?;
    let errno = i32::from_le_bytes(*status);
    ensure!(errno == 0, "设备错误码 {errno}");
    if text.is_empty() {
        return Ok(None);
    }
    Ok(Some(Setting::decode(
        key,
        property_value(domain, std::str::from_utf8(text)?)?,
    )))
}

impl SettingReading {
    fn from_reply(key: Key, domain: Domain, result: &super::Reply) -> Self {
        let published = published_value(key, domain, &result.data).map_err(|e| {
            crate::ErrorCode::ReadbackFailed.with_message(format!("{key:?} 属性回读失败，{e}"))
        });
        let live = if domain == Domain::CompactWindow && result.arg == u32::MAX {
            Ok(None)
        } else if domain.accepts(result.arg) {
            Ok(Some(Setting::decode(key, result.arg)))
        } else {
            Err(crate::ErrorCode::ReadbackFailed
                .with_message(format!("{key:?} 运行值 {} 超出固件范围", result.arg)))
        };
        Self {
            key,
            live,
            published,
        }
    }
}

impl crate::Session {
    fn ui_dispatch_wait(&self) -> Duration {
        // Firmware dispatch can wait four device seconds. A single stock
        // screen setting has taken over 25 wall seconds under BES -icount.
        if self.model().uses_bes_instruction_clock() {
            Duration::from_secs(35)
        } else {
            UI_WAIT
        }
    }

    pub(crate) async fn wake_screen(&self) -> Result<()> {
        self.display_command(Op::Wake, 0).await
    }

    /// Request the firmware's normal screen-off transition (including AOD).
    pub async fn screen_off(&self) -> Result<()> {
        self.display_command(Op::ScreenOff, 0).await
    }

    /// Only changes the Guest Tools display session. Does not turn on the panel.
    pub async fn keep_awake(&self, enabled: bool) -> Result<()> {
        self.display_command(Op::KeepAwake, u32::from(enabled))
            .await
    }

    async fn display_command(&self, op: Op, arg: u32) -> Result<()> {
        let mut client = self.guest().await?;
        self.check_sequence().await?;
        if let Err(error) = client
            .exchange_for(op, arg, &[], self.ui_dispatch_wait())
            .await
        {
            // A transport failure after submission or a timeout inside the
            // callback leaves delivery unknown. A rejected request did not run.
            if error.is::<super::LinkError>()
                || error.is::<tokio::time::error::Elapsed>()
                || matches!(
                    error.downcast_ref::<super::GuestError>(),
                    Some(super::GuestError(-110))
                )
            {
                return Err(error.context(crate::input::Unconfirmed));
            }
            return Err(error);
        }
        Ok(())
    }

    fn preference_bindings(&self) -> Result<Bindings> {
        let run = self.active()?;
        ensure!(
            run.endpoints.debug.is_some(),
            crate::OperationError::debug_required()
        );
        Ok(bindings(self.device.guest_profile()?, DEBUG))
    }
}

impl Client {
    async fn preference(&mut self, key: Key, set: Option<u32>) -> Result<SettingReading> {
        let accessor = self.session.preference_bindings()?.accessors[key as usize];
        ensure!(
            accessor.domain != Domain::Unsupported,
            crate::ErrorCode::Unsupported.with_message("当前固件不支持此设置")
        );
        if let Some(v) = set {
            ensure!(
                accessor.method.writable(),
                crate::ErrorCode::PermissionDenied.with_message("当前固件的此设置只读")
            );
            ensure!(
                accessor.domain.accepts(v),
                crate::ErrorCode::InvalidArgument.with_message(format!(
                    "设置值 {v} 超出范围，该固件支持 {}",
                    settings::values(key, accessor.domain)
                ))
            );
        }
        let payload = set.map(u32::to_le_bytes);
        let result = self
            .exchange_for(
                Op::Preference,
                key as u32,
                payload.as_ref().map_or(&[], |p| &p[..]),
                self.session.ui_dispatch_wait(),
            )
            .await
            .with_context(|| format!("访问 {key:?} ({:?})", key.property(accessor.domain)))?;
        Ok(SettingReading::from_reply(key, accessor.domain, &result))
    }

    async fn commit_preferences(&mut self) -> Result<Commit> {
        ensure!(
            self.session.preference_bindings()?.property_connect != 0,
            crate::ErrorCode::Unsupported.with_message("此固件尚未验证属性提交")
        );
        let body = self.exchange(Op::CommitPreferences, 0, &[]).await?;
        ensure!(body.data.is_empty(), "属性提交响应长度异常");
        match body.arg {
            0 => Ok(Commit::Confirmed),
            1 => Ok(Commit::Submitted),
            status => anyhow::bail!("未知的属性提交回执 {status}"),
        }
    }
}

#[cfg(test)]
mod tests;
