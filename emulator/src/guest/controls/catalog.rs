//! Each row is attached to one verified AP by profile/catalog.rs. Even
//! instruction addresses, unmodified data addresses. No runtime scanning.
use super::super::{
    controls::{Bindings, TimeoutPolicy},
    preferences::{
        COMMIT_NO_REPLY,
        Domain::{self, *},
        Key::{self, *},
        Method::{
            CachedByte, CachedWindow, CachedWord, DialPreset, Indexed, Named, OptionSwitch,
            PackedWindow, Property, ReadByte, ReadWord, Scalar, SplitSwitch, SwitchCache, Toggle,
            Window as Times,
        },
        WIDE_TOPIC,
    },
};

/// Inlined getters in these builds are simple loads from the screen service.
/// The accessors read those fields only from its own event loop. All writes
/// go through the same setters as the firmware's native settings application.
struct Screen {
    dimmer: u32,
    auto_brightness: u32,
    brightness: u32,
    double_tap: u32,
    palm: u32,
    always_on: u32,
    wrist: u32,
}

impl Bindings {
    // The table of notification identifiers is local to the service.
    // Some APs insert wrist drop before the phone-lock condition.
    const fn notifications(self, api: u32, lock_id: u32) -> Self {
        self.with(NotifyScreen, Boolean, Indexed(api, 0)).with(
            NotifyLockedPhone,
            Boolean,
            Indexed(api, lock_id),
        )
    }

    const fn named_switches(self, get: u32, set: u32) -> Self {
        let access = Named(get, set);
        self.with(NotifyScreen, Boolean, access)
            .with(NotifyLockedPhone, Boolean, access)
            .with(NotifyOnlyWorn, Boolean, access)
            .with(SyncDnd, Boolean, access)
    }

    const fn cached_hours(self, wrist_set: Option<u32>) -> Self {
        let base = self.screen_loop;
        self.with(AlwaysOnHours, Window, CachedWindow(base + 8, None))
            .with(WristHours, Window, CachedWindow(base + 0x64, wrist_set))
    }

    // Older services keep the active and all-day bits in adjacent
    // bytes. Some expose only a distinct "all day" action to enable DND.
    const fn quiet(
        mut self,
        state: u32,
        set: u32,
        enable_all_day: Option<u32>,
        hours: u32,
        schedule: Option<u32>,
    ) -> Self {
        self.enable_all_day = enable_all_day;
        let switch = if enable_all_day.is_some() {
            SplitSwitch(state, set)
        } else {
            CachedByte(state, set)
        };
        self.with(QuietEnabled, Boolean, switch)
            .with(QuietAllDay, Boolean, ReadByte(state - 1))
            .with(QuietHours, CompactWindow, PackedWindow(hours, schedule))
    }

    // Only direct settings-page writes. Never use this for a key with
    // a separate service cache or a policy-setting entry point.
    const fn toggles(mut self, get: u32, set: u32, publish: Option<u32>, keys: &[Key]) -> Self {
        self.publish = publish;
        self.get_bool = Some(get);
        self.set_bool = Some(set);
        let mut i = 0;
        while i < keys.len() {
            let default = match keys[i] {
                WatchfaceEdit | WristSide | RedDot => 1,
                _ => 0,
            };
            self = self.with(keys[i], Boolean, Toggle(default, None));
            i += 1;
        }
        self
    }

    const fn dial_preset(mut self, get: u32, set: u32, screen: Option<u32>) -> Self {
        self.set_home_delay = screen;
        self.with(ReturnHome, DialDelay, DialPreset(get, set))
    }

    const fn home_delay(self, set: Option<u32>) -> Self {
        let source = self.screen_loop + 0xdc;
        let method = match set {
            Some(set) => CachedWord(source, set),
            None => ReadWord(source),
        };
        self.with(ReturnHome, HomeDelay, method)
    }

    const fn single_tap_state(self) -> Self {
        self.with(SingleTap, Switch, ReadByte(self.screen_loop + 0xd3))
    }

    // Available when the original touch service retains a separate
    // slide-up wake setter. It also handles changes of touch policy.
    const fn slide_up(self, set: u32) -> Self {
        self.with(SlideUp, Switch, CachedByte(self.screen_loop + 0xd1, set))
    }

    const fn screen(self, domain: Domain, set: Screen) -> Self {
        let base = self.screen_loop;
        let dimmer = match self.timeout {
            TimeoutPolicy::Combined { .. } => super::Method::Timeout(base + 0xd4, set.dimmer),
            _ => CachedWord(base + 0xd4, set.dimmer),
        };
        self.with(ScreenTimeout, domain, dimmer)
            .with(
                AutoBrightness,
                Switch,
                CachedByte(base + 0xc1, set.auto_brightness),
            )
            .with(
                Brightness,
                Brightness31,
                CachedWord(base + 0xc4, set.brightness),
            )
            .with(DoubleTap, Switch, CachedByte(base + 0xd0, set.double_tap))
            .with(Palm, Switch, CachedByte(base + 0xd2, set.palm))
            .with(AlwaysOn, Mode, CachedByte(base + 4, set.always_on))
            .with(WristTilt, Mode, CachedByte(base + 0x60, set.wrist))
    }
}

pub(in crate::guest) static N62: Bindings =
    Bindings::new(0x3c2ce250, 0x3c2bf5a8, 0x2c5fff80, 0x2c32b444, 0x2c74243c)
        .boot_session(0x8c0)
        .screen(
            Dimmer5000,
            Screen {
                dimmer: 0x2c6c724c,
                auto_brightness: 0x2c6c734c,
                brightness: 0x2c6c7378,
                double_tap: 0x2c6c72d0,
                palm: 0x2c6c7320,
                always_on: 0x2c6c75a8,
                wrist: 0x2c6c7278,
            },
        )
        .cached_hours(None)
        .with(VibrationMode, Switch, CachedByte(0x3c2093c8, 0x2c6cdab4))
        .with(
            VibrationDisabled,
            Boolean,
            CachedByte(0x3c2c136c, 0x2c7846c8),
        )
        .with(OffBody, Switch, CachedByte(0x3c2c0c7c, 0x2c784b48))
        .notifications(0x2c5eb84c, 1)
        .toggles(0x2c7425a4, 0x2c73f17c, Some(0x2c69f10c), &[WatchfaceEdit])
        .with(QuickGesture, Boolean, Scalar(0x2c5eb20c, 0x2c5eb16c))
        .with(GnssMode, Mode, Property(0x2c7427e0, Some(0x2c7433e8)))
        .quiet(
            0x3c2cda51,
            0x2c75e2cc,
            Some(0x2c6a3ad8),
            0x3c20f4d0,
            Some(0x2c78524c),
        );

pub(in crate::guest) static N62CAR: Bindings =
    Bindings::new(0x3c2e0248, 0x3c2d14b0, 0x2c627910, 0x2c333e58, 0x2c7d8694)
        .boot_session(0x8c0)
        .screen(
            Dimmer5000,
            Screen {
                dimmer: 0x2c7122dc,
                auto_brightness: 0x2c7123dc,
                brightness: 0x2c712408,
                double_tap: 0x2c712360,
                palm: 0x2c7123b0,
                always_on: 0x2c712638,
                wrist: 0x2c712308,
            },
        )
        .cached_hours(None)
        .with(VibrationMode, Switch, CachedByte(0x3c20a7a9, 0x2c718dc0))
        .with(
            VibrationDisabled,
            Boolean,
            CachedByte(0x3c2d2e1c, 0x2c82dccc),
        )
        .with(OffBody, Switch, CachedByte(0x3c2d2b18, 0x2c82e444))
        .notifications(0x2c61007c, 1)
        .toggles(0x2c7d87fc, 0x2c7d4178, Some(0x2c6d63f4), &[WatchfaceEdit])
        .with(QuickGesture, Boolean, Scalar(0x2c60f40c, 0x2c60f36c))
        .with(GnssMode, Mode, Property(0x2c7d8a38, Some(0x2c7d85dc)))
        .quiet(
            0x3c2df811,
            0x2c800814,
            Some(0x2c6d5d94),
            0x3c210c08,
            Some(0x2c82f29c),
        );

pub(in crate::guest) static N62CG: Bindings =
    Bindings::new(0x3c2dfe30, 0x3c2d11c0, 0x2c6260a4, 0x2c333e78, 0x2c7d84ec)
        .boot_session(0x8c0)
        .screen(
            Dimmer5000,
            Screen {
                dimmer: 0x2c712134,
                auto_brightness: 0x2c712234,
                brightness: 0x2c712260,
                double_tap: 0x2c7121b8,
                palm: 0x2c712208,
                always_on: 0x2c712490,
                wrist: 0x2c712160,
            },
        )
        .cached_hours(None)
        .with(VibrationMode, Switch, CachedByte(0x3c20aaa4, 0x2c718c18))
        .with(
            VibrationDisabled,
            Boolean,
            CachedByte(0x3c2d318c, 0x2c82d834),
        )
        .with(OffBody, Switch, CachedByte(0x3c2d2a1c, 0x2c82dfac))
        .notifications(0x2c60d55c, 1)
        .toggles(0x2c7d8654, 0x2c7d3fd0, Some(0x2c6d5bf8), &[WatchfaceEdit])
        .with(QuickGesture, Boolean, Scalar(0x2c60c8ec, 0x2c60c84c))
        .with(GnssMode, Mode, Property(0x2c7d8890, Some(0x2c7d8434)))
        .quiet(
            0x3c2df759,
            0x2c8005ec,
            Some(0x2c6d5598),
            0x3c210ae0,
            Some(0x2c82ee04),
        );

pub(in crate::guest) static N62LTE: Bindings =
    Bindings::new(0x3c2e0248, 0x3c2d14b0, 0x2c627908, 0x2c333e78, 0x2c7d8734)
        .boot_session(0x8c0)
        .screen(
            Dimmer5000,
            Screen {
                dimmer: 0x2c7123a4,
                auto_brightness: 0x2c7124a4,
                brightness: 0x2c7124d0,
                double_tap: 0x2c712428,
                palm: 0x2c712478,
                always_on: 0x2c712700,
                wrist: 0x2c7123d0,
            },
        )
        .cached_hours(None)
        .with(VibrationMode, Switch, CachedByte(0x3c20a7b1, 0x2c718e88))
        .with(
            VibrationDisabled,
            Boolean,
            CachedByte(0x3c2d2e1c, 0x2c82de10),
        )
        .with(OffBody, Switch, CachedByte(0x3c2d2b18, 0x2c82e588))
        .notifications(0x2c610074, 1)
        .toggles(0x2c7d889c, 0x2c7d4218, Some(0x2c6d5f38), &[WatchfaceEdit])
        .with(QuickGesture, Boolean, Scalar(0x2c60f404, 0x2c60f364))
        .with(GnssMode, Mode, Property(0x2c7d8ad8, Some(0x2c7d867c)))
        .quiet(
            0x3c2df811,
            0x2c80084c,
            Some(0x2c6d58d8),
            0x3c210c10,
            Some(0x2c82f3e0),
        );

pub(in crate::guest) static N62S: Bindings =
    Bindings::new(0x3c3e4ad8, 0x3c3d3bd0, 0x2c6af914, 0x2c33b138, 0x2c8679fc)
        .boot_session(0x8c0)
        .screen(
            Dimmer5000,
            Screen {
                dimmer: 0x2c7a80d0,
                auto_brightness: 0x2c7a81d0,
                brightness: 0x2c7a81fc,
                double_tap: 0x2c7a8154,
                palm: 0x2c7a81a4,
                always_on: 0x2c7a8404,
                wrist: 0x2c7a80fc,
            },
        )
        .cached_hours(None)
        .with(VibrationMode, Switch, CachedByte(0x3c20cbe1, 0x2c7b3634))
        .with(
            VibrationDisabled,
            Boolean,
            CachedByte(0x3c3bfe38, 0x2c8c4954),
        )
        .with(OffBody, Switch, CachedByte(0x3c3d1cb0, 0x2c8c5110))
        .notifications(0x2c69507c, 1)
        .toggles(0x2c867b64, 0x2c863184, Some(0x2c761438), &[WatchfaceEdit])
        .with(Sunlight, Boolean, Toggle(0, None))
        .with(QuickGesture, Boolean, Scalar(0x2c688ea0, 0x2c688df4))
        .with(GnssMode, Mode, Property(0x2c868a78, Some(0x2c867040)))
        .with(ManualDnd, Switch, CachedByte(0x3c3d4d95, 0x2c760c90));

pub(in crate::guest) static N62W: Bindings =
    Bindings::new(0x3cdcfc20, 0x3ccced08, 0x2c6a3cd8, 0x2c32330c, 0x2c714288)
        .boot_session(0x850)
        .flags(COMMIT_NO_REPLY)
        .with(
            ScreenTimeout,
            Dimmer5000,
            CachedWord(0x3cccedd4, 0x2c75135c),
        )
        .with(AutoBrightness, Switch, CachedByte(0x3cccedc9, 0x2c75186c))
        .with(Brightness, Brightness31, CachedWord(0x3cccedcc, 0x2c7518e0))
        .with(DoubleTap, Switch, CachedByte(0x3cccedd2, 0x2c751734))
        .with(Palm, Switch, CachedByte(0x3cccedd3, 0x2c751808))
        .with(AlwaysOn, Mode, CachedByte(0x3ccced0c, 0x2c7513c8))
        .with(WristTilt, Mode, CachedByte(0x3ccced68, 0x2c751570))
        .with(AlwaysOnHours, Window, Times(0x2c751530, 0x2c751490))
        .with(WristHours, Window, Times(0x2c7516f4, 0x2c751650))
        .with(VibrationMode, Switch, CachedByte(0x3c213e7c, 0x2c775cc8))
        .with(
            VibrationDisabled,
            Boolean,
            CachedByte(0x3cdcfbfc, 0x2c775d0c),
        )
        .with(OffBody, Switch, CachedByte(0x3cdcfaaa, 0x2c770f80))
        .toggles(0x2c714884, 0x2c714864, Some(0x2c72b514), &[WatchfaceEdit])
        .with(QuickGesture, Boolean, Scalar(0x2c684178, 0x2c684064))
        .quiet(0x3cdcfbd1, 0x2c774708, None, 0x3c213e60, None);

pub(in crate::guest) static N66_35: Bindings =
    Bindings::new(0x200a8ca8, 0x2009b2b0, 0x0c392e14, 0x0c141534, 0x0c3e6920)
        .boot_session(0x860)
        .flags(COMMIT_NO_REPLY)
        .screen(
            Dimmer5000,
            Screen {
                dimmer: 0x0c45f6d0,
                auto_brightness: 0x0c45f860,
                brightness: 0x0c45f88c,
                double_tap: 0x0c45f79c,
                palm: 0x0c45f834,
                always_on: 0x0c45f6fc,
                wrist: 0x0c45f744,
            },
        )
        .cached_hours(None)
        .with(VibrationMode, Switch, CachedByte(0x200a02e1, 0x0c477a78))
        .with(
            VibrationDisabled,
            Boolean,
            CachedByte(0x2009e831, 0x0c4f2820),
        )
        .with(OffBody, Switch, CachedByte(0x200a00e8, 0x0c4f2930))
        .notifications(0x0c38a6fc, 2)
        .with(NotifyWristDrop, Boolean, Indexed(0x0c38a6fc, 1))
        .toggles(0xc3e6d3c, 0xc3e5108, Some(0xc448820), &[WatchfaceEdit])
        .with(QuickGesture, Boolean, Scalar(0xc38a698, 0xc38e438))
        .slide_up(0xc45f7e8)
        .with(ManualDnd, Switch, CachedByte(0x2009ca85, 0xc46d9f4));

pub(in crate::guest) static N67: Bindings =
    Bindings::new(0x200d1684, 0x200b5bd0, 0x0c3802bc, 0x0c0c29b4, 0x0c49d69c)
        .boot_session(0x898)
        .flags(COMMIT_NO_REPLY)
        .screen(
            Dimmer5000,
            Screen {
                dimmer: 0x0c44bbe4,
                auto_brightness: 0x0c44cca0,
                brightness: 0x0c44cccc,
                double_tap: 0x0c44ba1c,
                palm: 0x0c44bab4,
                always_on: 0x0c44b5c4,
                wrist: 0x0c44b868,
            },
        )
        .cached_hours(None)
        .with(VibrationMode, Mode, CachedByte(0x200cc6bc, 0x0c4ed620))
        .with(NotifyScreen, Boolean, SwitchCache(0x0c2ca85c, 0x0c2ca8f8))
        .with(
            NotifyLockedPhone,
            Boolean,
            SwitchCache(0x0c2ca85c, 0x0c2ca8f8),
        )
        .with(NotifyOnlyWorn, Boolean, SwitchCache(0x0c2ca85c, 0x0c2ca8f8))
        .with(
            NotifyRaiseWrist,
            Boolean,
            SwitchCache(0x0c2ca85c, 0x0c2ca8f8),
        )
        .toggles(0xc49d874, 0xc497d44, Some(0xc43466c), &[WatchfaceEdit])
        .with(QuickGesture, Boolean, Scalar(0xc366c48, 0xc3684e4))
        .slide_up(0xc44ba68)
        .quiet(0x200d27f9, 0xc45ba6c, None, 0x200accdc, Some(0xc4ed664));

// mq_send here is the firmware specialization with priority fixed to 0.
pub(in crate::guest) static N67GL: Bindings =
    Bindings::new(0x200c9578, 0x200b1cd8, 0x0c31cce4, 0x0c4715aa, 0x0c434bec)
        .boot_session(0x898)
        .flags(COMMIT_NO_REPLY)
        .screen(
            Dimmer5000,
            Screen {
                dimmer: 0x0c3e7d04,
                auto_brightness: 0x0c3e8e24,
                brightness: 0x0c3e8e50,
                double_tap: 0x0c3e7b3c,
                palm: 0x0c3e7bd4,
                always_on: 0x0c3e76e4,
                wrist: 0x0c3e7988,
            },
        )
        .cached_hours(None)
        .with(VibrationMode, Mode, CachedByte(0x200c4b49, 0x0c47c308))
        .named_switches(0x0c290370, 0x0c290270)
        .with(WatchfaceEdit, Switch, Property(0xc434eac, None))
        .with(QuickGesture, Boolean, Scalar(0xc30bba8, 0xc30d3dc))
        .slide_up(0xc3e7b88)
        .quiet(0x200c8ce5, 0xc3f7294, None, 0x200ab544, Some(0xc47c34c));

pub(in crate::guest) static O62: Bindings =
    Bindings::new(0x3c2feed0, 0x3c2eb100, 0x2c55d878, 0x2c1f22e4, 0x2c6a108c)
        .boot_session(0x8c0)
        .screen(
            Dimmer5000,
            Screen {
                dimmer: 0x2c644f0c,
                auto_brightness: 0x2c64500c,
                brightness: 0x2c645038,
                double_tap: 0x2c644f90,
                palm: 0x2c644fe0,
                always_on: 0x2c6452b8,
                wrist: 0x2c644f38,
            },
        )
        .cached_hours(Some(0x2c6451d4))
        .with(VibrationMode, Switch, CachedByte(0x3c20cbc0, 0x2c64bf1c))
        .with(
            VibrationDisabled,
            Boolean,
            CachedByte(0x3c2d7522, 0x2c703094),
        )
        .with(OffBody, Switch, CachedByte(0x3c2ed114, 0x2c703570))
        .notifications(0x2c541444, 2)
        .with(NotifyWristDrop, Boolean, Indexed(0x2c541444, 1))
        .toggles(0x2c6a1a78, 0x2c69de4c, Some(0x2c622414), &[WatchfaceEdit])
        .with(Sunlight, Boolean, Toggle(0, None))
        .with(QuickGesture, Boolean, Scalar(0x2c540ee8, 0x2c540e1c))
        .with(GnssMode, Mode, Property(0x2c6a1b10, Some(0x2c6a3778)))
        .with(ManualDnd, Switch, CachedByte(0x3c2eaf05, 0x2c6217d4));

pub(in crate::guest) static O62GL: Bindings =
    Bindings::new(0x3c2f7848, 0x3c2f9200, 0x2c667bc8, 0x2c1ea9c4, 0x2c880da4)
        .boot_session(0x8c0)
        .screen(
            Dimmer5000,
            Screen {
                dimmer: 0x2c820eb4,
                auto_brightness: 0x2c8213cc,
                brightness: 0x2c821440,
                double_tap: 0x2c821294,
                palm: 0x2c821368,
                always_on: 0x2c820f20,
                wrist: 0x2c8210d0,
            },
        )
        .with(AlwaysOnHours, Window, Times(0x2c821090, 0x2c820ff0))
        .with(WristHours, Window, Times(0x2c821254, 0x2c8211b0))
        .with(VibrationMode, Switch, CachedByte(0x3c21a000, 0x2c829e60))
        .with(
            VibrationDisabled,
            Boolean,
            CachedByte(0x3c2f9d70, 0x2c829ec8),
        )
        .with(OffBody, Switch, CachedByte(0x3c2f9056, 0x2c81df1c))
        .toggles(0x2c881540, 0x2c881520, Some(0x2c7e5d5c), &[WatchfaceEdit])
        .with(Sunlight, Boolean, Toggle(0, None))
        .with(QuickGesture, Boolean, Scalar(0x2c64b7b4, 0x2c64b66c))
        .with(GnssMode, Mode, Property(0x2c881610, Some(0x2c8815e8)))
        .quiet(0x3c2f7c7e, 0x2c7e4680, None, 0x3c219bd8, None);

pub(in crate::guest) static O62LTE: Bindings =
    Bindings::new(0x3c31177c, 0x3c2fd288, 0x2c5b75c4, 0x2c1fadbc, 0x2c7acd28)
        .boot_session(0x8c0)
        .screen(
            Dimmer5000,
            Screen {
                dimmer: 0x2c6c5e24,
                auto_brightness: 0x2c6c5f24,
                brightness: 0x2c6c5f50,
                double_tap: 0x2c6c5ea8,
                palm: 0x2c6c5ef8,
                always_on: 0x2c6c61d0,
                wrist: 0x2c6c5e50,
            },
        )
        .cached_hours(Some(0x2c6c60ec))
        .with(VibrationMode, Switch, CachedByte(0x3c20e559, 0x2c6cf568))
        .with(
            VibrationDisabled,
            Boolean,
            CachedByte(0x3c2e9552, 0x2c828848),
        )
        .with(OffBody, Switch, CachedByte(0x3c2ffd70, 0x2c828fa0))
        .notifications(0x2c5978b8, 2)
        .with(NotifyWristDrop, Boolean, Indexed(0x2c5978b8, 1))
        .toggles(0x2c7b086c, 0x2c7a94e8, Some(0x2c6855d4), &[WatchfaceEdit])
        .with(Sunlight, Boolean, Toggle(0, None))
        .with(QuickGesture, Boolean, Scalar(0x2c597360, 0x2c597294))
        .with(GnssMode, Mode, Property(0x2c7b0904, Some(0x2c7ad288)))
        .with(ManualDnd, Switch, CachedByte(0x3c2fd03d, 0x2c684ec4));

pub(in crate::guest) static O63: Bindings =
    Bindings::new(0x3c2fdc10, 0x3c2ea168, 0x2c54f480, 0x2c1f0e48, 0x2c69a914)
        .boot_session(0x8c0)
        .screen(
            Dimmer5000,
            Screen {
                dimmer: 0x2c63e88c,
                auto_brightness: 0x2c63e98c,
                brightness: 0x2c63e9b8,
                double_tap: 0x2c63e910,
                palm: 0x2c63e960,
                always_on: 0x2c63ec38,
                wrist: 0x2c63e8b8,
            },
        )
        .cached_hours(Some(0x2c63eb54))
        .with(VibrationMode, Switch, CachedByte(0x3c20d0c0, 0x2c646b7c))
        .with(
            VibrationDisabled,
            Boolean,
            CachedByte(0x3c2d6a14, 0x2c6f2cf8),
        )
        .with(OffBody, Switch, CachedByte(0x3c2ecb18, 0x2c6f31bc))
        .notifications(0x2c534264, 1)
        .toggles(0x2c69b5dc, 0x2c699aa4, Some(0x2c61bb14), &[WatchfaceEdit])
        .with(Sunlight, Boolean, Toggle(1, None))
        .with(QuickGesture, Boolean, Scalar(0x2c533dac, 0x2c533cdc))
        .with(GnssMode, Mode, Property(0x2c69b674, Some(0x2c69abc0)))
        .with(ManualDnd, Switch, CachedByte(0x3c2e9f2d, 0x2c61aef4));

pub(in crate::guest) static O66: Bindings =
    Bindings::new(0x200b40e8, 0x200a3330, 0x0c395d68, 0x0c0eb344, 0x0c4d3d3c)
        .boot_session(0x8c0)
        .screen(
            Dimmer5000,
            Screen {
                dimmer: 0x0c47725c,
                auto_brightness: 0x0c4773a4,
                brightness: 0x0c4773d0,
                double_tap: 0x0c4772e0,
                palm: 0x0c477378,
                always_on: 0x0c4775f8,
                wrist: 0x0c477288,
            },
        )
        .cached_hours(None)
        .with(VibrationMode, Mode, CachedByte(0x200afa70, 0x0c47ce28))
        .with(
            VibrationDisabled,
            Boolean,
            CachedByte(0x200a4b70, 0x0c52621c),
        )
        .with(OffBody, Switch, CachedByte(0x200af81c, 0x0c5263f8))
        .notifications(0x0c386418, 2)
        .with(NotifyWristDrop, Boolean, Indexed(0x0c386418, 1))
        .toggles(0xc4e00dc, 0xc4da900, Some(0xc457984), &[WatchfaceEdit])
        .with(QuickGesture, Boolean, Property(0xc4e00dc, None))
        .slide_up(0xc47732c)
        .with(ManualDnd, Switch, CachedByte(0x200a67f5, 0xc4585ac));

pub(in crate::guest) static Q63: Bindings =
    Bindings::new(0x1892567c, 0x18924d40, 0x1083ddb0, 0x1086f1da, 0x10bea9a0)
        .boot_session(0x8f8)
        .flags(WIDE_TOPIC)
        .timeout(TimeoutPolicy::Split {
            automatic: 0x110b2de8,
            republish: Some(0x10beb160),
        })
        .screen(
            AdaptiveDimmer,
            Screen {
                dimmer: 0x110b2e1c,
                auto_brightness: 0x110b3128,
                brightness: 0x110b316c,
                double_tap: 0x110b3078,
                palm: 0x110b30ec,
                always_on: 0x110b2e5c,
                wrist: 0x110b2f64,
            },
        )
        .with(AlwaysOnHours, Window, Times(0x110b2f28, 0x110b2ed4))
        .with(WristHours, Window, Times(0x110b303c, 0x110b2fe0))
        .with(OffBody, Switch, CachedByte(0x1892443b, 0x11093ed0))
        .notifications(0x10c069f0, 1)
        .with(NotifyHangWrist, Boolean, Indexed(0x10c069f0, 2))
        .toggles(
            0x10beb0cc,
            0x10beb0ac,
            Some(0x10c0bed8),
            &[WatchfaceEdit, Screenshot],
        )
        .dial_preset(0x10beb2e2, 0x10beb25e, Some(0x110b31b4))
        .single_tap_state()
        .with(ControlLabels, Boolean, CachedByte(0x1892371c, 0x1108e9e8))
        .with(QuickGesture, Boolean, Scalar(0x10c04880, 0x10c0478c))
        .with(GnssMode, Mode, Property(0x10beb188, Some(0x10beb160)))
        .with(ManualDnd, Switch, CachedByte(0x18925e1d, 0x110c6ae0));

pub(in crate::guest) static N66_32: Bindings =
    Bindings::new(0x200a8d30, 0x2009b330, 0x0c392c94, 0x0c141544, 0x0c3e67a0)
        .boot_session(0x860)
        .flags(COMMIT_NO_REPLY)
        .screen(
            Dimmer5000,
            Screen {
                dimmer: 0x0c45f558,
                auto_brightness: 0x0c45f6e8,
                brightness: 0x0c45f714,
                double_tap: 0x0c45f624,
                palm: 0x0c45f6bc,
                always_on: 0x0c45f584,
                wrist: 0x0c45f5cc,
            },
        )
        .cached_hours(None)
        .with(VibrationMode, Switch, CachedByte(0x200a0371, 0x0c477900))
        .with(
            VibrationDisabled,
            Boolean,
            CachedByte(0x2009e8c1, 0x0c4f2680),
        )
        .with(OffBody, Switch, CachedByte(0x200a0178, 0x0c4f2790))
        .notifications(0x0c38a57c, 2)
        .with(NotifyWristDrop, Boolean, Indexed(0x0c38a57c, 1))
        .toggles(0xc3e6bbc, 0xc3e4f88, Some(0xc4486a8), &[WatchfaceEdit])
        .with(QuickGesture, Boolean, Scalar(0xc38a518, 0xc38e2b8))
        .slide_up(0xc45f670)
        .with(ManualDnd, Switch, CachedByte(0x2009cb15, 0xc46d87c));

pub(in crate::guest) static O65: Bindings =
    Bindings::new(0x3c27b2a4, 0x3c25dc28, 0x0c55b4d8, 0x0c25c414, 0x0c696c24)
        .boot_session(0xb40)
        .screen(
            Dimmer4800,
            Screen {
                dimmer: 0x0c6583ac,
                auto_brightness: 0x0c6584a8,
                brightness: 0x0c6584d4,
                double_tap: 0x0c658430,
                palm: 0x0c65847c,
                always_on: 0x0c6586dc,
                wrist: 0x0c6583d8,
            },
        )
        .cached_hours(None)
        .with(VibrationMode, Switch, CachedByte(0x3c1b28d4, 0x0c6e624c))
        .named_switches(0x0c4c0274, 0x0c4bffc8)
        .toggles(0xc696d34, 0xc6958a8, Some(0xc637d4c), &[WatchfaceEdit])
        .with(QuickGesture, Boolean, Scalar(0xc5414d8, 0xc541438))
        .with(ManualDnd, Switch, CachedByte(0x3c2686c5, 0xc6375a8));

pub(in crate::guest) static P65: Bindings =
    Bindings::new(0x3c4942d4, 0x3c496800, 0x0c94631c, 0x0c4c3874, 0x0cb93290)
        .boot_session(0xb40)
        .with(ScreenTimeout, Dimmer4800, Scalar(0x0ca68530, 0x0ca684dc))
        .with(AutoBrightness, Switch, Scalar(0x0ca68a24, 0x0ca689d8))
        .with(Brightness, Brightness31, Scalar(0x0ca68aa4, 0x0ca68a4c))
        .with(DoubleTap, Switch, Scalar(0x0ca68944, 0x0ca688a0))
        .with(Palm, Switch, Scalar(0x0ca689c0, 0x0ca68974))
        .with(AlwaysOn, Mode, Scalar(0x0ca685ec, 0x0ca68548))
        .with(WristTilt, WristPolicy, Scalar(0x0ca68798, 0x0c931638))
        .with(AlwaysOnHours, Window, Times(0x0ca686a8, 0x0ca68618))
        .with(WristHours, Window, Times(0x0ca68860, 0x0ca687c8))
        .with(VibrationMode, Switch, CachedByte(0x3c3cfa98, 0x0ca73910))
        .with(
            VibrationDisabled,
            Boolean,
            CachedByte(0x3c49761c, 0x0ca73978),
        )
        .named_switches(0x0c860774, 0x0c8604c8)
        .toggles(0xcb93954, 0xcb93934, Some(0xc8bc198), &[WatchfaceEdit])
        .with(Sunlight, SunlightMode, Toggle(0, Some(0xc932710)))
        .with(Screenshot, Switch, Property(0xcb93a24, Some(0xcb939fc)))
        .with(QuickGesture, Boolean, Scalar(0xc9308d0, 0xc9307bc))
        .with(ManualDnd, Switch, CachedByte(0x3c49488d, 0xca46b18));

pub(in crate::guest) static P65GL: Bindings =
    Bindings::new(0x3c4768bc, 0x3c478bc0, 0x0c8e729c, 0x0c4b21b4, 0x0ca885e8)
        .boot_session(0xb40)
        .with(ScreenTimeout, Dimmer4800, Scalar(0x0ca01788, 0x0ca01734))
        .with(AutoBrightness, Switch, Scalar(0x0ca01c7c, 0x0ca01c30))
        .with(Brightness, Brightness31, Scalar(0x0ca01cfc, 0x0ca01ca4))
        .with(DoubleTap, Switch, Scalar(0x0ca01b9c, 0x0ca01af8))
        .with(Palm, Switch, Scalar(0x0ca01c18, 0x0ca01bcc))
        .with(AlwaysOn, Mode, Scalar(0x0ca01844, 0x0ca017a0))
        .with(WristTilt, WristPolicy, Scalar(0x0ca019f0, 0x0c8d2788))
        .with(AlwaysOnHours, Window, Times(0x0ca01900, 0x0ca01870))
        .with(WristHours, Window, Times(0x0ca01ab8, 0x0ca01a20))
        .with(VibrationMode, Switch, CachedByte(0x3c3bf480, 0x0ca0b390))
        .with(
            VibrationDisabled,
            Boolean,
            CachedByte(0x3c4799dc, 0x0ca0b3f8),
        )
        .named_switches(0x0c82d368, 0x0c82d258)
        .toggles(0xca88cac, 0xca88c8c, Some(0xc8ab0a0), &[WatchfaceEdit])
        .with(Sunlight, SunlightMode, Toggle(0, Some(0xc8d3690)))
        .with(Screenshot, Switch, Property(0xca88d7c, Some(0xca88d54)))
        .with(QuickGesture, Boolean, Scalar(0xc8d19c0, 0xc8d18ac))
        .quiet(0x3c476dd2, 0xc9def20, None, 0x3c3bf038, None);

pub(in crate::guest) static O65M_078: Bindings =
    Bindings::new(0x61bc7470, 0x61bd5d08, 0x60b7ad30, 0x605c22c0, 0x6116eda0)
        .boot_session(0x8c0)
        .screen(
            Dimmer4800,
            Screen {
                dimmer: 0x60f0ada8,
                auto_brightness: 0x60f0b2c0,
                brightness: 0x60f0b334,
                double_tap: 0x60f0b188,
                palm: 0x60f0b25c,
                always_on: 0x60f0ae14,
                wrist: 0x60f0afc4,
            },
        )
        .with(AlwaysOnHours, Window, Times(0x60f0af84, 0x60f0aee4))
        .with(WristHours, Window, Times(0x60f0b148, 0x60f0b0a4))
        .with(VibrationMode, Switch, CachedByte(0x61a7d928, 0x60f1d17c))
        .with(
            VibrationDisabled,
            Boolean,
            CachedByte(0x61bd692c, 0x60f1d1e4),
        )
        .named_switches(0x60a81594, 0x60a81454)
        .toggles(0x6116f4d8, 0x6116f4b8, Some(0x60eb070c), &[WatchfaceEdit])
        .with(QuickGesture, Boolean, Scalar(0x60b50b80, 0x60b50a6c))
        .with(ManualDnd, Switch, CachedByte(0x61bc796d, 0x60eaffa8));

pub(in crate::guest) static O62M: Bindings =
    Bindings::new(0x616a09c0, 0x6168b098, 0x609ce434, 0x605c923c, 0x60d07a1c)
        .boot_session(0xa00)
        .screen(
            Dimmer5000,
            Screen {
                dimmer: 0x60b21cd4,
                auto_brightness: 0x60b21d00,
                brightness: 0x60b21d2c,
                double_tap: 0x60b237a0,
                palm: 0x60b237f0,
                always_on: 0x60b23bc4,
                wrist: 0x60b248bc,
            },
        )
        .with(AlwaysOnHours, Window, CachedWindow(0x6168b0a0, None))
        .with(
            WristHours,
            Window,
            CachedWindow(0x6168b0fc, Some(0x60b24914)),
        )
        .toggles(0x60d07d14, 0x60d07b6c, Some(0x60aeaa94), &[WatchfaceEdit])
        .with(Sunlight, Boolean, Toggle(0, None))
        .with(QuickGesture, Boolean, Scalar(0x609a8a60, 0x609b3d30))
        .with(GnssMode, Mode, Property(0x60d07dac, Some(0x60d07b8c)))
        .with(ManualDnd, Switch, CachedByte(0x6168ae1d, 0x60aded08));

pub(in crate::guest) static P62: Bindings =
    Bindings::new(0x1853d570, 0x1850d0e8, 0x10bac72c, 0x10bdfa70, 0)
        .boot_session(0x9f8)
        .flags(WIDE_TOPIC)
        .timeout(TimeoutPolicy::Combined {
            republish: 0x10b187d4,
        })
        .screen(
            AdaptiveDimmer,
            Screen {
                dimmer: 0x109a3eb0,
                auto_brightness: 0x10b19d94,
                brightness: 0x10b19dc0,
                double_tap: 0x10b19234,
                palm: 0x10b192d4,
                always_on: 0x10b1e6b8,
                wrist: 0x10b1eaac,
            },
        )
        .with(AlwaysOnHours, Window, CachedWindow(0x1850d0f0, None))
        .with(
            WristHours,
            Window,
            CachedWindow(0x1850d14c, Some(0x10cab138)),
        )
        .toggles(
            0x1085cce4,
            0x1085cc2c,
            Some(0x10b2239c),
            &[WatchfaceEdit, RedDot, WristSide, ControlLabels],
        )
        .single_tap_state()
        .home_delay(Some(0x10b18808))
        .with(CrownSide, Boolean, OptionSwitch(0x1851b085, 0x109a1558))
        .with(QuickGesture, Boolean, Scalar(0x10b35a6c, 0x10b41d74))
        .slide_up(0x10b19284)
        .with(GnssMode, Mode, Property(0x10861702, Some(0x1085ebf4)))
        .with(ManualDnd, Switch, CachedByte(0x1851b1dd, 0x10b22eb4));

pub(in crate::guest) static P62LTE: Bindings =
    Bindings::new(0x185c7ad4, 0x185726f8, 0x10c9ef4c, 0x10cc4020, 0)
        .boot_session(0x9f8)
        .flags(WIDE_TOPIC)
        .timeout(TimeoutPolicy::Combined {
            republish: 0x10bffd5c,
        })
        .screen(
            AdaptiveDimmer,
            Screen {
                dimmer: 0x10a62f24,
                auto_brightness: 0x10bffd90,
                brightness: 0x10bffdbc,
                double_tap: 0x10c01234,
                palm: 0x10c012d4,
                always_on: 0x10c06d2c,
                wrist: 0x10c07120,
            },
        )
        .with(AlwaysOnHours, Window, CachedWindow(0x18572700, None))
        .with(
            WristHours,
            Window,
            CachedWindow(0x1857275c, Some(0x10d9bb14)),
        )
        .toggles(
            0x108f9744,
            0x108f4500,
            Some(0x10c09750),
            &[WatchfaceEdit, RedDot, WristSide, ControlLabels],
        )
        .single_tap_state()
        .home_delay(Some(0x10bffdf4))
        .with(CrownSide, Boolean, OptionSwitch(0x18597461, 0x10a6d81c))
        .with(QuickGesture, Boolean, Scalar(0x10c09bf0, 0x10c12ce4))
        .slide_up(0x10c01284)
        .with(GnssMode, Mode, Property(0x108fa142, Some(0x108f56e0)))
        .with(ManualDnd, Switch, CachedByte(0x18596275, 0x10bff9b0));

pub(in crate::guest) static P67: Bindings =
    Bindings::new(0x20140a50, 0x2013f368, 0x0c1c7084, 0x0c204230, 0x0c3da64c)
        .boot_session(0xab0)
        .screen(
            Dimmer5000,
            Screen {
                dimmer: 0x0ca72288,
                auto_brightness: 0x0ca72970,
                brightness: 0x0ca729e4,
                double_tap: 0x0ca7264c,
                palm: 0x0ca7290c,
                always_on: 0x0ca722f4,
                wrist: 0x0ca72494,
            },
        )
        .with(AlwaysOnHours, Window, Times(0x0ca72454, 0x0ca723c4))
        .with(WristHours, Window, Times(0x0ca7260c, 0x0ca72574))
        .dial_preset(0xc3db204, 0xc3db160, None)
        .toggles(0xc3dae94, 0xc3dae44, Some(0xca41584), &[WatchfaceEdit])
        .with(QuickGesture, Boolean, Scalar(0xc4bd070, 0xc4bcf00))
        .slide_up(0xca727ac)
        .with(GnssMode, Mode, Property(0xc3dafe0, Some(0xc3daf80)))
        .with(ManualDnd, Switch, CachedByte(0x2014053d, 0xcaa040c));

pub(in crate::guest) static Q66_179: Bindings =
    Bindings::new(0x200c2a7c, 0x200c1eb0, 0x0c338cdc, 0x0c356e08, 0x0c4af178)
        .boot_session(0x8f0)
        .flags(WIDE_TOPIC)
        .timeout(TimeoutPolicy::Split {
            automatic: 0x0c6c6bac,
            republish: None,
        })
        .screen(
            AdaptiveDimmer,
            Screen {
                dimmer: 0x0c6cc0f8,
                auto_brightness: 0x0c6cba20,
                brightness: 0x0c6cba4c,
                double_tap: 0x0c6cb7e4,
                palm: 0x0c6cb87c,
                always_on: 0x0c6cdb68,
                wrist: 0x0c6cd81c,
            },
        )
        .with(
            AlwaysOnHours,
            Window,
            CachedWindow(0x200c1eb8, Some(0x0c6cd3d4)),
        )
        .with(
            WristHours,
            Window,
            CachedWindow(0x200c1f14, Some(0x0c6cd874)),
        )
        .toggles(
            0xc4af4bc,
            0xc4adfc8,
            None,
            &[WatchfaceEdit, RedDot, VibrateLauncher, VibrateBack],
        )
        .single_tap_state()
        .home_delay(None)
        .with(Sunlight, Boolean, Toggle(1, None))
        .with(NotifyCenter, Boolean, Toggle(0, None))
        .with(QuickGesture, Boolean, Property(0xc4af4bc, None))
        .slide_up(0xc6cb830)
        .with(ManualDnd, Switch, CachedByte(0x200c2bcd, 0xc6d6174));

pub(in crate::guest) static Q66_211: Bindings =
    Bindings::new(0x200c30ac, 0x200c24e0, 0x0c338eb4, 0x0c3575e8, 0x0c4aff80)
        .boot_session(0x8f0)
        .flags(WIDE_TOPIC)
        .timeout(TimeoutPolicy::Split {
            automatic: 0x0c6d36e0,
            republish: None,
        })
        .screen(
            AdaptiveDimmer,
            Screen {
                dimmer: 0x0c6d8554,
                auto_brightness: 0x0c6d7e7c,
                brightness: 0x0c6d7ea8,
                double_tap: 0x0c6d7c40,
                palm: 0x0c6d7cd8,
                always_on: 0x0c6da2a4,
                wrist: 0x0c6d9f58,
            },
        )
        .with(
            AlwaysOnHours,
            Window,
            CachedWindow(0x200c24e8, Some(0x0c6d9b10)),
        )
        .with(
            WristHours,
            Window,
            CachedWindow(0x200c2544, Some(0x0c6d9fb0)),
        )
        .toggles(
            0xc4b02c4,
            0xc4af074,
            None,
            &[WatchfaceEdit, RedDot, VibrateLauncher, VibrateBack],
        )
        .single_tap_state()
        .home_delay(None)
        .with(Sunlight, Boolean, Toggle(1, None))
        .with(NotifyCenter, Boolean, Toggle(0, None))
        .with(QuickGesture, Boolean, Property(0xc4b02c4, None))
        .slide_up(0xc6d7c8c)
        .with(ManualDnd, Switch, CachedByte(0x200c31fd, 0xc6e3864));

pub(in crate::guest) static O65M_075: Bindings =
    Bindings::new(0x61bc7530, 0x61bd5dc8, 0x60b7add0, 0x605c22c0, 0x6116ee40)
        .boot_session(0x8c0)
        .screen(
            Dimmer4800,
            Screen {
                dimmer: 0x60f0ae48,
                auto_brightness: 0x60f0b360,
                brightness: 0x60f0b3d4,
                double_tap: 0x60f0b228,
                palm: 0x60f0b2fc,
                always_on: 0x60f0aeb4,
                wrist: 0x60f0b064,
            },
        )
        .with(AlwaysOnHours, Window, Times(0x60f0b024, 0x60f0af84))
        .with(WristHours, Window, Times(0x60f0b1e8, 0x60f0b144))
        .toggles(0x6116f578, 0x6116f558, Some(0x60eb07ac), &[WatchfaceEdit])
        .with(QuickGesture, Boolean, Scalar(0x60b50b90, 0x60b50a7c))
        .with(ManualDnd, Switch, CachedByte(0x61bc7a2d, 0x60eb0048));

pub(in crate::guest) static O65M_029: Bindings =
    Bindings::new(0x61bb82d0, 0x61bc6988, 0x60b74e90, 0x605c22c0, 0x611653b8)
        .boot_session(0x8c0)
        .screen(
            Dimmer4800,
            Screen {
                dimmer: 0x60f01438,
                auto_brightness: 0x60f01950,
                brightness: 0x60f019c4,
                double_tap: 0x60f01818,
                palm: 0x60f018ec,
                always_on: 0x60f014a4,
                wrist: 0x60f01654,
            },
        )
        .with(AlwaysOnHours, Window, Times(0x60f01614, 0x60f01574))
        .with(WristHours, Window, Times(0x60f017d8, 0x60f01734))
        .toggles(0x61165af0, 0x61165ad0, Some(0x60ea6cf8), &[WatchfaceEdit])
        .with(QuickGesture, Boolean, Scalar(0x60b4b2f8, 0x60b4b1e4))
        .quiet(0x61bb872e, 0x60ea5610, None, 0x61a6e7b0, None);
