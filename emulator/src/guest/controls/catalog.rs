//! Each row is attached to one verified AP by profile/catalog.rs. Even
//! instruction addresses, unmodified data addresses. No runtime scanning.
use super::super::{
    controls::{Bindings, Display, TimeoutPolicy},
    preferences::{
        COMMIT_NO_REPLY,
        Domain::{self, *},
        Key::{self, *},
        MANUAL_IF_UNSET,
        Method::{
            self, CachedByte, CachedWindow, CachedWindowRange, CachedWord, DialPreset, Indexed,
            Named, OptionSwitch,
            PackedWindow, Property, ReadByte, ReadWord, Scalar, SplitSwitch, SwitchCache, Toggle,
            Window as Times,
        },
        WIDE_TOPIC,
    },
};

// These images use the same cached screen, notification and vibration
// services. The boot-session offset, gesture access and vibration domain
// still belong to the family that declares each address table.
struct BandServices {
    base: Bindings,
    screen: Screen,
    toggles: (u32, u32, u32),
    slide: u32,
    dnd: Option<(u32, u32)>,
    vibration: (u32, u32),
    muted: (u32, u32),
    off_body: (u32, u32),
    notify: u32,
}

impl BandServices {
    const fn bind(self, vibration: Domain, gesture: Method) -> Bindings {
        let (get, set, publish) = self.toggles;
        let bindings = self
            .base
            .screen(Dimmer5000, self.screen)
            .cached_hours(None)
            .with(
                VibrationMode,
                vibration,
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
            .notifications(self.notify, 2)
            .with(NotifyWristDrop, Boolean, Indexed(self.notify, 1))
            .toggles(get, set, Some(publish), &[WatchfaceEdit])
            .with(QuickGesture, Boolean, gesture)
            .slide_up(self.slide);
        match self.dnd {
            Some((state, set)) => bindings.with(ManualDnd, Switch, CachedByte(state, set)),
            None => bindings,
        }
    }
}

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

/// Releases with a wide event descriptor, split timeout setters and
/// inlined schedule getters. Read the cached values only on the UI task.
struct AdaptiveScreen {
    base: Bindings,
    screen: Screen,
    manual_default: bool,
    automatic: u32,
    slide: u32,
    aod_hours: u32,
    aod_range: bool,
    wrist_hours: u32,
}

impl AdaptiveScreen {
    const fn bind(self, session: u32) -> Bindings {
        let base = self.base.screen_loop;
        self.base
            .boot_session(session)
            .flags(
                WIDE_TOPIC
                    | if self.manual_default {
                        MANUAL_IF_UNSET
                    } else {
                        0
                    },
            )
            .timeout(TimeoutPolicy::Split {
                automatic: self.automatic,
                republish: None,
            })
            .screen(AdaptiveDimmer, self.screen)
            .slide_up(self.slide)
            .with(
                AlwaysOnHours,
                Window,
                if self.aod_range {
                    CachedWindowRange(base + 8, Some(self.aod_hours))
                } else {
                    CachedWindow(base + 8, Some(self.aod_hours))
                },
            )
            .with(
                WristHours,
                Window,
                CachedWindow(base + 0x64, Some(self.wrist_hours)),
            )
    }
}

pub(in crate::guest) static N62: Bindings =
    Bindings::new(0x3c2ce250, 0x3c2bf5a8, Display::new(0x2c6c6518, 0x2c6c5f9c, 0x2c6c4cd4, 0x2c6c55f4, 0x2c6c5948, 0x2c6c56e0), 0x2c5fff80, 0x2c32b444, 0x2c74243c)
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
    Bindings::new(0x3c2e0248, 0x3c2d14b0, Display::new(0x2c712ca0, 0x2c711050, 0x2c70fd54, 0x2c710674, 0x2c7109c8, 0x2c710760), 0x2c627910, 0x2c333e58, 0x2c7d8694)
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
    Bindings::new(0x3c2dfe30, 0x3c2d11c0, Display::new(0x2c712af8, 0x2c710ea8, 0x2c70fbac, 0x2c7104cc, 0x2c710820, 0x2c7105b8), 0x2c6260a4, 0x2c333e78, 0x2c7d84ec)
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
    Bindings::new(0x3c2e0248, 0x3c2d14b0, Display::new(0x2c712d68, 0x2c711118, 0x2c70fe1c, 0x2c71073c, 0x2c710a90, 0x2c710828), 0x2c627908, 0x2c333e78, 0x2c7d8734)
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
    Bindings::new(0x3c3e4ad8, 0x3c3d3bd0, Display::new(0x2c7a95dc, 0x2c7a5a74, 0x2c7a4868, 0x2c7a52ec, 0x2c7a54e0, 0x2c7a53d8), 0x2c6af914, 0x2c33b138, 0x2c8679fc)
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
    Bindings::new(0x3cdcfc20, 0x3ccced08, Display::new(0x2c752034, 0x2c75209c, 0x2c751950, 0x2c751a6c, 0x2c751c68, 0x2c7519c8), 0x2c6a3cd8, 0x2c32330c, 0x2c714288)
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

pub(in crate::guest) mod n67;

// mq_send here is the firmware specialization with priority fixed to 0.
pub(in crate::guest) static N67GL: Bindings =
    Bindings::new(0x200c9578, 0x200b1cd8, Display::new(0xc3eaee0, 0xc3e8ba8, 0xc3e7d30, 0xc3e8c14, 0xc3e8924, 0xc3e8d00), 0x0c31cce4, 0x0c4715aa, 0x0c434bec)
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

pub(in crate::guest) mod s4;

pub(in crate::guest) static O62GL: Bindings =
    Bindings::new(0x3c2f7848, 0x3c2f9200, Display::new(0x2c821bf4, 0x2c821c5c, 0x2c8214b0, 0x2c8215cc, 0x2c8217c8, 0x2c821528), 0x2c667bc8, 0x2c1ea9c4, 0x2c880da4)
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

pub(in crate::guest) mod o66;

pub(in crate::guest) mod q63;

pub(in crate::guest) mod n66;

pub(in crate::guest) mod o65;

pub(in crate::guest) mod p65;

pub(in crate::guest) static O65M_078: Bindings =
    Bindings::new(0x61bc7470, 0x61bd5d08, Display::new(0x60f0bb00, 0x60f0bb68, 0x60f0b3a4, 0x60f0b4cc, 0x60f0b6c8, 0x60f0b424), 0x60b7ad30, 0x605c22c0, 0x6116eda0)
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
    Bindings::new(0x616a09c0, 0x6168b098, Display::new(0x60b22cd8, 0x60b24114, 0x60b1fcac, 0x60b24554, 0x60b24020, 0x60b247b4), 0x609ce434, 0x605c923c, 0x60d07a1c)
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

pub(in crate::guest) mod p62;

pub(in crate::guest) mod p67;

pub(in crate::guest) mod q66;
pub(in crate::guest) mod r66;

pub(in crate::guest) static O65M_075: Bindings =
    Bindings::new(0x61bc7530, 0x61bd5dc8, Display::new(0x60f0bba0, 0x60f0bc08, 0x60f0b444, 0x60f0b56c, 0x60f0b768, 0x60f0b4c4), 0x60b7add0, 0x605c22c0, 0x6116ee40)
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
    Bindings::new(0x61bb82d0, 0x61bc6988, Display::new(0x60f02190, 0x60f021f8, 0x60f01a34, 0x60f01b5c, 0x60f01d58, 0x60f01ab4), 0x60b74e90, 0x605c22c0, 0x611653b8)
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

pub(in crate::guest) mod q65;
