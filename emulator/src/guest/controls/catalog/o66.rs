//! This family publishes gestures as a property and vibration as a mode.
use super::*;

const fn bind(services: BandServices) -> Bindings {
    let get = services.toggles.0;
    services.bind(Mode, Property(get, None)).boot_session(0x8c0)
}

#[rustfmt::skip]
pub(in crate::guest) static O66_16: Bindings = bind(BandServices {
    base: Bindings::new(0x200b1e24, 0x200a1108, Display::new(0xc46f174, 0xc46d298, 0xc46c7b4, 0xc46c824, 0xc46ce54, 0xc46c910), 0xc38d810, 0xc0e937c, 0xc4ca8f8),
    screen: Screen {
        dimmer: 0xc46e170, auto_brightness: 0xc46e2b8, brightness: 0xc46e2e4,
        double_tap: 0xc46e1f4, palm: 0xc46e28c, always_on: 0xc46e510, wrist: 0xc46e19c,
    },
    vibration: (0x200ad472, 0xc4753a8), muted: (0x200a289c, 0xc51ace8),
    off_body: (0x200ad590, 0xc51aec4), notify: 0xc37fb14,
    toggles: (0xc4d0910, 0xc4c7f3c, 0xc4441a4), slide: 0xc46e240,
    dnd: None, // No manual DND rule manager in this image.
});

#[rustfmt::skip]
pub(in crate::guest) static O66_23: Bindings = bind(BandServices {
    base: Bindings::new(0x200b2c8c, 0x200a1a98, Display::new(0xc47565c, 0xc473780, 0xc472c9c, 0xc472d0c, 0xc47333c, 0xc472df8), 0xc38e394, 0xc0e9498, 0xc4d02e8),
    screen: Screen {
        dimmer: 0xc474658, auto_brightness: 0xc4747a0, brightness: 0xc4747cc,
        double_tap: 0xc4746dc, palm: 0xc474774, always_on: 0xc4749f8, wrist: 0xc474684,
    },
    vibration: (0x200ad70e, 0xc47b890), muted: (0x200a2cdc, 0xc522124),
    off_body: (0x200ad824, 0xc522300), notify: 0xc381ee0,
    toggles: (0xc4d6838, 0xc4ce04c, 0xc44abf8), slide: 0xc474728,
    dnd: Some((0x200a3a75, 0xc44e1f8)),
});

#[rustfmt::skip]
pub(in crate::guest) static O66_26: Bindings = bind(BandServices {
    base: Bindings::new(0x200b4aec, 0x200a33e8, Display::new(0xc4785f8, 0xc4764c0, 0xc4759dc, 0xc475a4c, 0xc47607c, 0xc475b38), 0xc3979c8, 0xc0eb344, 0xc4d2ea8),
    screen: Screen {
        dimmer: 0xc4769ec, auto_brightness: 0xc476b34, brightness: 0xc476b60,
        double_tap: 0xc476a70, palm: 0xc476b08, always_on: 0xc476d88, wrist: 0xc476a18,
    },
    vibration: (0x200af899, 0xc47bf94), muted: (0x200a48ad, 0xc5251b4),
    off_body: (0x200af6f0, 0xc525390), notify: 0xc38a880,
    toggles: (0xc4df21c, 0xc4d9a40, 0xc4586fc), slide: 0xc476abc,
    dnd: Some((0x200a67f5, 0xc450728)),
});

#[rustfmt::skip]
pub(in crate::guest) static O66_28: Bindings = bind(BandServices {
    base: Bindings::new(0x200b4b4c, 0x200a32f8, Display::new(0xc478508, 0xc4763d0, 0xc4758ec, 0xc47595c, 0xc475f8c, 0xc475a48), 0xc397a9c, 0xc0eb344, 0xc4d2d94),
    screen: Screen {
        dimmer: 0xc4768fc, auto_brightness: 0xc476a44, brightness: 0xc476a70,
        double_tap: 0xc476980, palm: 0xc476a18, always_on: 0xc476c98, wrist: 0xc476928,
    },
    vibration: (0x200afb20, 0xc47bea4), muted: (0x200a47b9, 0xc5250cc),
    off_body: (0x200af7b8, 0xc5252a8), notify: 0xc38b728,
    toggles: (0xc4df134, 0xc4d9958, 0xc4585a4), slide: 0xc4769cc,
    dnd: Some((0x200a5c3d, 0xc450638)),
});

#[rustfmt::skip]
pub(in crate::guest) static O66_33: Bindings = bind(BandServices {
    base: Bindings::new(0x200b40e8, 0x200a3330, Display::new(0xc478e68, 0xc476b0c, 0xc476028, 0xc476098, 0xc4766c8, 0xc476184), 0xc395d68, 0xc0eb344, 0xc4d3d3c),
    screen: Screen {
        dimmer: 0xc47725c, auto_brightness: 0xc4773a4, brightness: 0xc4773d0,
        double_tap: 0xc4772e0, palm: 0xc477378, always_on: 0xc4775f8, wrist: 0xc477288,
    },
    vibration: (0x200afa70, 0xc47ce28), muted: (0x200a4b70, 0xc52621c),
    off_body: (0x200af81c, 0xc5263f8), notify: 0xc386418,
    toggles: (0xc4e00dc, 0xc4da900, 0xc457984), slide: 0xc47732c,
    dnd: Some((0x200a67f5, 0xc4585ac)),
});

#[rustfmt::skip]
pub(in crate::guest) static O66_4_105_002: Bindings = bind(BandServices {
    base: Bindings::new(0x200b5edc, 0x200a49f4, Display::new(0xc4812f4, 0xc47fee8, 0xc47e004, 0xc47ff54, 0xc47fd54, 0xc480040), 0xc39af68, 0xc0eb344, 0xc4de3f0),
    screen: Screen {
        dimmer: 0xc47e4a4, auto_brightness: 0xc47e594, brightness: 0xc47e5c0,
        double_tap: 0xc47e4d0, palm: 0xc47e568, always_on: 0xc480880, wrist: 0xc480180,
    },
    vibration: (0x200b1534, 0xc4850e0), muted: (0x200a6870, 0xc52fff8),
    off_body: (0x200b1398, 0xc5301d4), notify: 0xc38bfb0,
    toggles: (0xc4e497c, 0xc4db5f8, 0xc455ec8), slide: 0xc47e51c,
    dnd: Some((0x200a7778, 0xc45b280)),
});

#[rustfmt::skip]
pub(in crate::guest) static O66GL_3_2_7: Bindings = bind(BandServices {
    base: Bindings::new(0x200ae850, 0x200a7220, Display::new(0xc4570ac, 0xc4552b8, 0xc4547d4, 0xc454844, 0xc454e74, 0xc454930), 0xc3733b8, 0xc0ea118, 0xc4baf6c),
    screen: Screen {
        dimmer: 0xc4560a8, auto_brightness: 0xc4561f0, brightness: 0xc45621c,
        double_tap: 0xc45612c, palm: 0xc4561c4, always_on: 0xc456448, wrist: 0xc4560d4,
    },
    vibration: (0x200a9615, 0xc45aa5c), muted: (0x2009f6c4, 0xc500c6c),
    off_body: (0x200a93b8, 0xc500e48), notify: 0xc36577c,
    toggles: (0xc4bb328, 0xc4b38f4, 0xc42d244), slide: 0xc456178,
    dnd: None, // No verified rule-manager state in this release.
});
