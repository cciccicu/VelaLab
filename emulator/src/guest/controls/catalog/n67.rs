//! Four switches share one stock notification cache and a single writer.
use super::*;

struct Services {
    base: Bindings,
    screen: Screen,
    vibration: (u32, u32),
    notify: Option<(u32, u32)>,
    toggles: (u32, u32, u32),
    gesture: (u32, u32),
    slide: u32,
    quiet: (u32, u32, u32, u32),
}

impl Services {
    const fn bind(self) -> Bindings {
        let (get, set, publish) = self.toggles;
        let (state, enable, window, save) = self.quiet;
        let bindings = self
            .base
            .boot_session(0x898)
            .flags(COMMIT_NO_REPLY)
            .screen(Dimmer5000, self.screen)
            .cached_hours(None)
            .with(
                VibrationMode,
                Mode,
                CachedByte(self.vibration.0, self.vibration.1),
            )
            .toggles(get, set, Some(publish), &[WatchfaceEdit])
            .with(
                QuickGesture,
                Boolean,
                Scalar(self.gesture.0, self.gesture.1),
            )
            .slide_up(self.slide)
            .quiet(state, enable, None, window, Some(save));
        match self.notify {
            Some((read, write)) => bindings
                .with(NotifyScreen, Boolean, SwitchCache(read, write))
                .with(NotifyLockedPhone, Boolean, SwitchCache(read, write))
                .with(NotifyOnlyWorn, Boolean, SwitchCache(read, write))
                .with(NotifyRaiseWrist, Boolean, SwitchCache(read, write)),
            None => bindings,
        }
    }
}

#[rustfmt::skip]
pub(in crate::guest) static N67_171: Bindings = Services {
    base: Bindings::new(0x200d3710, 0x200b6680, 0xc381a3c, 0xc0c3434, 0xc49f828),
    screen: Screen {
        dimmer: 0xc44e1dc, auto_brightness: 0xc44f298, brightness: 0xc44f2c4,
        double_tap: 0xc44e014, palm: 0xc44e0ac, always_on: 0xc44dbbc, wrist: 0xc44de60,
    },
    vibration: (0x200cd934, 0xc4ed2d8), notify: None,
    toggles: (0xc49fa00, 0xc49ad50, 0xc439604), gesture: (0xc36b2a4, 0xc36c220), slide: 0xc44e060,
    quiet: (0x200d2e19, 0xc45f8c4, 0x200ad6a0, 0xc4ed31c),
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static N67_175: Bindings = Services {
    base: Bindings::new(0x200d29b8, 0x200b6680, 0xc384cac, 0xc0c3434, 0xc49dbf4),
    screen: Screen {
        dimmer: 0xc44d9ec, auto_brightness: 0xc44eaa8, brightness: 0xc44ead4,
        double_tap: 0xc44d824, palm: 0xc44d8bc, always_on: 0xc44d3cc, wrist: 0xc44d670,
    },
    vibration: (0x200cd450, 0xc4ed2b0), notify: None,
    toggles: (0xc49ddcc, 0xc49829c, 0xc4379f4), gesture: (0xc368c94, 0xc36a324), slide: 0xc44d870,
    quiet: (0x200d2079, 0xc45e234, 0x200ad3b0, 0xc4ed2f4),
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static N67_187: Bindings = Services {
    base: Bindings::new(0x200d2940, 0x200b5be0, 0xc37fc2c, 0xc0c29b4, 0xc49f368),
    screen: Screen {
        dimmer: 0xc44d21c, auto_brightness: 0xc44e2d8, brightness: 0xc44e304,
        double_tap: 0xc44d054, palm: 0xc44d0ec, always_on: 0xc44cbfc, wrist: 0xc44cea0,
    },
    vibration: (0x200ccb12, 0xc4ed6e8), notify: Some((0xc2c7ec0, 0xc2c7f5c)),
    toggles: (0xc49f540, 0xc49a890, 0xc43786c), gesture: (0xc369a34, 0xc36acd8), slide: 0xc44d0a0,
    quiet: (0x200d2049, 0xc45f138, 0x200acbc8, 0xc4ed72c),
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static N67_190: Bindings = Services {
    base: Bindings::new(0x200d1684, 0x200b5bd0, 0xc3802bc, 0xc0c29b4, 0xc49d69c),
    screen: Screen {
        dimmer: 0xc44bbe4, auto_brightness: 0xc44cca0, brightness: 0xc44cccc,
        double_tap: 0xc44ba1c, palm: 0xc44bab4, always_on: 0xc44b5c4, wrist: 0xc44b868,
    },
    vibration: (0x200cc6bc, 0xc4ed620), notify: Some((0xc2ca85c, 0xc2ca8f8)),
    toggles: (0xc49d874, 0xc497d44, 0xc43466c), gesture: (0xc366c48, 0xc3684e4), slide: 0xc44ba68,
    quiet: (0x200d27f9, 0xc45ba6c, 0x200accdc, 0xc4ed664),
}.bind();
