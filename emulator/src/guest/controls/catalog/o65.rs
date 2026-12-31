//! Cache layout and native actions of the REDMI Watch 5.
use super::*;

struct Services {
    base: Bindings,
    screen: Screen,
    vibration: (u32, u32),
    switches: (u32, u32),
    toggles: (u32, u32, u32),
    gesture: (u32, u32),
    dnd: Option<(u32, u32)>,
}

impl Services {
    const fn bind(self) -> Bindings {
        let (get, set, publish) = self.toggles;
        let bindings = self
            .base
            .boot_session(0xb40)
            .screen(Dimmer4800, self.screen)
            .cached_hours(None)
            .with(
                VibrationMode,
                Switch,
                CachedByte(self.vibration.0, self.vibration.1),
            )
            .named_switches(self.switches.0, self.switches.1)
            .toggles(get, set, Some(publish), &[WatchfaceEdit])
            .with(
                QuickGesture,
                Boolean,
                Scalar(self.gesture.0, self.gesture.1),
            );
        match self.dnd {
            Some((state, set)) => bindings.with(ManualDnd, Switch, CachedByte(state, set)),
            None => bindings,
        }
    }
}

#[rustfmt::skip]
pub(in crate::guest) static O65_3_100_038: Bindings = Services {
    base: Bindings::new(0x3c276dc4, 0x3c25a648, Display::new(0xc654934, 0xc654354, 0xc64e8ec, 0xc654540, 0xc654278, 0xc65462c), 0xc555558, 0xc258964, 0xc6943e8),
    screen: Screen {
        dimmer: 0xc6547c0, auto_brightness: 0xc64e888, brightness: 0xc64e8b4,
        double_tap: 0xc64e7ec, palm: 0xc64e85c, always_on: 0xc6554dc, wrist: 0xc64e770,
    },
    vibration: (0x3c1afb64, 0xc6dd324), switches: (0xc49ad28, 0xc49aad8),
    toggles: (0xc6947a8, 0xc68dea8, 0xc63006a), gesture: (0xc53ca54, 0xc53c9b4),
    dnd: None,
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static O65_3_100_096: Bindings = Services {
    base: Bindings::new(0x3c27b1c4, 0x3c25dcb0, Display::new(0xc6598c0, 0xc6570c4, 0xc655e80, 0xc6568ec, 0xc656ae0, 0xc6569d8), 0xc560cb4, 0xc25c334, 0xc696b6c),
    screen: Screen {
        dimmer: 0xc6582f4, auto_brightness: 0xc6583f0, brightness: 0xc65841c,
        double_tap: 0xc658378, palm: 0xc6583c4, always_on: 0xc658624, wrist: 0xc658320,
    },
    vibration: (0x3c1b3074, 0xc6e6194), switches: (0xc4baf60, 0xc4bac98),
    toggles: (0xc696c7c, 0xc6957f0, 0xc637c94), gesture: (0xc541f4c, 0xc541eac),
    dnd: Some((0x3c268985, 0xc6374f0)),
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static O65_3_100_102: Bindings = Services {
    base: Bindings::new(0x3c27b194, 0x3c25da60, Display::new(0xc659940, 0xc657144, 0xc655f00, 0xc65696c, 0xc656b60, 0xc656a58), 0xc560d34, 0xc25c334, 0xc696bec),
    screen: Screen {
        dimmer: 0xc658374, auto_brightness: 0xc658470, brightness: 0xc65849c,
        double_tap: 0xc6583f8, palm: 0xc658444, always_on: 0xc6586a4, wrist: 0xc6583a0,
    },
    vibration: (0x3c1b26d4, 0xc6e622c), switches: (0xc4bafe0, 0xc4bad18),
    toggles: (0xc696cfc, 0xc695870, 0xc637d14), gesture: (0xc541fcc, 0xc541f2c),
    dnd: Some((0x3c268955, 0xc637570)),
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static O65_3_100_105: Bindings = Services {
    base: Bindings::new(0x3c27b2a4, 0x3c25dc28, Display::new(0xc659978, 0xc65717c, 0xc655f38, 0xc6569a4, 0xc656b98, 0xc656a90), 0xc55b4d8, 0xc25c414, 0xc696c24),
    screen: Screen {
        dimmer: 0xc6583ac, auto_brightness: 0xc6584a8, brightness: 0xc6584d4,
        double_tap: 0xc658430, palm: 0xc65847c, always_on: 0xc6586dc, wrist: 0xc6583d8,
    },
    vibration: (0x3c1b28d4, 0xc6e624c), switches: (0xc4c0274, 0xc4bffc8),
    toggles: (0xc696d34, 0xc6958a8, 0xc637d4c), gesture: (0xc5414d8, 0xc541438),
    dnd: Some((0x3c2686c5, 0xc6375a8)),
}.bind();

#[cfg(velalab_device_lab)]
pub(in crate::guest) static O65W_2_2_111: Bindings =
    Bindings::new(0x3c26fde4, 0x3c268f48, Display::new(0xc5226f0, 0xc52084c, 0xc51ee2c, 0xc51f83c, 0xc520174, 0xc51f928), 0xc4a3f28, 0xc57d15e, 0xc539378)
        .boot_session(0x8c0)
        .screen(
            Dimmer4800,
            Screen {
                dimmer: 0xc521964,
                auto_brightness: 0xc521a60,
                brightness: 0xc521a8c,
                double_tap: 0xc5219e8,
                palm: 0xc521a34,
                always_on: 0xc521cbc,
                wrist: 0xc521990,
            },
        );
