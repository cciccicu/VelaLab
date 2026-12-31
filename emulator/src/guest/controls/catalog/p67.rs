//! Native screen and notification services, shared by the verified releases.
use super::*;

struct Services {
    base: Bindings,
    screen: Screen,
    toggles: (u32, u32, u32),
    slide: u32,
    dnd: (u32, u32),
    aod_hours: (u32, u32),
    wrist_hours: (u32, u32),
    preset: (u32, u32),
    gesture: (u32, u32),
    gnss: (u32, u32),
}

impl Services {
    const fn bind(self) -> Bindings {
        let (get, set, publish) = self.toggles;
        self.base
            .boot_session(0xab0)
            .screen(Dimmer5000, self.screen)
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
            .dial_preset(self.preset.0, self.preset.1, None)
            .toggles(get, set, Some(publish), &[WatchfaceEdit])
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
pub(in crate::guest) static P67_021: Bindings = Services {
    base: Bindings::new(0x2013c5c8, 0x2013b0c8, Display::new(0xca5861c, 0xca58670, 0xca57e34, 0xca57f4c, 0xca58144, 0xca57eac), 0xc1b7d34, 0xc1ee7f0, 0xc3bb330),
    screen: Screen {
        dimmer: 0xca57668, auto_brightness: 0xca57d50, brightness: 0xca57dc4,
        double_tap: 0xca57a2c, palm: 0xca57cec, always_on: 0xca576d4, wrist: 0xca57874,
    },
    aod_hours: (0xca57834, 0xca577a4), wrist_hours: (0xca579ec, 0xca57954),
    preset: (0xc3bbee8, 0xc3bbe44), toggles: (0xc3bbb78, 0xc3bbb28, 0xca26c04),
    gesture: (0xc49adf8, 0xc49ac88), slide: 0xca57b8c, gnss: (0xc3bbcc4, 0xc3bbc64),
    dnd: (0x2013c29d, 0xca857c0),
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static P67_028: Bindings = Services {
    base: Bindings::new(0x2013c5c8, 0x2013b0c8, Display::new(0xca5aa44, 0xca5aa98, 0xca5a25c, 0xca5a374, 0xca5a56c, 0xca5a2d4), 0xc1b7db4, 0xc1ee870, 0xc3bb3b8),
    screen: Screen {
        dimmer: 0xca59a90, auto_brightness: 0xca5a178, brightness: 0xca5a1ec,
        double_tap: 0xca59e54, palm: 0xca5a114, always_on: 0xca59afc, wrist: 0xca59c9c,
    },
    aod_hours: (0xca59c5c, 0xca59bcc), wrist_hours: (0xca59e14, 0xca59d7c),
    preset: (0xc3bbf70, 0xc3bbecc), toggles: (0xc3bbc00, 0xc3bbbb0, 0xca28e4c),
    gesture: (0xc49c1c8, 0xc49c058), slide: 0xca59fb4, gnss: (0xc3bbd4c, 0xc3bbcec),
    dnd: (0x2013c29d, 0xca87c00),
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static P67_036: Bindings = Services {
    base: Bindings::new(0x2013c5b8, 0x2013b0b8, Display::new(0xca5a984, 0xca5a9d8, 0xca5a19c, 0xca5a2b4, 0xca5a4ac, 0xca5a214), 0xc1b7db4, 0xc1ee870, 0xc3bb478),
    screen: Screen {
        dimmer: 0xca599d0, auto_brightness: 0xca5a0b8, brightness: 0xca5a12c,
        double_tap: 0xca59d94, palm: 0xca5a054, always_on: 0xca59a3c, wrist: 0xca59bdc,
    },
    aod_hours: (0xca59b9c, 0xca59b0c), wrist_hours: (0xca59d54, 0xca59cbc),
    preset: (0xc3bc030, 0xc3bbf8c), toggles: (0xc3bbcc0, 0xc3bbc70, 0xca28d8c),
    gesture: (0xc49c388, 0xc49c218), slide: 0xca59ef4, gnss: (0xc3bbe0c, 0xc3bbdac),
    dnd: (0x2013c28d, 0xca87b40),
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static P67_043: Bindings = Services {
    base: Bindings::new(0x20140a50, 0x2013f368, Display::new(0xca7323c, 0xca73290, 0xca72a54, 0xca72b6c, 0xca72d64, 0xca72acc), 0xc1c7084, 0xc204230, 0xc3da64c),
    screen: Screen {
        dimmer: 0xca72288, auto_brightness: 0xca72970, brightness: 0xca729e4,
        double_tap: 0xca7264c, palm: 0xca7290c, always_on: 0xca722f4, wrist: 0xca72494,
    },
    aod_hours: (0xca72454, 0xca723c4), wrist_hours: (0xca7260c, 0xca72574),
    preset: (0xc3db204, 0xc3db160), toggles: (0xc3dae94, 0xc3dae44, 0xca41584),
    gesture: (0xc4bd070, 0xc4bcf00), slide: 0xca727ac, gnss: (0xc3dafe0, 0xc3daf80),
    dnd: (0x2014053d, 0xcaa040c),
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static P67_4_103_053: Bindings = AdaptiveScreen {
    base: Bindings::new(0x20118214, 0x20117810, Display::new(0xc8da45c, 0xc8d81b8, 0xc8d95a0, 0xc8d9b98, 0xc8d9db4, 0xc8d961c), 0xca1d280, 0xca655f0, 0),
    screen: Screen {
        dimmer: 0xc8d8bb0, auto_brightness: 0xc8d9454, brightness: 0xc8d94d0,
        double_tap: 0xc8d9024, palm: 0xc8d93bc, always_on: 0xc8d8c24, wrist: 0xc8d8e68,
    },
    manual_default: true,
    automatic: 0xc8d8b50, slide: 0xc8d91f0, aod_hours: 0xc8d8cfc, wrist_hours: 0xc8d8f48,
}.bind(0x9c0);

#[rustfmt::skip]
pub(in crate::guest) static P67_4_103_060: Bindings = AdaptiveScreen {
    base: Bindings::new(0x20118264, 0x20117860, Display::new(0xc8dd7c4, 0xc8db910, 0xc8dcaf8, 0xc8dcf00, 0xc8dd11c, 0xc8dcb74), 0xca20a18, 0xca68d88, 0),
    screen: Screen {
        dimmer: 0xc8dc108, auto_brightness: 0xc8dc9ac, brightness: 0xc8dca28,
        double_tap: 0xc8dc57c, palm: 0xc8dc914, always_on: 0xc8dc17c, wrist: 0xc8dc3c0,
    },
    manual_default: true,
    automatic: 0xc8dc0a8, slide: 0xc8dc748, aod_hours: 0xc8dc254, wrist_hours: 0xc8dc4a0,
}.bind(0x9c0);

#[cfg(velalab_device_lab)]
#[rustfmt::skip]
pub(in crate::guest) static P67GL_3_201_026: Bindings = Services {
    base: Bindings::new(0x20100b30, 0x200ff900, Display::new(0xc7b4aac, 0xc7b4b00, 0xc7b42c4, 0xc7b43dc, 0xc7b45d4, 0xc7b433c), 0xc195d50, 0xc1cae40, 0xc36eaf8),
    screen: Screen {
        dimmer: 0xc7b3af8, auto_brightness: 0xc7b41e0, brightness: 0xc7b4254,
        double_tap: 0xc7b3ebc, palm: 0xc7b417c, always_on: 0xc7b3b64, wrist: 0xc7b3d04,
    },
    aod_hours: (0xc7b3cc4, 0xc7b3c34), wrist_hours: (0xc7b3e7c, 0xc7b3de4),
    preset: (0xc36f6b0, 0xc36f60c), toggles: (0xc36f340, 0xc36f2f0, 0xc782fac),
    gesture: (0xc447f98, 0xc447e28), slide: 0xc7b401c, gnss: (0xc36f48c, 0xc36f42c),
    dnd: (0x20100805, 0xc7e1734),
}.bind();

#[cfg(velalab_device_lab)]
#[rustfmt::skip]
pub(in crate::guest) static P67GLN_3_201_016: Bindings = Services {
    base: Bindings::new(0x200fed08, 0x200fdad8, Display::new(0xc7a9ffc, 0xc7aa050, 0xc7a9814, 0xc7a992c, 0xc7a9b24, 0xc7a988c), 0xc195ca0, 0xc1cad58, 0xc36eab0),
    screen: Screen {
        dimmer: 0xc7a9048, auto_brightness: 0xc7a9730, brightness: 0xc7a97a4,
        double_tap: 0xc7a940c, palm: 0xc7a96cc, always_on: 0xc7a90b4, wrist: 0xc7a9254,
    },
    aod_hours: (0xc7a9214, 0xc7a9184), wrist_hours: (0xc7a93cc, 0xc7a9334),
    preset: (0xc36f668, 0xc36f5c4), toggles: (0xc36f2f8, 0xc36f2a8, 0xc7785cc),
    gesture: (0xc447298, 0xc447128), slide: 0xc7a956c, gnss: (0xc36f444, 0xc36f3e4),
    dnd: (0x200fe9dd, 0xc7d6cb0),
}.bind();
