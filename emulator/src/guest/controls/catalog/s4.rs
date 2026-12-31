//! Native Watch S4 services. Some releases expose just two notification
//! indices. Their index 1 controls the phone lock setting, not wrist drop.
use super::*;

enum Dnd {
    Manual(u32, u32),
    Scheduled {
        state: u32,
        disable: u32,
        enable_all_day: u32,
        hours: u32,
        schedule: u32,
    },
}

struct Services {
    base: Bindings,
    screen: Screen,
    all_day: u32,
    vibration: (u32, u32),
    muted: (u32, u32),
    off_body: (u32, u32),
    notify: u32,
    wrist_drop: bool,
    toggles: (u32, u32, u32),
    sunlight: u32,
    gesture: (u32, u32),
    gnss: (u32, u32),
    dnd: Dnd,
}

impl Services {
    const fn bind(self) -> Bindings {
        let (get, set, publish) = self.toggles;
        let mut bindings = self
            .base
            .boot_session(0x8c0)
            .screen(Dimmer5000, self.screen)
            .cached_hours(Some(self.all_day))
            .with(
                VibrationMode,
                Switch,
                CachedByte(self.vibration.0, self.vibration.1),
            )
            .with(
                VibrationDisabled,
                Boolean,
                CachedByte(self.muted.0, self.muted.1),
            )
            .with(
                OffBody,
                Switch,
                CachedByte(self.off_body.0, self.off_body.1),
            )
            .notifications(self.notify, if self.wrist_drop { 2 } else { 1 })
            .toggles(get, set, Some(publish), &[WatchfaceEdit])
            .with(Sunlight, Boolean, Toggle(self.sunlight, None))
            .with(
                QuickGesture,
                Boolean,
                Scalar(self.gesture.0, self.gesture.1),
            )
            .with(GnssMode, Mode, Property(self.gnss.0, Some(self.gnss.1)));
        if self.wrist_drop {
            bindings = bindings.with(NotifyWristDrop, Boolean, Indexed(self.notify, 1));
        }
        match self.dnd {
            Dnd::Manual(state, set) => bindings.with(ManualDnd, Switch, CachedByte(state, set)),
            Dnd::Scheduled {
                state,
                disable,
                enable_all_day,
                hours,
                schedule,
            } => bindings.quiet(state, disable, Some(enable_all_day), hours, Some(schedule)),
        }
    }
}

#[rustfmt::skip]
pub(in crate::guest) static O62_47: Bindings = Services {
    base: Bindings::new(0x3c2fe184, 0x3c2ea8e8, Display::new(0x2c640984, 0x2c63eb90, 0x2c63d6ec, 0x2c63e1e8, 0x2c63e53c, 0x2c63e2d4), 0x2c55ae84, 0x2c1f2264, 0x2c69bf14),
    screen: Screen {
        dimmer: 0x2c63f65c, auto_brightness: 0x2c63f75c, brightness: 0x2c63f788,
        double_tap: 0x2c63f6e0, palm: 0x2c63f730, always_on: 0x2c63fa30, wrist: 0x2c63f688,
    },
    all_day: 0x2c63f94c, vibration: (0x3c20cae8, 0x2c647da0), muted: (0x3c2d6cec, 0x2c6fde7c),
    off_body: (0x3c2ec50c, 0x2c6fe2f0), notify: 0x2c53ea78, wrist_drop: false,
    toggles: (0x2c69c900, 0x2c698cd4, 0x2c61d0f8), sunlight: 0,
    gesture: (0x2c53e578, 0x2c53e4ac), gnss: (0x2c69c998, 0x2c69e600),
    dnd: Dnd::Scheduled {
        state: 0x3c2fd9c1, disable: 0x2c6cb958, enable_all_day: 0x2c61caa4,
        hours: 0x3c213f50, schedule: 0x2c6fea30,
    },
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static O62_79: Bindings = Services {
    base: Bindings::new(0x3c2feed0, 0x3c2eb100, Display::new(0x2c643f94, 0x2c643850, 0x2c6423ac, 0x2c642ea8, 0x2c6431fc, 0x2c642f94), 0x2c55d878, 0x2c1f22e4, 0x2c6a108c),
    screen: Screen {
        dimmer: 0x2c644f0c, auto_brightness: 0x2c64500c, brightness: 0x2c645038,
        double_tap: 0x2c644f90, palm: 0x2c644fe0, always_on: 0x2c6452b8, wrist: 0x2c644f38,
    },
    all_day: 0x2c6451d4, vibration: (0x3c20cbc0, 0x2c64bf1c), muted: (0x3c2d7522, 0x2c703094),
    off_body: (0x3c2ed114, 0x2c703570), notify: 0x2c541444, wrist_drop: true,
    toggles: (0x2c6a1a78, 0x2c69de4c, 0x2c622414), sunlight: 0,
    gesture: (0x2c540ee8, 0x2c540e1c), gnss: (0x2c6a1b10, 0x2c6a3778), dnd: Dnd::Manual(0x3c2eaf05, 0x2c6217d4),
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static O62LTE_47: Bindings = Services {
    base: Bindings::new(0x3c310ef4, 0x3c2fd9e0, Display::new(0x2c6c1608, 0x2c6bf864, 0x2c6bdbbc, 0x2c6be6b8, 0x2c6bf1dc, 0x2c6be7a4), 0x2c5b4eac, 0x2c1fac58, 0x2c7a7b64),
    screen: Screen {
        dimmer: 0x2c6c0bfc, auto_brightness: 0x2c6c0cfc, brightness: 0x2c6c0d28,
        double_tap: 0x2c6c0c80, palm: 0x2c6c0cd0, always_on: 0x2c6c0fd0, wrist: 0x2c6c0c28,
    },
    all_day: 0x2c6c0eec, vibration: (0x3c20e4bc, 0x2c6ca3ac), muted: (0x3c2e9472, 0x2c823748),
    off_body: (0x3c2ff20c, 0x2c823e38), notify: 0x2c597d2c, wrist_drop: false,
    toggles: (0x2c7ab6a8, 0x2c7a4328, 0x2c67f89c), sunlight: 0,
    gesture: (0x2c59759c, 0x2c5974d0), gnss: (0x2c7ab740, 0x2c7a80c4),
    dnd: Dnd::Scheduled {
        state: 0x3c3107c1, disable: 0x2c7eadd0, enable_all_day: 0x2c686984,
        hours: 0x3c215740, schedule: 0x2c824e58,
    },
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static O62LTE_79: Bindings = Services {
    base: Bindings::new(0x3c31177c, 0x3c2fd288, Display::new(0x2c6c6808, 0x2c6c4a88, 0x2c6c2de0, 0x2c6c38dc, 0x2c6c4400, 0x2c6c39c8), 0x2c5b75c4, 0x2c1fadbc, 0x2c7acd28),
    screen: Screen {
        dimmer: 0x2c6c5e24, auto_brightness: 0x2c6c5f24, brightness: 0x2c6c5f50,
        double_tap: 0x2c6c5ea8, palm: 0x2c6c5ef8, always_on: 0x2c6c61d0, wrist: 0x2c6c5e50,
    },
    all_day: 0x2c6c60ec, vibration: (0x3c20e559, 0x2c6cf568), muted: (0x3c2e9552, 0x2c828848),
    off_body: (0x3c2ffd70, 0x2c828fa0), notify: 0x2c5978b8, wrist_drop: true,
    toggles: (0x2c7b086c, 0x2c7a94e8, 0x2c6855d4), sunlight: 0,
    gesture: (0x2c597360, 0x2c597294), gnss: (0x2c7b0904, 0x2c7ad288), dnd: Dnd::Manual(0x3c2fd03d, 0x2c684ec4),
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static O63_006: Bindings = Services {
    base: Bindings::new(0x3c2fd090, 0x3c2e9fb8, Display::new(0x2c635654, 0x2c63385c, 0x2c6323ac, 0x2c632eb4, 0x2c633208, 0x2c632fa0), 0x2c5476dc, 0x2c1f0d08, 0x2c690588),
    screen: Screen {
        dimmer: 0x2c63432c, auto_brightness: 0x2c63442c, brightness: 0x2c634458,
        double_tap: 0x2c6343b0, palm: 0x2c634400, always_on: 0x2c634700, wrist: 0x2c634358,
    },
    all_day: 0x2c63461c, vibration: (0x3c20cf4c, 0x2c63c3c4), muted: (0x3c2d5fec, 0x2c6e86b4),
    off_body: (0x3c2ebc28, 0x2c6e8b34), notify: 0x2c52eaa8, wrist_drop: false,
    toggles: (0x2c691250, 0x2c68f48c, 0x2c6113b0), sunlight: 1,
    gesture: (0x2c52e5f0, 0x2c52e520), gnss: (0x2c6912e8, 0x2c690834),
    dnd: Dnd::Scheduled {
        state: 0x3c2fcbbd, disable: 0x2c6bda30, enable_all_day: 0x2c611034,
        hours: 0x3c213a10, schedule: 0x2c6e9274,
    },
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static O63_032: Bindings = Services {
    base: Bindings::new(0x3c2fdc10, 0x3c2ea168, Display::new(0x2c63fb84, 0x2c63ddc0, 0x2c63c910, 0x2c63d418, 0x2c63d76c, 0x2c63d504), 0x2c54f480, 0x2c1f0e48, 0x2c69a914),
    screen: Screen {
        dimmer: 0x2c63e88c, auto_brightness: 0x2c63e98c, brightness: 0x2c63e9b8,
        double_tap: 0x2c63e910, palm: 0x2c63e960, always_on: 0x2c63ec38, wrist: 0x2c63e8b8,
    },
    all_day: 0x2c63eb54, vibration: (0x3c20d0c0, 0x2c646b7c), muted: (0x3c2d6a14, 0x2c6f2cf8),
    off_body: (0x3c2ecb18, 0x2c6f31bc), notify: 0x2c534264, wrist_drop: false,
    toggles: (0x2c69b5dc, 0x2c699aa4, 0x2c61bb14), sunlight: 1,
    gesture: (0x2c533dac, 0x2c533cdc), gnss: (0x2c69b674, 0x2c69abc0), dnd: Dnd::Manual(0x3c2e9f2d, 0x2c61aef4),
}.bind();

#[test]
fn s4_notification_indices_and_quiet_controls_follow_the_service() {
    use crate::guest::preferences::Method;
    for (service, wrist_drop, manual) in [
        (&O62_47, false, false),
        (&O62_79, true, true),
        (&O62LTE_47, false, false),
        (&O62LTE_79, true, true),
        (&O63_006, false, false),
        (&O63_032, false, true),
    ] {
        let get = |key: Key| service.accessors[key as usize].method;
        assert!(matches!(get(NotifyLockedPhone), Indexed(_, i) if i == 1 + u32::from(wrist_drop)));
        assert_eq!(matches!(get(NotifyWristDrop), Indexed(_, 1)), wrist_drop);
        assert_eq!(get(ManualDnd).writable(), manual);
        assert_eq!(get(QuietEnabled).writable(), !manual);
        assert_eq!(get(QuietHours).writable(), !manual);
        assert_eq!(service.enable_all_day.is_some(), !manual);
        assert!(matches!(
            get(QuietAllDay),
            ReadByte(_) | Method::Unsupported
        ));
    }
}

#[cfg(velalab_device_lab)]
#[rustfmt::skip]
pub(in crate::guest) static O63W_76: Bindings = Services {
    base: Bindings::new(0x3c2c9990, 0x3c2c3aa0, Display::new(0x2c5b13d4, 0x2c5b1530, 0x2c5aff74, 0x2c5b09e8, 0x2c5b0d3c, 0x2c5b0ad4), 0x2c4eae28, 0x2c1ed654, 0x2c5db458),
    screen: Screen {
        dimmer: 0x2c5b22a4, auto_brightness: 0x2c5b23a4, brightness: 0x2c5b23d0,
        double_tap: 0x2c5b2328, palm: 0x2c5b2378, always_on: 0x2c5b2678, wrist: 0x2c5b22d0,
    },
    all_day: 0x2c5b2594, vibration: (0x3c20deb0, 0x2c5b8a0c), muted: (0x3c2c5c68, 0x2c615d58),
    off_body: (0x3c2c57dc, 0x2c6161d8), notify: 0x2c4d67b8, wrist_drop: false,
    toggles: (0x2c5dbd28, 0x2c5d72a8, 0x2c588bbc), sunlight: 1,
    gesture: (0x2c4d5b60, 0x2c4d5ab0), gnss: (0x2c5dbdc0, 0x2c5dc1b8),
    dnd: Dnd::Scheduled {
        state: 0x3c2c91a1, disable: 0x2c5f2ffc, enable_all_day: 0x2c58e0ac,
        hours: 0x3c213778, schedule: 0x2c616abc,
    },
}.bind();
