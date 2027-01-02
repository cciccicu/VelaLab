//! Shared by the host and the guest. Only a fixed key and optional value
//! cross the mailbox. Capabilities and value ranges come from verified ROM.
use core::ffi::CStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
#[cfg_attr(target_os = "none", allow(dead_code))]
pub enum Domain {
    Unsupported,
    Switch,
    /// A switch published as the strings "true" or "false".
    Boolean,
    /// A Boolean stored under the display service’s own property.
    SunlightMode,
    /// A Boolean stored under the notification focus property.
    FocusNotify,
    HomeDelay,
    DialDelay,
    Dimmer4800,
    Dimmer5000,
    /// Zero represents the firmware's automatic policy, never a 0 ms timer.
    AdaptiveDimmer,
    Brightness31,
    Mode,
    WristPolicy,
    Window,
    /// Two pairs of hours and minutes, one byte per field in KVDB.
    CompactWindow,
}

// Two local times of day. No conversion through host UTC or DST.
pub const DAY: u32 = 24 * 60;
pub const HOME_DELAYS: [u32; 3] = [10_000, 120_000, 600_000];
pub const DIMMER_4800: &[u32] = &[4800, 10000, 20000, 30000, 60000];
pub const DIMMER_5000: &[u32] = &[5000, 10000, 20000, 30000];

impl Domain {
    pub fn accepts(self, value: u32) -> bool {
        match self {
            Self::Unsupported => false,
            Self::Switch | Self::Boolean | Self::SunlightMode | Self::FocusNotify => value <= 1,
            Self::HomeDelay | Self::DialDelay => HOME_DELAYS.contains(&value),
            Self::Dimmer4800 => DIMMER_4800.contains(&value),
            Self::AdaptiveDimmer => value == 0 || DIMMER_5000.contains(&value),
            Self::Dimmer5000 => DIMMER_5000.contains(&value),
            Self::Brightness31 => (31..=255).contains(&value),
            Self::Mode | Self::WristPolicy => value <= 2,
            Self::Window | Self::CompactWindow => value / DAY < DAY && value / DAY != value % DAY,
        }
    }
}

// The mailbox index and the per-image access table share this order.
macro_rules! keys {
    ($($key:ident,)+) => {
        #[derive(Debug, Copy, Clone, PartialEq, Eq)]
        #[repr(u8)]
        #[cfg_attr(not(target_os = "none"), derive(serde::Serialize, serde::Deserialize))]
        pub enum Key { $($key,)+ }

        impl Key {
            pub(crate) const ALL: &'static [Self] = &[$(Self::$key,)+];
        }
    };
}

keys! {
    ScreenTimeout,
    AutoBrightness,
    Brightness,
    DoubleTap,
    Palm,
    AlwaysOn,
    WristTilt,
    AlwaysOnHours,
    WristHours,
    VibrationMode,
    VibrationDisabled,
    OffBody,
    NotifyScreen,
    NotifyLockedPhone,
    NotifyWristDrop,
    NotifyOnlyWorn,
    NotifyRaiseWrist,
    NotifyHangWrist,
    SyncDnd,
    WatchfaceEdit,
    QuickGesture,
    SlideUp,
    GnssMode,
    ManualDnd,
    QuietEnabled,
    QuietAllDay,
    QuietHours,
    ReturnHome,
    ControlLabels,
    CrownSide,
    WristSide,
    RedDot,
    Screenshot,
    VibrateLauncher,
    VibrateBack,
    SingleTap,
    Sunlight,
    NotifyCenter,
}

impl Key {
    // Only for the firmware family with a separate, indexed switch cache.
    pub(crate) const fn switch_index(self) -> Option<u32> {
        match self {
            Self::NotifyScreen => Some(0),
            Self::NotifyLockedPhone => Some(1),
            Self::NotifyOnlyWorn => Some(2),
            Self::NotifyRaiseWrist => Some(3),
            _ => None,
        }
    }

    pub(crate) fn property(self, domain: Domain) -> &'static CStr {
        match self {
            Self::ScreenTimeout => c"persist.screen.dimmer_timeout",
            Self::AutoBrightness => c"persist.screen.auto_brightness",
            Self::Brightness => c"persist.screen.brightness_value",
            Self::DoubleTap => c"persist.screen.touch_double_click",
            Self::Palm => c"persist.screen.touch_palm",
            Self::AlwaysOn => c"persist.screen.aod_mode",
            // Some products reapply this policy at boot. Their settings
            // app updates it before applying the new wrist mode.
            Self::WristTilt if domain == Domain::WristPolicy => c"persist.car_cover_screen_off",
            Self::WristTilt => c"persist.screen.wrist_tilt_mode",
            Self::AlwaysOnHours => c"persist.screen.aod_duration",
            Self::VibrationMode => c"persist.vibration.mode",
            Self::VibrationDisabled => c"persist.vibration_disable",
            Self::OffBody => c"persist.reminder_manager.offbody_mode",
            Self::NotifyScreen => c"persist.notifications_auto_screen",
            Self::NotifyLockedPhone => c"persist.notifications_only_lock",
            Self::NotifyWristDrop => c"persist.notifications_wrist_drop",
            Self::NotifyOnlyWorn => c"persist.notifications_only_on_wrist",
            Self::NotifyRaiseWrist => c"persist.wrist_tilt_notify_switch",
            Self::NotifyHangWrist => c"persist.hang_wrist_notify_status",
            Self::SyncDnd => c"persist.is_sync_dnd",
            Self::WatchfaceEdit => c"persist.watchface_edit_enable",
            Self::QuickGesture => c"persist.switch_guestre_state",
            Self::SlideUp => c"persist.screen.touch_slide_up",
            Self::GnssMode => c"persist.gnss_mode",
            Self::ManualDnd => c"persist.dnd_rule.manual.active",
            Self::QuietEnabled => c"persist.quiet_mode.on",
            Self::QuietAllDay => c"persist.quiet_mode.all_day_on",
            Self::QuietHours => c"persist.quiet_mode.begin_end_time",
            Self::ReturnHome if domain == Domain::DialDelay => c"persist.back_dial_id",
            Self::ReturnHome => c"persist.screen.back_home_time",
            Self::ControlLabels => c"persist.ctrl_center_show_text",
            Self::CrownSide => c"persist.crown.switch",
            Self::WristSide => c"persist.wrist.switch",
            Self::RedDot => c"persist.red_dot.switch",
            Self::Sunlight if domain == Domain::SunlightMode => c"persist.sunshine_mode",
            Self::Sunlight => c"persist.brightness_sunshine_state",
            Self::NotifyCenter if domain == Domain::FocusNotify => c"persist.focus_notify",
            Self::NotifyCenter => c"persist.notify_center_state",
            Self::Screenshot if domain == Domain::Switch => c"persist.preferrence_screenshot",
            Self::Screenshot => c"persist.screenshot.switch",
            Self::VibrateLauncher => c"persist.vibrate_launcher_state",
            Self::VibrateBack => c"persist.vibrate_back_state",
            Self::SingleTap => c"persist.screen.touch_single_click",
            Self::WristHours => c"persist.screen.wrist_tilt_duration",
        }
    }
}

// Same layout in the ROM table and on the host. Only the firmware calls
// these functions. The host serializes addresses as little-endian words.
macro_rules! addresses {
    ($($name:ident = $ty:ty;)+) => {$(
        #[cfg(target_os = "none")]
        pub type $name = $ty;
        #[cfg(not(target_os = "none"))]
        pub type $name = u32;
    )+};
}
addresses! {
    Get = unsafe extern "C" fn() -> u32;
    Set = unsafe extern "C" fn(u32);
    Times = unsafe extern "C" fn(*mut i32, *mut i32);
    TimesRange = unsafe extern "C" fn(u32, *mut i32);
    Word = *const u32;
    Byte = *const u8;
    AccessSwitch = unsafe extern "C" fn(u32, u32, u32) -> u32;
    GetSwitch = unsafe extern "C" fn(u32) -> u32;
    GetBlob = unsafe extern "C" fn(*const u8, *mut u8, u32) -> i32;
    SetBlob = unsafe extern "C" fn(*const u8, *const u8, u32) -> i32;
    SetOption = unsafe extern "C" fn(*mut u8, u32) -> u32;
    SetSwitch = unsafe extern "C" fn(u32, u32) -> u32;
    GetProperty = unsafe extern "C" fn(*const u8, u32) -> u32;
    SetProperty = unsafe extern "C" fn(*const u8, u32) -> i32;
    Publish = unsafe extern "C" fn(u32, u32, u32);
    GetNamed = unsafe extern "C" fn(*const u8) -> u32;
    SetTimeout = unsafe extern "C" fn(u32, u32, u32);
    SetNamed = unsafe extern "C" fn(*const u8, u32, u32) -> u32;
}

// APs that inline their getter can still expose its read-only source.
// Setters must always be actual firmware functions.
#[repr(C, u32)]
#[derive(Clone, Copy)]
#[allow(dead_code)] // Constructed on the host, matched on the guest.
pub enum Method {
    Unsupported = 0,
    Scalar(Get, Set) = 1,
    Window(Times, Times) = 2,
    CachedWord(Word, Set) = 3,
    CachedByte(Byte, Set) = 4,
    // Two adjacent struct tm values. Some optimized builds retain no
    // callable setter, so expose read-only hours without impersonating UI.
    CachedWindow(Word, Option<Times>) = 5,
    Indexed(AccessSwitch, u32) = 6,
    SwitchCache(GetSwitch, SetSwitch) = 7,
    Named(GetNamed, SetNamed) = 8,
    Timeout(Word, SetTimeout) = 9,
    // Settings read directly through the stock typed property client.
    // Some products also notify the service after changing the value.
    Property(GetProperty, Option<SetProperty>) = 10,
    ReadByte(Byte) = 11,
    PackedWindow(Word, Option<Times>) = 12,
    // Firmware has separate entry points for enabling and disabling.
    SplitSwitch(Byte, Set) = 13,
    // The option handler keeps a live byte outside the settings page.
    // Only handlers verified to ignore their context can be bound.
    OptionSwitch(Byte, SetOption) = 14,
    ReadWord(Word) = 15,
    DialPreset(GetBlob, SetBlob) = 16,
    // Boolean properties share a client, but the factory default and
    // optional notification of the live service depend on the setting.
    Toggle(u32, Option<Set>) = 17,
    // Two adjacent struct tm values passed through one contiguous range.
    CachedWindowRange(Word, Option<TimesRange>) = 18,
}

impl Method {
    pub const fn writable(&self) -> bool {
        !matches!(
            self,
            Self::Unsupported
                | Self::CachedWindow(_, None)
                | Self::Property(_, None)
                | Self::ReadWord(_)
                | Self::ReadByte(_)
                | Self::PackedWindow(_, None)
                | Self::CachedWindowRange(_, None)
        )
    }
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Accessor {
    pub method: Method,
    pub domain: Domain,
}

/// Data proxy variants differ only in the width of a topic's descriptor.
pub const WIDE_TOPIC: u32 = 1;
/// Older KVDB servers finish the commit by closing without a status.
pub const COMMIT_NO_REPLY: u32 = 2;
/// Missing automatic timeout property selects the stored manual value.
pub const MANUAL_IF_UNSET: u32 = 4;

#[cfg(target_os = "none")]
#[repr(C)]
pub struct Bindings {
    pub ui_loop: *const usize,
    pub screen_loop: *const usize,
    pub mq_open: Option<unsafe extern "C" fn(*const u8, i32, ...) -> i32>,
    pub mq_send: Option<unsafe extern "C" fn(i32, *const u8, usize, u32) -> i32>,
    pub property_connect: Option<unsafe extern "C" fn() -> i32>,
    pub flags: u32,
    pub boot_session: *const usize,
    pub auto_set: Option<unsafe extern "C" fn(u32)>,
    pub republish: Option<unsafe extern "C" fn(*const u8, u32)>,
    pub accessors: [Accessor; Key::ALL.len()],
    pub publish: Option<Publish>,
    pub set_home_delay: Option<Set>,
    pub enable_all_day: Option<unsafe extern "C" fn()>,
    pub get_bool: Option<GetProperty>,
    pub set_bool: Option<SetProperty>,
}
