//! Stock UI queues and native screen setters on REDMI Watch 7.
use super::*;

#[rustfmt::skip]
pub(in crate::guest) static Q65_4_100_121: Bindings = AdaptiveScreen {
    base: Bindings::new(0x3c2da00c, 0x3c2d9608, Display::new(0xcbb29c8, 0xcbb0ed4, 0xcbb1fd4, 0xcbb22a0, 0xcbb2480, 0xcbb2040), 0xccbf8f0, 0xcd12eb0, 0),
    screen: Screen {
        dimmer: 0xcbb18d0, auto_brightness: 0xcbb1ec4, brightness: 0xcbb1f24,
        double_tap: 0xcbb1ce4, palm: 0xcbb1e4c, always_on: 0xcbb1934, wrist: 0xcbb1b50,
    },
    manual_default: false,
    aod_range: false,
    automatic: 0xcbb1880, slide: 0xcbb1d98, aod_hours: 0xcbb19ec, wrist_hours: 0xcbb1c0c,
}.bind(0x9c0);

#[rustfmt::skip]
pub(in crate::guest) static Q65_4_100_133: Bindings = AdaptiveScreen {
    base: Bindings::new(0x3c2d04ac, 0x3c2cfaa8, Display::new(0xcb99668, 0xcb97bc4, 0xcb98cf0, 0xcb98fbc, 0xcb9919c, 0xcb98d5c), 0xcca6780, 0xccf7978, 0),
    screen: Screen {
        dimmer: 0xcb985e0, auto_brightness: 0xcb98be0, brightness: 0xcb98c40,
        double_tap: 0xcb98a00, palm: 0xcb98b68, always_on: 0xcb98644, wrist: 0xcb98860,
    },
    manual_default: false,
    aod_range: false,
    automatic: 0xcb98590, slide: 0xcb98ab4, aod_hours: 0xcb986fc, wrist_hours: 0xcb98928,
}.bind(0x9c0);
