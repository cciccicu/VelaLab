//! Band 11 releases share one native settings ABI. Values here are the
//! per-image entry points and data, independent of the factory NFC identity.
use super::*;

struct Services {
    base: Bindings,
    automatic: u32,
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
        AdaptiveScreen {
            base: self.base,
            screen: self.screen,
            manual_default: false,
            automatic: self.automatic,
            slide: self.slide,
            aod_hours: self.aod_hours,
            aod_range: false,
            wrist_hours: self.wrist_hours,
        }
        .bind(0x8f0)
        .toggles(
            self.get_bool,
            self.set_bool,
            None,
            &[WatchfaceEdit, RedDot, VibrateLauncher, VibrateBack],
        )
        .single_tap_state()
        .home_delay(None)
        .with(Sunlight, Boolean, Toggle(1, None))
        .with(NotifyCenter, Boolean, Toggle(0, None))
        .with(QuickGesture, Boolean, Property(self.get_bool, None))
        .with(ManualDnd, Switch, CachedByte(self.dnd_state, self.set_dnd))
    }
}

#[rustfmt::skip]
pub(in crate::guest) static Q66_139: Bindings = Services {
    base: Bindings::new(0x200c30e4, 0x200c2518, Display::new(0xc6d0e78, 0xc6cdfdc, 0xc6cd6a8, 0xc6cf254, 0xc6cdb84, 0xc6cf33c), 0xc338cdc, 0xc3571dc, 0xc4af338),
    automatic: 0xc6c87e4,
    screen: Screen {
        dimmer: 0xc6cdd1c, auto_brightness: 0xc6cd644, brightness: 0xc6cd670,
        double_tap: 0xc6cd408, palm: 0xc6cd4a0, always_on: 0xc6cf78c, wrist: 0xc6cf440,
    },
    aod_hours: 0xc6ceff8, wrist_hours: 0xc6cf498, get_bool: 0xc4af67c, set_bool: 0xc4ae42c,
    slide: 0xc6cd454, dnd_state: 0x200c3235, set_dnd: 0xc6d7d9c,
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static Q66_155: Bindings = Services {
    base: Bindings::new(0x200c30e4, 0x200c2518, Display::new(0xc6d0e68, 0xc6cdfcc, 0xc6cd698, 0xc6cf244, 0xc6cdb74, 0xc6cf32c), 0xc338cdc, 0xc3571dc, 0xc4af338),
    automatic: 0xc6c87d4,
    screen: Screen {
        dimmer: 0xc6cdd0c, auto_brightness: 0xc6cd634, brightness: 0xc6cd660,
        double_tap: 0xc6cd3f8, palm: 0xc6cd490, always_on: 0xc6cf77c, wrist: 0xc6cf430,
    },
    aod_hours: 0xc6cefe8, wrist_hours: 0xc6cf488, get_bool: 0xc4af67c, set_bool: 0xc4ae42c,
    slide: 0xc6cd444, dnd_state: 0x200c3235, set_dnd: 0xc6d7d8c,
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static Q66_177: Bindings = Services {
    base: Bindings::new(0x200c2a7c, 0x200c1eb0, Display::new(0xc6cf1d4, 0xc6cc338, 0xc6cba04, 0xc6cd5b0, 0xc6cbee0, 0xc6cd698), 0xc338cdc, 0xc356e08, 0xc4af170),
    automatic: 0xc6c6b2c,
    screen: Screen {
        dimmer: 0xc6cc078, auto_brightness: 0xc6cb9a0, brightness: 0xc6cb9cc,
        double_tap: 0xc6cb764, palm: 0xc6cb7fc, always_on: 0xc6cdae8, wrist: 0xc6cd79c,
    },
    aod_hours: 0xc6cd354, wrist_hours: 0xc6cd7f4, get_bool: 0xc4af4b4, set_bool: 0xc4adfc0,
    slide: 0xc6cb7b0, dnd_state: 0x200c2bcd, set_dnd: 0xc6d60f4,
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static Q66_179: Bindings = Services {
    base: Bindings::new(0x200c2a7c, 0x200c1eb0, Display::new(0xc6cf254, 0xc6cc3b8, 0xc6cba84, 0xc6cd630, 0xc6cbf60, 0xc6cd718), 0xc338cdc, 0xc356e08, 0xc4af178),
    automatic: 0xc6c6bac,
    screen: Screen {
        dimmer: 0xc6cc0f8, auto_brightness: 0xc6cba20, brightness: 0xc6cba4c,
        double_tap: 0xc6cb7e4, palm: 0xc6cb87c, always_on: 0xc6cdb68, wrist: 0xc6cd81c,
    },
    aod_hours: 0xc6cd3d4, wrist_hours: 0xc6cd874, get_bool: 0xc4af4bc, set_bool: 0xc4adfc8,
    slide: 0xc6cb830, dnd_state: 0x200c2bcd, set_dnd: 0xc6d6174,
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static Q66_188: Bindings = Services {
    base: Bindings::new(0x200c334c, 0x200c2780, Display::new(0xc6d6464, 0xc6d47bc, 0xc6d2424, 0xc6d4840, 0xc6d458c, 0xc6d4928), 0xc338dac, 0xc3575e8, 0xc4aff34),
    automatic: 0xc6cdd5c,
    screen: Screen {
        dimmer: 0xc6d2708, auto_brightness: 0xc6d3d10, brightness: 0xc6d3d3c,
        double_tap: 0xc6d2360, palm: 0xc6d23f8, always_on: 0xc6d4d78, wrist: 0xc6d4a2c,
    },
    aod_hours: 0xc6d40f0, wrist_hours: 0xc6d4a84, get_bool: 0xc4b0278, set_bool: 0xc4af028,
    slide: 0xc6d23ac, dnd_state: 0x200c349d, set_dnd: 0xc6dd874,
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static Q66_211_215: Bindings = Services {
    base: Bindings::new(0x200c30ac, 0x200c24e0, Display::new(0xc6dbda0, 0xc6d8814, 0xc6d7ee0, 0xc6d9d6c, 0xc6d83bc, 0xc6d9e54), 0xc338eb4, 0xc3575e8, 0xc4aff80),
    automatic: 0xc6d36e0,
    screen: Screen {
        dimmer: 0xc6d8554, auto_brightness: 0xc6d7e7c, brightness: 0xc6d7ea8,
        double_tap: 0xc6d7c40, palm: 0xc6d7cd8, always_on: 0xc6da2a4, wrist: 0xc6d9f58,
    },
    aod_hours: 0xc6d9b10, wrist_hours: 0xc6d9fb0, get_bool: 0xc4b02c4, set_bool: 0xc4af074,
    slide: 0xc6d7c8c, dnd_state: 0x200c31fd, set_dnd: 0xc6e3864,
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static Q66_230: Bindings = Services {
    base: Bindings::new(0x200c2a9c, 0x200c1ed0, Display::new(0xc6d074c, 0xc6cd8b0, 0xc6ccf7c, 0xc6ceb28, 0xc6cd458, 0xc6cec10), 0xc338cdc, 0xc3571dc, 0xc4af200),
    automatic: 0xc6c80a4,
    screen: Screen {
        dimmer: 0xc6cd5f0, auto_brightness: 0xc6ccf18, brightness: 0xc6ccf44,
        double_tap: 0xc6cccdc, palm: 0xc6ccd74, always_on: 0xc6cf060, wrist: 0xc6ced14,
    },
    aod_hours: 0xc6ce8cc, wrist_hours: 0xc6ced6c, get_bool: 0xc4af544, set_bool: 0xc4ae050,
    slide: 0xc6ccd28, dnd_state: 0x200c2bed, set_dnd: 0xc6d766c,
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static Q66GL_4_200_086: Bindings = Services {
    base: Bindings::new(0x200c242c, 0x200c1860, Display::new(0xc684898, 0xc68220c, 0xc681380, 0xc681a60, 0xc6818a8, 0xc681b48), 0xc325794, 0xc33fa08, 0xc49954c),
    automatic: 0xc67d5c4,
    screen: Screen {
        dimmer: 0xc681c4c, auto_brightness: 0xc68131c, brightness: 0xc681348,
        double_tap: 0xc6810e0, palm: 0xc681178, always_on: 0xc681fbc, wrist: 0xc680e90,
    },
    aod_hours: 0xc682014, wrist_hours: 0xc680ee8, get_bool: 0xc499890, set_bool: 0xc4988ec,
    slide: 0xc68112c, dnd_state: 0x200c257d, set_dnd: 0xc6879c0,
}.bind();
