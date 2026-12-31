//! Watch S5 screen services. Only NuttX 12.7 uses the wide event descriptor.
use super::*;

struct Services {
    base: Bindings,
    republish: u32,
    screen: Screen,
    wrist_hours: u32,
    toggles: (u32, u32, u32),
    home_delay: u32,
    crown: (u32, u32),
    gesture: (u32, u32),
    slide: u32,
    gnss: (u32, u32),
    dnd: (u32, u32),
}

impl Services {
    const fn bind(self) -> Bindings {
        let (get, set, publish) = self.toggles;
        self.base
            .boot_session(0x9f8)
            .flags(WIDE_TOPIC | MANUAL_IF_UNSET)
            .timeout(TimeoutPolicy::Combined {
                republish: self.republish,
            })
            .screen(AdaptiveDimmer, self.screen)
            .cached_hours(Some(self.wrist_hours))
            .toggles(
                get,
                set,
                Some(publish),
                &[WatchfaceEdit, RedDot, WristSide, ControlLabels],
            )
            .single_tap_state()
            .home_delay(Some(self.home_delay))
            .with(CrownSide, Boolean, OptionSwitch(self.crown.0, self.crown.1))
            .with(
                QuickGesture,
                Boolean,
                Scalar(self.gesture.0, self.gesture.1),
            )
            .slide_up(self.slide)
            .with(GnssMode, Mode, Property(self.gnss.0, Some(self.gnss.1)))
            .with(ManualDnd, Switch, CachedByte(self.dnd.0, self.dnd.1))
    }
}

#[rustfmt::skip]
pub(in crate::guest) static P62_4_103_055: Bindings = Services {
    base: Bindings::new(0x1853d570, 0x1850d0e8, Display::new(0x10b1ad30, 0x10b1a4bc, 0x10b170d4, 0x10b1e8e8, 0x10b1a384, 0x10b1e9d0), 0x10bac72c, 0x10bdfa70, 0),
    republish: 0x10b187d4,
    screen: Screen {
        dimmer: 0x109a3eb0, auto_brightness: 0x10b19d94, brightness: 0x10b19dc0,
        double_tap: 0x10b19234, palm: 0x10b192d4, always_on: 0x10b1e6b8, wrist: 0x10b1eaac,
    },
    wrist_hours: 0x10cab138, toggles: (0x1085cce4, 0x1085cc2c, 0x10b2239c), home_delay: 0x10b18808,
    crown: (0x1851b085, 0x109a1558), gesture: (0x10b35a6c, 0x10b41d74), slide: 0x10b19284,
    gnss: (0x10861702, 0x1085ebf4), dnd: (0x1851b1dd, 0x10b22eb4),
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static P62_4_103_084: Bindings = Services {
    base: Bindings::new(0x1853e740, 0x1850e3c0, Display::new(0x10b21708, 0x10b20e94, 0x10b1daac, 0x10b252c0, 0x10b20d5c, 0x10b253a8), 0x10bb2f84, 0x10be5c3c, 0),
    republish: 0x10b1f1ac,
    screen: Screen {
        dimmer: 0x1099bcb0, auto_brightness: 0x10b2076c, brightness: 0x10b20798,
        double_tap: 0x10b1fc0c, palm: 0x10b1fcac, always_on: 0x10b25090, wrist: 0x10b25484,
    },
    wrist_hours: 0x10cb1120, toggles: (0x108553b8, 0x10855300, 0x10b28d6c), home_delay: 0x10b1f1e0,
    crown: (0x1851c781, 0x109a7c44), gesture: (0x10b3c284, 0x10b48610), slide: 0x10b1fc5c,
    gnss: (0x1085954a, 0x1085588c), dnd: (0x1851c8d5, 0x10b29848),
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static P62LTE_4_113_071: Bindings = Services {
    base: Bindings::new(0x185c7ad4, 0x185726f8, Display::new(0x10c01408, 0x10c00cd8, 0x10bfe1b0, 0x10c06f5c, 0x10c00ba0, 0x10c07044), 0x10c9ef4c, 0x10cc4020, 0),
    republish: 0x10bffd5c,
    screen: Screen {
        dimmer: 0x10a62f24, auto_brightness: 0x10bffd90, brightness: 0x10bffdbc,
        double_tap: 0x10c01234, palm: 0x10c012d4, always_on: 0x10c06d2c, wrist: 0x10c07120,
    },
    wrist_hours: 0x10d9bb14, toggles: (0x108f9744, 0x108f4500, 0x10c09750), home_delay: 0x10bffdf4,
    crown: (0x18597461, 0x10a6d81c), gesture: (0x10c09bf0, 0x10c12ce4), slide: 0x10c01284,
    gnss: (0x108fa142, 0x108f56e0), dnd: (0x18596275, 0x10bff9b0),
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static P62LTE_4_113_084: Bindings = Services {
    base: Bindings::new(0x185c8254, 0x18572e38, Display::new(0x10c021f8, 0x10c01ac8, 0x10bfefa0, 0x10c07d4c, 0x10c01990, 0x10c07e34), 0x10c9fd24, 0x10cc4e2c, 0),
    republish: 0x10c00b4c,
    screen: Screen {
        dimmer: 0x10a63ab8, auto_brightness: 0x10c00b80, brightness: 0x10c00bac,
        double_tap: 0x10c02024, palm: 0x10c020c4, always_on: 0x10c07b1c, wrist: 0x10c07f10,
    },
    wrist_hours: 0x10d9c8f4, toggles: (0x108f9ea4, 0x108f4c64, 0x10c0a540), home_delay: 0x10c00be4,
    crown: (0x18597c59, 0x10a6e3b8), gesture: (0x10c0a9e0, 0x10c13b18), slide: 0x10c02074,
    gnss: (0x108fa8a2, 0x108f5e44), dnd: (0x18596a6d, 0x10c007a0),
}.bind();

const fn early(base: Bindings, screen: Screen) -> Bindings {
    base.boot_session(0x8d0).screen(Dimmer5000, screen)
}

#[rustfmt::skip]
pub(in crate::guest) static P62_3_101_044: Bindings = early(
    Bindings::new(0x1882f178, 0x1882ddb0, Display::new(0x10de0354, 0x10de0474, 0x10ddef60, 0x10ddf600, 0x10ddf764, 0x10ddf6d4), 0x1057ab68, 0x105aaff0, 0),
    Screen {
        dimmer: 0x10ddf2f8, auto_brightness: 0x10ddeed4, brightness: 0x10ddef18,
        double_tap: 0x10ddee24, palm: 0x10ddee98, always_on: 0x10ddfad8, wrist: 0x10ddecf4,
    },
);

#[rustfmt::skip]
pub(in crate::guest) static P62_3_101_038: Bindings = early(
    Bindings::new(0x1882e6f8, 0x1882d330, Display::new(0x10dded34, 0x10ddee54, 0x10ddd940, 0x10dddfe0, 0x10dde144, 0x10dde0b4), 0x1057a108, 0x105aa590, 0),
    Screen {
        dimmer: 0x10dddcd8, auto_brightness: 0x10ddd8b4, brightness: 0x10ddd8f8,
        double_tap: 0x10ddd804, palm: 0x10ddd878, always_on: 0x10dde4b8, wrist: 0x10ddd6d4,
    },
);

#[cfg(velalab_device_lab)]
#[rustfmt::skip]
pub(in crate::guest) static P62G_3_222_007: Bindings = early(
    Bindings::new(0x18769f58, 0x18768bb0, Display::new(0x10b9c19c, 0x10b9c2bc, 0x10b9ada8, 0x10b9b448, 0x10b9b5ac, 0x10b9b51c), 0x10506fb0, 0x10537e2c, 0),
    Screen {
        dimmer: 0x10b9b140, auto_brightness: 0x10b9ad1c, brightness: 0x10b9ad60,
        double_tap: 0x10b9ac6c, palm: 0x10b9ace0, always_on: 0x10b9b920, wrist: 0x10b9ab3c,
    },
);

#[rustfmt::skip]
pub(in crate::guest) static P62LTE_3_111_044: Bindings = early(
    Bindings::new(0x18898a00, 0x18897590, Display::new(0x10e82a40, 0x10e82b60, 0x10e8164c, 0x10e81cec, 0x10e81e50, 0x10e81dc0), 0x105cbe88, 0x105fe6e4, 0),
    Screen {
        dimmer: 0x10e819e4, auto_brightness: 0x10e815c0, brightness: 0x10e81604,
        double_tap: 0x10e81510, palm: 0x10e81584, always_on: 0x10e821c4, wrist: 0x10e813e0,
    },
);

#[rustfmt::skip]
pub(in crate::guest) static P62LTE_3_111_038: Bindings = early(
    Bindings::new(0x18897ff8, 0x18896b88, Display::new(0x10e81460, 0x10e81580, 0x10e8006c, 0x10e8070c, 0x10e80870, 0x10e807e0), 0x105cb468, 0x105fdcc4, 0),
    Screen {
        dimmer: 0x10e80404, auto_brightness: 0x10e7ffe0, brightness: 0x10e80024,
        double_tap: 0x10e7ff30, palm: 0x10e7ffa4, always_on: 0x10e80be4, wrist: 0x10e7fe00,
    },
);

#[rustfmt::skip]
pub(in crate::guest) static P62LTE_3_112_036: Bindings = early(
    Bindings::new(0x1861ba10, 0x1861add0, Display::new(0x10c3d6f8, 0x10c3e7a8, 0x10c35194, 0x10c3ec00, 0x10c3e668, 0x10c3ee70), 0x10559884, 0x105811e4, 0),
    Screen {
        dimmer: 0x10c3af6c, auto_brightness: 0x10c3aff0, brightness: 0x10c3b01c,
        double_tap: 0x10c3ef9c, palm: 0x10c3efec, always_on: 0x10c3b1e4, wrist: 0x10c3af98,
    },
);

#[rustfmt::skip]
pub(in crate::guest) static P62LTE_3_112_035: Bindings = early(
    Bindings::new(0x1861c008, 0x1861b3c8, Display::new(0x10c3eb80, 0x10c3fc30, 0x10c3661c, 0x10c40088, 0x10c3faf0, 0x10c402f8), 0x10559d94, 0x10581950, 0),
    Screen {
        dimmer: 0x10c3c3f4, auto_brightness: 0x10c3c478, brightness: 0x10c3c4a4,
        double_tap: 0x10c40424, palm: 0x10c40474, always_on: 0x10c3c66c, wrist: 0x10c3c420,
    },
);

#[rustfmt::skip]
pub(in crate::guest) static P62_3_102_036: Bindings = early(
    Bindings::new(0x18843050, 0x18841b08, Display::new(0x10e15f24, 0x10e16044, 0x10e14b30, 0x10e151d0, 0x10e15334, 0x10e152a4), 0x1059098c, 0x105c1d64, 0),
    Screen {
        dimmer: 0x10e14ec8, auto_brightness: 0x10e14aa4, brightness: 0x10e14ae8,
        double_tap: 0x10e149f4, palm: 0x10e14a68, always_on: 0x10e156a8, wrist: 0x10e148c4,
    },
);

#[rustfmt::skip]
pub(in crate::guest) static P62_3_102_035: Bindings = early(
    Bindings::new(0x18843658, 0x18842110, Display::new(0x10e174a4, 0x10e175c4, 0x10e160b0, 0x10e16750, 0x10e168b4, 0x10e16824), 0x10590e88, 0x105c2ef8, 0),
    Screen {
        dimmer: 0x10e16448, auto_brightness: 0x10e16024, brightness: 0x10e16068,
        double_tap: 0x10e15f74, palm: 0x10e15fe8, always_on: 0x10e16c28, wrist: 0x10e15e44,
    },
);
