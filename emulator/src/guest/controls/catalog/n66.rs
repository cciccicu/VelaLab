//! Handled by the gesture service, with a binary vibration switch.
use super::*;

const fn bind(services: BandServices, (get, set): (u32, u32)) -> Bindings {
    services
        .bind(Switch, Scalar(get, set))
        .boot_session(0x860)
        .flags(COMMIT_NO_REPLY)
}

#[rustfmt::skip]
pub(in crate::guest) static N66_17: Bindings = bind(BandServices {
    base: Bindings::new(0x200a8fb8, 0x2009b090, Display::new(0xc461880, 0xc45e834, 0xc45da5c, 0xc45e8a0, 0xc45e6a0, 0xc45e98c), 0xc399254, 0xc141544, 0xc3f1858),
    screen: Screen {
        dimmer: 0xc460170, auto_brightness: 0xc460300, brightness: 0xc46032c,
        double_tap: 0xc46023c, palm: 0xc4602d4, always_on: 0xc46019c, wrist: 0xc4601e4,
    },
    vibration: (0x2009ffb8, 0xc46f6e4), muted: (0x200a0260, 0xc4f1bf0),
    off_body: (0x2009fd54, 0xc4f1cbc), notify: 0xc38e53c,
    toggles: (0xc3f1ac4, 0xc3f0168, 0xc44a154), slide: 0xc460288,
    dnd: None, // No verified rule-manager state in this release.
}, (0xc386408, 0xc3874e0));

#[rustfmt::skip]
pub(in crate::guest) static N66_32: Bindings = bind(BandServices {
    base: Bindings::new(0x200a8d30, 0x2009b330, Display::new(0xc45fff0, 0xc45db30, 0xc45cd58, 0xc45db9c, 0xc45d99c, 0xc45dc88), 0xc392c94, 0xc141544, 0xc3e67a0),
    screen: Screen {
        dimmer: 0xc45f558, auto_brightness: 0xc45f6e8, brightness: 0xc45f714,
        double_tap: 0xc45f624, palm: 0xc45f6bc, always_on: 0xc45f584, wrist: 0xc45f5cc,
    },
    vibration: (0x200a0371, 0xc477900), muted: (0x2009e8c1, 0xc4f2680),
    off_body: (0x200a0178, 0xc4f2790), notify: 0xc38a57c,
    toggles: (0xc3e6bbc, 0xc3e4f88, 0xc4486a8), slide: 0xc45f670,
    dnd: Some((0x2009cb15, 0xc46d87c)),
}, (0xc38a518, 0xc38e2b8));

#[rustfmt::skip]
pub(in crate::guest) static N66_35: Bindings = bind(BandServices {
    base: Bindings::new(0x200a8ca8, 0x2009b2b0, Display::new(0xc460168, 0xc45dca8, 0xc45ced0, 0xc45dd14, 0xc45db14, 0xc45de00), 0xc392e14, 0xc141534, 0xc3e6920),
    screen: Screen {
        dimmer: 0xc45f6d0, auto_brightness: 0xc45f860, brightness: 0xc45f88c,
        double_tap: 0xc45f79c, palm: 0xc45f834, always_on: 0xc45f6fc, wrist: 0xc45f744,
    },
    vibration: (0x200a02e1, 0xc477a78), muted: (0x2009e831, 0xc4f2820),
    off_body: (0x200a00e8, 0xc4f2930), notify: 0xc38a6fc,
    toggles: (0xc3e6d3c, 0xc3e5108, 0xc448820), slide: 0xc45f7e8,
    dnd: Some((0x2009ca85, 0xc46d9f4)),
}, (0xc38a698, 0xc38e438));

#[cfg(velalab_device_lab)]
#[rustfmt::skip]
pub(in crate::guest) static N66GL_2_3_98: Bindings = bind(BandServices {
    base: Bindings::new(0x200ac628, 0x2009f200, Display::new(0xc451558, 0xc44ea70, 0xc44dc98, 0xc44eadc, 0xc44e8dc, 0xc44ebc8), 0xc38a6c0, 0xc14140c, 0xc3e1b00),
    screen: Screen {
        dimmer: 0xc4503f8, auto_brightness: 0xc450588, brightness: 0xc4505b4,
        double_tap: 0xc4504c4, palm: 0xc45055c, always_on: 0xc450424, wrist: 0xc45046c,
    },
    vibration: (0x200a4199, 0xc45f060), muted: (0x200a2985, 0xc4d8b18),
    off_body: (0x200a28f8, 0xc4d8be4), notify: 0xc378ed4,
    toggles: (0xc3e22cc, 0xc3df27c, 0xc43a0d8), slide: 0xc450510,
    dnd: None, // No verified rule-manager state in this release.
}, (0xc378d70, 0xc379e44));
