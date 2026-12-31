//! Watch S5 41 mm screen, input and property services.
use super::*;

struct Services {
    base: Bindings,
    automatic: u32,
    set_property: u32,
    screen: Screen,
    aod_hours: (u32, u32),
    wrist_hours: (u32, u32),
    off_body: (u32, u32),
    notification: u32,
    toggles: (u32, u32, u32),
    dial: (u32, u32, u32),
    labels: (u32, u32),
    gesture: (u32, u32),
    gnss: u32,
    dnd: (u32, u32),
}

impl Services {
    const fn bind(self, session: u32) -> Bindings {
        let (get, set, publish) = self.toggles;
        let (dial_get, dial_set, screen) = self.dial;
        self.base
            .boot_session(session)
            .flags(WIDE_TOPIC)
            .timeout(TimeoutPolicy::Split {
                automatic: self.automatic,
                republish: Some(self.set_property),
            })
            .screen(AdaptiveDimmer, self.screen)
            .with(
                AlwaysOnHours,
                Window,
                Times(self.aod_hours.0, self.aod_hours.1),
            )
            .with(
                WristHours,
                Window,
                Times(self.wrist_hours.0, self.wrist_hours.1),
            )
            .with(
                OffBody,
                Switch,
                CachedByte(self.off_body.0, self.off_body.1),
            )
            .notifications(self.notification, 1)
            .with(NotifyHangWrist, Boolean, Indexed(self.notification, 2))
            .toggles(get, set, Some(publish), &[WatchfaceEdit, Screenshot])
            .dial_preset(dial_get, dial_set, Some(screen))
            .single_tap_state()
            .with(
                ControlLabels,
                Boolean,
                CachedByte(self.labels.0, self.labels.1),
            )
            .with(
                QuickGesture,
                Boolean,
                Scalar(self.gesture.0, self.gesture.1),
            )
            .with(GnssMode, Mode, Property(self.gnss, Some(self.set_property)))
            .with(ManualDnd, Switch, CachedByte(self.dnd.0, self.dnd.1))
    }
}

#[rustfmt::skip]
pub(in crate::guest) static Q63_4_101_020: Bindings = Services {
    base: Bindings::new(0x1892567c, 0x18924d40, Display::new(0x110b4014, 0x110b3e88, 0x110b31d4, 0x110b3240, 0x110b34e4, 0x110b3314), 0x1083ddb0, 0x1086f1da, 0x10bea9a0),
    automatic: 0x110b2de8, set_property: 0x10beb160,
    screen: Screen {
        dimmer: 0x110b2e1c, auto_brightness: 0x110b3128, brightness: 0x110b316c,
        double_tap: 0x110b3078, palm: 0x110b30ec, always_on: 0x110b2e5c, wrist: 0x110b2f64,
    },
    aod_hours: (0x110b2f28, 0x110b2ed4), wrist_hours: (0x110b303c, 0x110b2fe0),
    off_body: (0x1892443b, 0x11093ed0), notification: 0x10c069f0,
    toggles: (0x10beb0cc, 0x10beb0ac, 0x10c0bed8), dial: (0x10beb2e2, 0x10beb25e, 0x110b31b4),
    labels: (0x1892371c, 0x1108e9e8), gesture: (0x10c04880, 0x10c0478c),
    gnss: 0x10beb188, dnd: (0x18925e1d, 0x110c6ae0),
}.bind(0x8f8);

#[rustfmt::skip]
pub(in crate::guest) static Q63_4_101_026: Bindings = Services {
    base: Bindings::new(0x1892567c, 0x18924d40, Display::new(0x110b3fc4, 0x110b3e38, 0x110b3184, 0x110b31f0, 0x110b3494, 0x110b32c4), 0x1083ddb0, 0x1086f1da, 0x10bea9a0),
    automatic: 0x110b2d98, set_property: 0x10beb160,
    screen: Screen {
        dimmer: 0x110b2dcc, auto_brightness: 0x110b30d8, brightness: 0x110b311c,
        double_tap: 0x110b3028, palm: 0x110b309c, always_on: 0x110b2e0c, wrist: 0x110b2f14,
    },
    aod_hours: (0x110b2ed8, 0x110b2e84), wrist_hours: (0x110b2fec, 0x110b2f90),
    off_body: (0x1892443b, 0x11093e80), notification: 0x10c069f0,
    toggles: (0x10beb0cc, 0x10beb0ac, 0x10c0bed8), dial: (0x10beb2e2, 0x10beb25e, 0x110b3164),
    labels: (0x1892371c, 0x1108e998), gesture: (0x10c04880, 0x10c0478c),
    gnss: 0x10beb188, dnd: (0x18925e1d, 0x110c6a90),
}.bind(0x8f8);

#[rustfmt::skip]
pub(in crate::guest) static Q63_4_101_038: Bindings = Services {
    base: Bindings::new(0x18928354, 0x18927a18, Display::new(0x110a9568, 0x110a93dc, 0x110a8728, 0x110a8794, 0x110a8a38, 0x110a8868), 0x10840818, 0x1087231a, 0x10bee0d0),
    automatic: 0x110a833c, set_property: 0x10bee890,
    screen: Screen {
        dimmer: 0x110a8370, auto_brightness: 0x110a867c, brightness: 0x110a86c0,
        double_tap: 0x110a85cc, palm: 0x110a8640, always_on: 0x110a83b0, wrist: 0x110a84b8,
    },
    aod_hours: (0x110a847c, 0x110a8428), wrist_hours: (0x110a8590, 0x110a8534),
    off_body: (0x1892710b, 0x110888f0), notification: 0x10c0a078,
    toggles: (0x10bee7fc, 0x10bee7dc, 0x10c0fdd8), dial: (0x10beea12, 0x10bee98e, 0x110a8708),
    labels: (0x189263ec, 0x11083280), gesture: (0x10c07f08, 0x10c07e14),
    gnss: 0x10bee8b8, dnd: (0x1892a4e5, 0x110bd08c),
}.bind(0x8f8);

#[cfg(velalab_device_lab)]
#[rustfmt::skip]
pub(in crate::guest) static Q63GL_4_201_050: Bindings = Services {
    base: Bindings::new(0x186ded8c, 0x186de270, Display::new(0x10e6ce10, 0x10e6cc84, 0x10e6bfd0, 0x10e6c03c, 0x10e6c2e0, 0x10e6c110), 0x105fcf2c, 0x1062dd0a, 0x1095c5e0),
    automatic: 0x10e6bbe4, set_property: 0x1095cda0,
    screen: Screen {
        dimmer: 0x10e6bc18, auto_brightness: 0x10e6bf24, brightness: 0x10e6bf68,
        double_tap: 0x10e6be74, palm: 0x10e6bee8, always_on: 0x10e6bc58, wrist: 0x10e6bd60,
    },
    aod_hours: (0x10e6bd24, 0x10e6bcd0), wrist_hours: (0x10e6be38, 0x10e6bddc),
    off_body: (0x186dd8d3, 0x10e4c174), notification: 0x10979580,
    toggles: (0x1095cd0c, 0x1095ccec, 0x109cee30), dial: (0x1095cf22, 0x1095ce9e, 0x10e6bfb0),
    labels: (0x186dc754, 0x10e46b4c), gesture: (0x10977468, 0x10977374),
    gnss: 0x1095cdc8, dnd: (0x186df425, 0x10e7efb0),
}.bind(0xad8);
