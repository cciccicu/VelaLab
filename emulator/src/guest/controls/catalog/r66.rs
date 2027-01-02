//! Band 12 releases share one native settings ABI. Values here are the
//! per-image entry points and data, independent of the factory NFC identity.
use super::*;

struct Services {
    base: Bindings,
    republish: u32,
    screen: Screen,
    aod_hours: u32,
    wrist_hours: u32,
    get_bool: u32,
    set_bool: u32,
    slide: u32,
    dnd_state: u32,
    set_dnd: u32,
}

impl Services {
    const fn bind(self) -> Bindings {
        let base = self.base.screen_loop;
        self.base
            .boot_session(0x9c0)
            .flags(WIDE_TOPIC)
            .timeout(TimeoutPolicy::Combined {
                republish: self.republish,
            })
            .screen(AdaptiveDimmer, self.screen)
            .slide_up(self.slide)
            .with(
                AlwaysOnHours,
                Window,
                CachedWindowRange(base + 8, Some(self.aod_hours)),
            )
            .with(
                WristHours,
                Window,
                CachedWindow(base + 0x64, Some(self.wrist_hours)),
            )
            .toggles(
                self.get_bool,
                self.set_bool,
                None,
                &[WatchfaceEdit, RedDot, VibrateLauncher, VibrateBack],
            )
            .single_tap_state()
            .home_delay(None)
            .with(Sunlight, Boolean, Toggle(1, None))
            .with(NotifyCenter, FocusNotify, Toggle(0, None))
            .with(QuickGesture, Boolean, Property(self.get_bool, None))
            .with(ManualDnd, Switch, CachedByte(self.dnd_state, self.set_dnd))
    }
}

#[rustfmt::skip]
pub(in crate::guest) static R66_002: Bindings = Services {
    base: Bindings::new(0x200b8848, 0x200a8d08, Display::new(0xc595158, 0xc58ff3c, 0xc58f578, 0xc59439c, 0xc58faa0, 0xc5944ac), 0xc63827c, 0xc6601cc, 0xc34130c),
    republish: 0xc58c984,
    screen: Screen {
        dimmer: 0xc48a428, auto_brightness: 0xc58f50c, brightness: 0xc58f53c,
        double_tap: 0xc58f2b4, palm: 0xc58f354, always_on: 0xc594974, wrist: 0xc5945ec,
    },
    aod_hours: 0xc48a370, wrist_hours: 0xc594648, get_bool: 0xc341f04, set_bool: 0xc33dba0,
    slide: 0xc58f304, dnd_state: 0x200afc65, set_dnd: 0xc5a0978,
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static R66_005: Bindings = Services {
    base: Bindings::new(0x200b8518, 0x200a8c98, Display::new(0xc5983ec, 0xc59259c, 0xc591bd8, 0xc5975d0, 0xc592100, 0xc5976e0), 0xc639acc, 0xc661a18, 0xc340720),
    republish: 0xc58f02c,
    screen: Screen {
        dimmer: 0xc489b1c, auto_brightness: 0xc591b6c, brightness: 0xc591b9c,
        double_tap: 0xc591914, palm: 0xc5919b4, always_on: 0xc597c08, wrist: 0xc597820,
    },
    aod_hours: 0xc489a64, wrist_hours: 0xc59787c, get_bool: 0xc341318, set_bool: 0xc33d054,
    slide: 0xc591964, dnd_state: 0x200b07c5, set_dnd: 0xc5a4244,
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static R66_007: Bindings = Services {
    base: Bindings::new(0x200b93a8, 0x200a8f68, Display::new(0xc598a80, 0xc596c8c, 0xc5962c8, 0xc598094, 0xc5967f0, 0xc5981a4), 0xc639a6c, 0xc65ca50, 0xc338484),
    republish: 0xc591b74,
    screen: Screen {
        dimmer: 0xc48d454, auto_brightness: 0xc59625c, brightness: 0xc59628c,
        double_tap: 0xc596004, palm: 0xc5960a4, always_on: 0xc5986cc, wrist: 0xc5982e4,
    },
    aod_hours: 0xc48d39c, wrist_hours: 0xc598340, get_bool: 0xc33529c, set_bool: 0xc3351d4,
    slide: 0xc596054, dnd_state: 0x200afeed, set_dnd: 0xc5a213c,
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static R66_013: Bindings = Services {
    base: Bindings::new(0x200b9468, 0x200a9110, Display::new(0xc59a8d4, 0xc598ae0, 0xc59811c, 0xc599ee8, 0xc598644, 0xc599ff8), 0xc63ba2c, 0xc65e954, 0xc338480),
    republish: 0xc59398c,
    screen: Screen {
        dimmer: 0xc48d118, auto_brightness: 0xc5980b0, brightness: 0xc5980e0,
        double_tap: 0xc597e58, palm: 0xc597ef8, always_on: 0xc59a520, wrist: 0xc59a138,
    },
    aod_hours: 0xc48d060, wrist_hours: 0xc59a194, get_bool: 0xc335298, set_bool: 0xc3351d0,
    slide: 0xc597ea8, dnd_state: 0x200aff05, set_dnd: 0xc5a40a0,
}.bind();
