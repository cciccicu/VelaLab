//! REDMI Watch 6 native services. A quiet-period policy and the newer
//! manual DND rule have different read and write semantics.
use super::*;

enum QuietPolicy {
    Schedule { state: u32, set: u32, hours: u32 },
    Manual { state: u32, set: u32 },
}

struct Services {
    base: Bindings,
    dimmer: (u32, u32),
    auto: (u32, u32),
    level: (u32, u32),
    double_tap: (u32, u32),
    palm: (u32, u32),
    aod: (u32, u32),
    wrist: (u32, u32),
    aod_hours: (u32, u32),
    wrist_hours: (u32, u32),
    vibration: (u32, u32),
    mute: (u32, u32),
    switches: (u32, u32),
    toggles: (u32, u32, u32),
    sunlight: u32,
    screenshot: (u32, u32),
    gesture: (u32, u32),
    quiet: QuietPolicy,
}

impl Services {
    const fn bind(self) -> Bindings {
        let (get, set, publish) = self.toggles;
        let bindings = self
            .base
            .boot_session(0xb40)
            .with(
                ScreenTimeout,
                Dimmer4800,
                Scalar(self.dimmer.0, self.dimmer.1),
            )
            .with(AutoBrightness, Switch, Scalar(self.auto.0, self.auto.1))
            .with(Brightness, Brightness31, Scalar(self.level.0, self.level.1))
            .with(
                DoubleTap,
                Switch,
                Scalar(self.double_tap.0, self.double_tap.1),
            )
            .with(Palm, Switch, Scalar(self.palm.0, self.palm.1))
            .with(AlwaysOn, Mode, Scalar(self.aod.0, self.aod.1))
            .with(WristTilt, WristPolicy, Scalar(self.wrist.0, self.wrist.1))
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
                VibrationMode,
                Switch,
                CachedByte(self.vibration.0, self.vibration.1),
            )
            .with(
                VibrationDisabled,
                Boolean,
                CachedByte(self.mute.0, self.mute.1),
            )
            .named_switches(self.switches.0, self.switches.1)
            .toggles(get, set, Some(publish), &[WatchfaceEdit])
            .with(Sunlight, SunlightMode, Toggle(0, Some(self.sunlight)))
            .with(
                Screenshot,
                Switch,
                Property(self.screenshot.0, Some(self.screenshot.1)),
            )
            .with(
                QuickGesture,
                Boolean,
                Scalar(self.gesture.0, self.gesture.1),
            );
        match self.quiet {
            QuietPolicy::Schedule { state, set, hours } => {
                bindings.quiet(state, set, None, hours, None)
            }
            QuietPolicy::Manual { state, set } => {
                bindings.with(ManualDnd, Switch, CachedByte(state, set))
            }
        }
    }
}

#[rustfmt::skip]
pub(in crate::guest) static P65_3_1_209: Bindings = Services {
    base: Bindings::new(0x3c48803c, 0x3c48a300, Display::new(0xca48530, 0xca48598, 0xca47dec, 0xca47f08, 0xca48104, 0xca47e64), 0xc9281d4, 0xc4b8100, 0xcb663c8),
    dimmer: (0xca47860, 0xca4780c), auto: (0xca47d54, 0xca47d08), level: (0xca47dd4, 0xca47d7c),
    double_tap: (0xca47c74, 0xca47bd0), palm: (0xca47cf0, 0xca47ca4),
    aod: (0xca4791c, 0xca47878), wrist: (0xca47ac8, 0xc913518),
    aod_hours: (0xca479d8, 0xca47948), wrist_hours: (0xca47b90, 0xca47af8),
    vibration: (0x3c3c43f0, 0xca52bc0), mute: (0x3c48b11c, 0xca52c28),
    switches: (0xc82db08, 0xc82d9f8), toggles: (0xcb66a8c, 0xcb66a6c, 0xc8b18a8),
    sunlight: 0xc9145c8, screenshot: (0xcb66b5c, 0xcb66b34), gesture: (0xc9127b8, 0xc9126a4),
    quiet: QuietPolicy::Schedule { state: 0x3c488552, set: 0xca25340, hours: 0x3c3c3fa8 },
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static P65_3_1_221: Bindings = Services {
    base: Bindings::new(0x3c488734, 0x3c48a9f8, Display::new(0xca490e8, 0xca49150, 0xca489a4, 0xca48ac0, 0xca48cbc, 0xca48a1c), 0xc928cec, 0xc4b86d8, 0xcb66f80),
    dimmer: (0xca48418, 0xca483c4), auto: (0xca4890c, 0xca488c0), level: (0xca4898c, 0xca48934),
    double_tap: (0xca4882c, 0xca48788), palm: (0xca488a8, 0xca4885c),
    aod: (0xca484d4, 0xca48430), wrist: (0xca48680, 0xc914030),
    aod_hours: (0xca48590, 0xca48500), wrist_hours: (0xca48748, 0xca486b0),
    vibration: (0x3c3c49c8, 0xca53778), mute: (0x3c48b814, 0xca537e0),
    switches: (0xc82e4e0, 0xc82e3d0), toggles: (0xcb67644, 0xcb67624, 0xc8b3cc0),
    sunlight: 0xc9150e0, screenshot: (0xcb67714, 0xcb676ec), gesture: (0xc9132d0, 0xc9131bc),
    quiet: QuietPolicy::Schedule { state: 0x3c488c4a, set: 0xca25ef8, hours: 0x3c3c4580 },
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static P65_3_1_225: Bindings = Services {
    base: Bindings::new(0x3c48860c, 0x3c48a8d0, Display::new(0xca48f70, 0xca48fd8, 0xca4882c, 0xca48948, 0xca48b44, 0xca488a4), 0xc928b74, 0xc4b8678, 0xcb66e08),
    dimmer: (0xca482a0, 0xca4824c), auto: (0xca48794, 0xca48748), level: (0xca48814, 0xca487bc),
    double_tap: (0xca486b4, 0xca48610), palm: (0xca48730, 0xca486e4),
    aod: (0xca4835c, 0xca482b8), wrist: (0xca48508, 0xc913eb8),
    aod_hours: (0xca48418, 0xca48388), wrist_hours: (0xca485d0, 0xca48538),
    vibration: (0x3c3c4898, 0xca53600), mute: (0x3c48b6ec, 0xca53668),
    switches: (0xc82e360, 0xc82e250), toggles: (0xcb674cc, 0xcb674ac, 0xc8b2930),
    sunlight: 0xc914f68, screenshot: (0xcb6759c, 0xcb67574), gesture: (0xc913158, 0xc913044),
    quiet: QuietPolicy::Schedule { state: 0x3c488b22, set: 0xca25d80, hours: 0x3c3c4450 },
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static P65_3_100_023: Bindings = Services {
    base: Bindings::new(0x3c494334, 0x3c496860, Display::new(0xca6a340, 0xca6a3a8, 0xca69bfc, 0xca69d18, 0xca69f14, 0xca69c74), 0xc94745c, 0xc4c38d4, 0xcb943d0),
    dimmer: (0xca69670, 0xca6961c), auto: (0xca69b64, 0xca69b18), level: (0xca69be4, 0xca69b8c),
    double_tap: (0xca69a84, 0xca699e0), palm: (0xca69b00, 0xca69ab4),
    aod: (0xca6972c, 0xca69688), wrist: (0xca698d8, 0xc932778),
    aod_hours: (0xca697e8, 0xca69758), wrist_hours: (0xca699a0, 0xca69908),
    vibration: (0x3c3cfb00, 0xca74a50), mute: (0x3c49767c, 0xca74ab8),
    switches: (0xc84c404, 0xc84c158), toggles: (0xcb94a94, 0xcb94a74, 0xc8beb40),
    sunlight: 0xc933850, screenshot: (0xcb94b64, 0xcb94b3c), gesture: (0xc931a20, 0xc93190c),
    quiet: QuietPolicy::Manual { state: 0x3c4948ed, set: 0xca47c58 },
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static P65_3_100_031: Bindings = Services {
    base: Bindings::new(0x3c494314, 0x3c496840, Display::new(0xca6a318, 0xca6a380, 0xca69bd4, 0xca69cf0, 0xca69eec, 0xca69c4c), 0xc947434, 0xc4c38b4, 0xcb943a8),
    dimmer: (0xca69648, 0xca695f4), auto: (0xca69b3c, 0xca69af0), level: (0xca69bbc, 0xca69b64),
    double_tap: (0xca69a5c, 0xca699b8), palm: (0xca69ad8, 0xca69a8c),
    aod: (0xca69704, 0xca69660), wrist: (0xca698b0, 0xc932750),
    aod_hours: (0xca697c0, 0xca69730), wrist_hours: (0xca69978, 0xca698e0),
    vibration: (0x3c3cfaf0, 0xca74a28), mute: (0x3c49765c, 0xca74a90),
    switches: (0xc86051c, 0xc860270), toggles: (0xcb94a6c, 0xcb94a4c, 0xc8beb08),
    sunlight: 0xc933828, screenshot: (0xcb94b3c, 0xcb94b14), gesture: (0xc9319e8, 0xc9318d4),
    quiet: QuietPolicy::Manual { state: 0x3c4948cd, set: 0xca47c30 },
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static P65_3_100_039: Bindings = Services {
    base: Bindings::new(0x3c494194, 0x3c4966c0, Display::new(0xca68ec0, 0xca68f28, 0xca6877c, 0xca68898, 0xca68a94, 0xca687f4), 0xc945fdc, 0xc4c3734, 0xcb92f50),
    dimmer: (0xca681f0, 0xca6819c), auto: (0xca686e4, 0xca68698), level: (0xca68764, 0xca6870c),
    double_tap: (0xca68604, 0xca68560), palm: (0xca68680, 0xca68634),
    aod: (0xca682ac, 0xca68208), wrist: (0xca68458, 0xc9312f8),
    aod_hours: (0xca68368, 0xca682d8), wrist_hours: (0xca68520, 0xca68488),
    vibration: (0x3c3cf958, 0xca735d0), mute: (0x3c4974dc, 0xca73638),
    switches: (0xc86046c, 0xc8601c0), toggles: (0xcb93614, 0xcb935f4, 0xc8be8e8),
    sunlight: 0xc9323d0, screenshot: (0xcb936e4, 0xcb936bc), gesture: (0xc930590, 0xc93047c),
    quiet: QuietPolicy::Manual { state: 0x3c49474d, set: 0xca467d8 },
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static P65_3_100_043: Bindings = Services {
    base: Bindings::new(0x3c4942d4, 0x3c496800, Display::new(0xca69200, 0xca69268, 0xca68abc, 0xca68bd8, 0xca68dd4, 0xca68b34), 0xc94631c, 0xc4c3874, 0xcb93290),
    dimmer: (0xca68530, 0xca684dc), auto: (0xca68a24, 0xca689d8), level: (0xca68aa4, 0xca68a4c),
    double_tap: (0xca68944, 0xca688a0), palm: (0xca689c0, 0xca68974),
    aod: (0xca685ec, 0xca68548), wrist: (0xca68798, 0xc931638),
    aod_hours: (0xca686a8, 0xca68618), wrist_hours: (0xca68860, 0xca687c8),
    vibration: (0x3c3cfa98, 0xca73910), mute: (0x3c49761c, 0xca73978),
    switches: (0xc860774, 0xc8604c8), toggles: (0xcb93954, 0xcb93934, 0xc8bc198),
    sunlight: 0xc932710, screenshot: (0xcb93a24, 0xcb939fc), gesture: (0xc9308d0, 0xc9307bc),
    quiet: QuietPolicy::Manual { state: 0x3c49488d, set: 0xca46b18 },
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static P65GL_3_200_085: Bindings = Services {
    base: Bindings::new(0x3c4768bc, 0x3c478bc0, Display::new(0xca02478, 0xca024e0, 0xca01d14, 0xca01e30, 0xca0202c, 0xca01d8c), 0xc8e729c, 0xc4b21b4, 0xca885e8),
    dimmer: (0xca01788, 0xca01734), auto: (0xca01c7c, 0xca01c30), level: (0xca01cfc, 0xca01ca4),
    double_tap: (0xca01b9c, 0xca01af8), palm: (0xca01c18, 0xca01bcc),
    aod: (0xca01844, 0xca017a0), wrist: (0xca019f0, 0xc8d2788),
    aod_hours: (0xca01900, 0xca01870), wrist_hours: (0xca01ab8, 0xca01a20),
    vibration: (0x3c3bf480, 0xca0b390), mute: (0x3c4799dc, 0xca0b3f8),
    switches: (0xc82d368, 0xc82d258), toggles: (0xca88cac, 0xca88c8c, 0xc8ab0a0),
    sunlight: 0xc8d3690, screenshot: (0xca88d7c, 0xca88d54), gesture: (0xc8d19c0, 0xc8d18ac),
    quiet: QuietPolicy::Schedule { state: 0x3c476dd2, set: 0xc9def20, hours: 0x3c3bf038 },
}.bind();

#[rustfmt::skip]
pub(in crate::guest) static P65GL_3_200_087: Bindings = Services {
    base: Bindings::new(0x3c4768c4, 0x3c478bc8, Display::new(0xca02490, 0xca024f8, 0xca01d2c, 0xca01e48, 0xca02044, 0xca01da4), 0xc8e72b4, 0xc4b21b4, 0xca88600),
    dimmer: (0xca017a0, 0xca0174c), auto: (0xca01c94, 0xca01c48), level: (0xca01d14, 0xca01cbc),
    double_tap: (0xca01bb4, 0xca01b10), palm: (0xca01c30, 0xca01be4),
    aod: (0xca0185c, 0xca017b8), wrist: (0xca01a08, 0xc8d27a0),
    aod_hours: (0xca01918, 0xca01888), wrist_hours: (0xca01ad0, 0xca01a38),
    vibration: (0x3c3bf480, 0xca0b3a8), mute: (0x3c4799e4, 0xca0b410),
    switches: (0xc818d20, 0xc818c10), toggles: (0xca88cc4, 0xca88ca4, 0xc8ab0b8),
    sunlight: 0xc8d36a8, screenshot: (0xca88d94, 0xca88d6c), gesture: (0xc8d19d8, 0xc8d18c4),
    quiet: QuietPolicy::Schedule { state: 0x3c476dda, set: 0xc9def38, hours: 0x3c3bf038 },
}.bind();
