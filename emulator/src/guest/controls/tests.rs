use super::*;
use crate::guest::profile::profile;
use std::time::Duration;

#[test]
fn back_to_dial_is_separate_from_dimming() -> Result<()> {
    for delay in [10_000, 120_000, 600_000] {
        assert!(Domain::HomeDelay.accepts(delay));
    }
    for delay in [0, 5_000, 20_000, 60_000, 600_001] {
        assert!(!Domain::HomeDelay.accepts(delay));
    }
    let round = bindings(profile("q63", "4.101.020")?, DEBUG);
    let watch = bindings(profile("p62", "4.103.055")?, DEBUG);
    let band = bindings(profile("q66", "4.100.179")?, DEBUG);
    let get = |b: &Bindings, key: Key| b.accessors[key as usize].method;
    assert!(matches!(
        get(&round, Key::ControlLabels),
        Method::CachedByte(..)
    ));
    assert!(matches!(
        get(&watch, Key::ControlLabels),
        Method::Toggle(0, None)
    ));
    assert!(matches!(
        get(&watch, Key::CrownSide),
        Method::OptionSwitch(..)
    ));
    assert!(
        matches!(get(&watch, Key::ReturnHome), Method::CachedWord(source, _) if source == watch.screen_loop + 0xdc)
    );
    assert!(matches!(
        get(&round, Key::ReturnHome),
        Method::DialPreset(..)
    ));
    assert!(round.set_home_delay.is_some());
    assert_eq!(
        property_value(Domain::DialDelay, &format!("31{}", "0".repeat(62)))?,
        120_000
    );
    for text in ["31", "0", "120000"] {
        assert!(property_value(Domain::DialDelay, text).is_err());
    }
    assert_eq!(
        property_value(Domain::DialDelay, &format!("32{}", "0".repeat(62)))?,
        600_000
    );
    assert!(matches!(get(&band, Key::ReturnHome), Method::ReadWord(_)));
    assert!(get(&band, Key::VibrateLauncher).writable());
    for row in [round, watch, band] {
        assert!(!get(&row, Key::SingleTap).writable());
    }
    Ok(())
}

/// Compare profile coverage offline, including versions which share an AP.
#[test]
#[ignore = "print the compiled catalog without starting an emulator"]
fn firmware_settings_catalog() -> Result<()> {
    for board in crate::model::registered() {
        for fw in board.versions {
            let p = profile(board.board, fw.version)?;
            for setting in bindings(p, DEBUG).descriptors() {
                let Descriptor {
                    key,
                    domain,
                    writable,
                } = setting;
                let access = if writable { "rw" } else { "ro" };
                println!(
                    "{}@{}\t{key:?}\t{domain:?}\t{access}\t{}",
                    board.board,
                    fw.version,
                    key.property(domain).to_str()?
                );
            }
        }
    }
    Ok(())
}

/// Read every supported value without touching the active settings.
#[tokio::test]
#[ignore = "reads a running VELALAB_TEST_DEVICE with Guest Tools and debug enabled"]
async fn native_settings_list() -> Result<()> {
    let host = crate::Host::new("", "", velalab_paths::instances()?);
    let session = host
        .device(&std::env::var("VELALAB_TEST_DEVICE")?)?
        .session()?;
    let settings = session.settings();
    for descriptor in session.device().settings_catalog()?.entries {
        let current = settings.read(descriptor.key).await?;
        println!("{current:?} writable={}", descriptor.writable);
    }
    Ok(())
}

async fn display_change() -> Result<(crate::Session, Setting)> {
    let host = crate::Host::new("", "", velalab_paths::instances()?);
    let session = host
        .device(&std::env::var("VELALAB_TEST_DEVICE")?)?
        .session()?;
    let settings = session.settings();
    let initial = settings.read(Key::ScreenTimeout).await?;
    let ten = Setting::ScreenTimeout(settings::ScreenTimeout::Milliseconds(10_000));
    let wanted = if initial.live? == Some(ten) {
        Setting::ScreenTimeout(settings::ScreenTimeout::Milliseconds(20_000))
    } else {
        ten
    };
    Ok((session, wanted))
}

/// Opt in on a disposable instance. Change one setting only, and
/// leave it in place for an independent restart check.
#[tokio::test]
#[ignore = "writes a running VELALAB_TEST_DEVICE and commits its pending property changes"]
async fn native_display_roundtrip() -> Result<()> {
    let (session, wanted) = display_change().await?;
    write_and_commit(&session, wanted).await
}

#[tokio::test]
#[ignore = "changes the screen timeout on a running VELALAB_TEST_DEVICE"]
async fn publication_wait_owns_its_mailbox_deadline() -> Result<()> {
    let (session, wanted) = display_change().await?;
    let settings = session.settings();
    let receipt = settings.write(wanted).await?;
    let held = session.guest().await?;
    let short = settings
        .wait_published(&receipt, Duration::from_millis(30))
        .await
        .unwrap_err();
    assert_eq!(short.last.live, receipt.observed.live);
    assert_eq!(short.last.published, receipt.observed.published);

    // The same pending observation survives a full interactive slot wait.
    // Drop the competing connection, then finish without another write.
    let wait = settings.wait_published(&receipt, Duration::from_secs(35));
    tokio::pin!(wait);
    let hold = super::super::SLOT_WAIT + Duration::from_millis(250);
    assert!(tokio::time::timeout(hold, &mut wait).await.is_err());
    drop(held);
    assert!(wait.await?.matches(wanted));
    Ok(())
}

async fn write_and_commit(session: &crate::Session, wanted: Setting) -> Result<()> {
    let settings = session.settings();
    let first = settings.write(wanted).await?;
    println!("Immediate {first:?}");
    let published = settings
        .wait_published(&first, Duration::from_secs(35))
        .await?;
    assert!(published.matches(wanted));
    println!("Published {published:?}");
    if session.device().settings_catalog()?.can_commit {
        let commit = settings.commit().await?;
        println!("Commit {commit:?}");
    } else {
        println!("Explicit commit unavailable. Only publication has been verified.");
    }
    Ok(())
}

/// Use a key printed by native_settings_list and a value from its domain.
#[tokio::test]
#[ignore = "writes one named preference on a disposable VELALAB_TEST_DEVICE"]
async fn native_preference() -> Result<()> {
    let selection = std::env::var("VELALAB_TEST_PREFERENCE")?;
    let (name, value) = selection.split_once('=').context("expected Key=value")?;
    let key = Key::ALL
        .iter()
        .copied()
        .find(|key| format!("{key:?}") == name)
        .context("unknown preference")?;
    let wanted = value.parse::<u32>()?;
    let host = crate::Host::new("", "", velalab_paths::instances()?);
    let session = host
        .device(&std::env::var("VELALAB_TEST_DEVICE")?)?
        .session()?;
    let domain = session.preference_bindings()?.accessors[key as usize].domain;
    ensure!(domain.accepts(wanted), "invalid value");
    let wanted = Setting::decode(key, wanted);
    let settings = session.settings();
    let before = settings.read(key).await?;
    println!("Before {before:?}");
    if before.live? == Some(wanted) {
        println!("Already active. No write or commit attempted.");
        return Ok(());
    }
    write_and_commit(&session, wanted).await
}

#[test]
fn notification_selectors_and_publication_formats() -> Result<()> {
    let controls =
        |board, version| -> Result<Bindings> { Ok(bindings(profile(board, version)?, DEBUG)) };
    let old = controls("n62", "4.8.0")?;
    let band = controls("o66", "3.1.33")?;
    let cached = controls("n67", "3.1.190")?;
    assert!(matches!(
        old.accessors[Key::NotifyLockedPhone as usize].method,
        Method::Indexed(_, 1)
    ));
    assert!(matches!(
        band.accessors[Key::NotifyLockedPhone as usize].method,
        Method::Indexed(_, 2)
    ));
    assert!(matches!(
        band.accessors[Key::NotifyWristDrop as usize].method,
        Method::Indexed(_, 1)
    ));
    for (key, entry) in Key::ALL.iter().copied().zip(cached.accessors) {
        assert_eq!(
            key.switch_index().is_some(),
            matches!(entry.method, Method::SwitchCache(..))
        );
    }
    assert_eq!(property_value(Domain::Boolean, "true")?, 1);
    assert!(property_value(Domain::Boolean, "1").is_err());
    assert_eq!(property_value(Domain::Switch, "1")?, 1);
    assert!(property_value(Domain::Switch, "2").is_err());
    Ok(())
}

#[test]
fn distinguish_manual_rule_and_quiet_schedule() -> Result<()> {
    let new = bindings(profile("n66", "3.1.32")?, DEBUG);
    let old = bindings(profile("n62", "4.8.0")?, DEBUG);
    let gl = bindings(profile("n67gl", "2.1.59")?, DEBUG);
    assert!(new.accessors[Key::ManualDnd as usize].method.writable());
    assert!(!new.accessors[Key::QuietEnabled as usize].method.writable());
    assert!(!old.accessors[Key::ManualDnd as usize].method.writable());
    assert!(matches!(
        old.accessors[Key::QuietEnabled as usize].method,
        Method::SplitSwitch(..)
    ));
    assert!(matches!(
        gl.accessors[Key::QuietEnabled as usize].method,
        Method::CachedByte(..)
    ));
    assert!(!gl.accessors[Key::QuietAllDay as usize].method.writable());
    let domain = old.accessors[Key::QuietHours as usize].domain;
    assert_eq!(
        property_value(domain, &0x160f071e_u32.to_string())?,
        (22 * 60 + 15) * DAY + 7 * 60 + 30
    );
    assert!(!domain.accepts(300 * DAY + 300));
    assert!(!domain.accepts(u32::MAX));
    Ok(())
}

#[test]
fn boolean_defaults_and_display_updates_belong_to_the_firmware() -> Result<()> {
    let get = |board, version, key: Key| -> Result<Accessor> {
        Ok(bindings(profile(board, version)?, DEBUG).accessors[key as usize])
    };
    let watch = get("p65", "3.100.043", Key::Sunlight)?;
    assert!(matches!(watch.method, Method::Toggle(0, Some(_))));
    assert_eq!(
        Key::Sunlight.property(watch.domain),
        c"persist.sunshine_mode"
    );
    let band = get("q66", "4.100.179", Key::Sunlight)?;
    assert!(matches!(band.method, Method::Toggle(1, None)));
    assert_eq!(
        Key::Sunlight.property(band.domain),
        c"persist.brightness_sunshine_state"
    );
    for item in [band, watch] {
        assert!(item.domain.accepts(0) && item.domain.accepts(1));
        assert!(!item.domain.accepts(2));
        assert!(property_value(item.domain, "1").is_err());
        assert_eq!(property_value(item.domain, "true")?, 1);
    }
    let capture = get("p65gl", "3.200.085", Key::Screenshot)?;
    assert_eq!(capture.domain, Domain::Switch);
    assert_eq!(
        Key::Screenshot.property(capture.domain),
        c"persist.preferrence_screenshot"
    );
    assert!(matches!(capture.method, Method::Property(_, Some(_))));
    Ok(())
}

#[test]
fn gestures_and_receiver_policy_depend_on_the_service() -> Result<()> {
    let band = bindings(profile("n66", "3.1.32")?, DEBUG);
    assert!(band.publish.is_some());
    assert!(matches!(
        band.accessors[Key::SlideUp as usize].method,
        Method::CachedByte(a, _) if a == band.screen_loop + 0xd1
    ));
    assert!(matches!(
        band.accessors[Key::QuickGesture as usize].method,
        Method::Scalar(..)
    ));
    let next = bindings(profile("o66", "3.1.33")?, DEBUG);
    assert!(matches!(
        next.accessors[Key::QuickGesture as usize].method,
        Method::Property(get, None) if Some(get) == next.get_bool
    ));
    let vibration = Key::VibrationMode as usize;
    assert!(!band.accessors[vibration].domain.accepts(2));
    assert!(next.accessors[vibration].domain.accepts(2));
    let global = bindings(profile("n67gl", "2.1.59")?, DEBUG);
    assert!(matches!(
        global.accessors[Key::WatchfaceEdit as usize].method,
        Method::Property(_, None)
    ));
    for version in ["4.100.179", "4.100.211"] {
        let recent = bindings(profile("q66", version)?, DEBUG);
        assert!(recent.publish.is_none());
        assert!(
            recent.accessors[Key::WatchfaceEdit as usize]
                .method
                .writable()
        );
        assert!(
            !recent.accessors[Key::QuickGesture as usize]
                .method
                .writable()
        );
    }
    let watch = bindings(profile("q63", "4.101.020")?, DEBUG);
    assert!(!watch.accessors[Key::SlideUp as usize].method.writable());
    let mode = watch.accessors[Key::GnssMode as usize];
    assert!(matches!(mode.method, Method::Property(_, Some(_))));
    assert!(mode.domain.accepts(2));
    assert!(!mode.domain.accepts(3));
    assert!(matches!(
        band.accessors[Key::GnssMode as usize].method,
        Method::Unsupported
    ));
    Ok(())
}

#[test]
fn adaptive_timeout_uses_the_firmware_default_only_if_known() -> Result<()> {
    use crate::guest::preferences::MANUAL_IF_UNSET;
    for (board, version, manual) in [
        ("p62", "4.103.055", true),
        ("p62lte", "4.113.071", true),
        ("q63", "4.101.020", false),
        ("q66", "4.100.179", false),
    ] {
        let p = profile(board, version)?;
        let flags = bindings(p, DEBUG).words().nth(5).unwrap();
        assert_eq!(flags & MANUAL_IF_UNSET != 0, manual, "{board}@{version}");
    }
    Ok(())
}

#[test]
fn adaptive_timer_and_commit_are_independent() -> Result<()> {
    let watch = bindings(profile("p62", "4.103.055")?, DEBUG);
    assert_eq!(watch.property_connect, 0);
    assert!(matches!(
        watch.accessors[Key::ScreenTimeout as usize].method,
        Method::Timeout(..)
    ));
    let band = bindings(profile("q66", "4.100.179")?, DEBUG);
    assert_ne!(band.property_connect, 0);
    assert!(matches!(
        band.timeout,
        TimeoutPolicy::Split {
            republish: None,
            ..
        }
    ));
    Ok(())
}

#[test]
fn publication_is_distinct_from_the_live_value() {
    let timeout = |ms| Setting::ScreenTimeout(settings::ScreenTimeout::Milliseconds(ms));
    let observe = |errno: i32, text: &[u8]| {
        let result = crate::guest::Reply {
            arg: 10000,
            data: [&errno.to_le_bytes()[..], text].concat(),
        };
        SettingReading::from_reply(Key::ScreenTimeout, Domain::Dimmer4800, &result)
    };
    let old = observe(0, b"4800");
    assert!(!old.matches(timeout(10000)));
    assert!(!old.matches(timeout(4800)));
    assert!(observe(0, b"10000").matches(timeout(10000)));
    assert_eq!(observe(0, b"").published, Ok(None));
    let failed = observe(5, b"");
    assert_eq!(failed.live, Ok(Some(timeout(10000))));
    assert_eq!(
        failed.published.unwrap_err().code,
        crate::ErrorCode::ReadbackFailed
    );
    assert_eq!(
        property_value(Domain::Window, "1970389262925869").unwrap(),
        435 * DAY + 1365
    );
}

#[test]
fn domains_and_names() {
    for (index, key) in Key::ALL.iter().copied().enumerate() {
        assert_eq!(key as usize, index);
        assert!(
            key.property(Domain::Switch)
                .to_bytes()
                .starts_with(b"persist.")
        );
    }
    assert!(!Domain::Dimmer4800.accepts(14800));
    assert!(Domain::Dimmer4800.accepts(60000));
    assert!(Domain::AdaptiveDimmer.accepts(0));
    assert!(!Domain::Dimmer5000.accepts(0));
    assert!(!Domain::Dimmer5000.accepts(4800));
    assert!(!Domain::Dimmer4800.accepts(5000));
    assert!(!Domain::Brightness31.accepts(30));
    assert!(!Domain::Brightness31.accepts(256));
    assert!(Domain::Window.accepts(1320 * DAY + 300));
    assert!(!Domain::Window.accepts(300 * DAY + 300));
    assert!(!Domain::Window.accepts(DAY * DAY));
    assert!(!Domain::Switch.accepts(u32::MAX));
}

#[test]
fn only_debug_installs_complete_per_image_abis() -> Result<()> {
    use crate::guest::preferences::{COMMIT_NO_REPLY, MANUAL_IF_UNSET, WIDE_TOPIC};
    let code = |v| v != 0 && v & 1 == 0;
    for board in crate::model::registered() {
        for fw in board.versions {
            let p = profile(board.board, fw.version)?;
            let setup = bindings(p, super::super::wire::SETUP);
            assert!(bindings(p, 0).words().eq(setup.words()));
            assert!(setup.words().skip(7).all(|v| v == 0));
            assert_eq!(setup.property_connect, 0);
            assert!(setup.boot_session > setup.screen_loop);
            assert!(setup.boot_session.is_multiple_of(4));
            assert!(setup.mq_open != 0 && setup.mq_send != 0);
            let b = bindings(p, DEBUG);
            assert!(b.ui_loop != 0 && b.ui_loop.is_multiple_of(4));
            assert!(b.screen_loop != 0 && b.screen_loop.is_multiple_of(4));
            assert!(code(b.mq_open) && code(b.mq_send));
            assert!(
                code(b.property_connect)
                    || b.property_connect == 0 && b.flags & COMMIT_NO_REPLY == 0
            );
            assert_eq!(
                b.flags & !(COMMIT_NO_REPLY | WIDE_TOPIC | MANUAL_IF_UNSET),
                0
            );
            let adaptive =
                b.accessors[Key::ScreenTimeout as usize].domain == Domain::AdaptiveDimmer;
            if b.flags & MANUAL_IF_UNSET != 0 {
                assert!(adaptive);
                assert_eq!(setup.flags & MANUAL_IF_UNSET, 0);
            }
            let combined = matches!(
                b.accessors[Key::ScreenTimeout as usize].method,
                Method::Timeout(..)
            );
            match b.timeout {
                TimeoutPolicy::Manual => assert!(!adaptive && !combined),
                TimeoutPolicy::Split {
                    automatic,
                    republish,
                } => {
                    assert!(adaptive && !combined && code(automatic) && republish.is_none_or(code));
                }
                TimeoutPolicy::Combined { republish } => {
                    assert!(adaptive && combined && code(republish))
                }
            }
            assert!(b.publish.is_none_or(code));
            for item in b.accessors {
                assert_eq!(
                    item.domain == Domain::Unsupported,
                    matches!(item.method, Method::Unsupported)
                );
                match item.method {
                    Method::Unsupported => {}
                    Method::DialPreset(a, z)
                    | Method::Scalar(a, z)
                    | Method::Window(a, z)
                    | Method::SwitchCache(a, z)
                    | Method::Named(a, z) => assert!(code(a) && code(z)),
                    Method::Indexed(a, n) => assert!(code(a) && n <= 2),
                    Method::CachedWord(a, z) | Method::Timeout(a, z) => {
                        assert!(a.is_multiple_of(4) && a != 0 && code(z))
                    }
                    Method::CachedByte(a, z) | Method::OptionSwitch(a, z) => {
                        assert!(a != 0 && code(z))
                    }
                    Method::ReadWord(a) => {
                        assert!(a != 0 && a.is_multiple_of(4));
                        assert!(!item.method.writable());
                    }
                    Method::ReadByte(a) => {
                        assert_ne!(a, 0);
                        assert!(!item.method.writable());
                    }
                    Method::SplitSwitch(a, z) => {
                        assert!(a != 0 && code(z) && b.enable_all_day.is_some_and(code));
                    }
                    Method::CachedWindow(a, z)
                    | Method::CachedWindowRange(a, z)
                    | Method::PackedWindow(a, z) => {
                        assert!(a.is_multiple_of(4) && a != 0 && z.is_none_or(code));
                        assert_eq!(item.method.writable(), z.is_some());
                    }
                    Method::Toggle(default, apply) => {
                        assert!(default <= 1 && apply.is_none_or(code));
                        assert!(b.get_bool.is_some_and(code) && b.set_bool.is_some_and(code));
                        assert!(matches!(
                            item.domain,
                            Domain::Boolean | Domain::SunlightMode | Domain::FocusNotify
                        ));
                    }
                    Method::Property(a, z) => {
                        assert!(code(a) && z.is_none_or(code));
                        assert_eq!(item.method.writable(), z.is_some());
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn topic_and_commit_are_independent_of_screen_offsets() -> Result<()> {
    use crate::guest::preferences::{COMMIT_NO_REPLY, WIDE_TOPIC};
    let capsule = bindings(profile("n66", "3.1.32")?, DEBUG);
    let round = bindings(profile("q63", "4.101.020")?, DEBUG);
    assert_eq!(capsule.flags, COMMIT_NO_REPLY);
    assert_eq!(round.flags, WIDE_TOPIC);
    assert!(
        !capsule.accessors[Key::AlwaysOnHours as usize]
            .method
            .writable()
    );
    assert!(
        round.accessors[Key::AlwaysOnHours as usize]
            .method
            .writable()
    );
    for b in [capsule, round] {
        let words: Vec<u32> = b.words().collect();
        assert_eq!(&words[9..11], &[3, b.screen_loop + 0xd4]);
        assert_ne!(words[11] & 1, 0);
    }
    Ok(())
}

#[test]
fn import_layout() {
    let p = profile("p65", "3.100.043").unwrap();
    assert!(bindings(p, 0).words().skip(7).all(|v| v == 0));
    let words = bindings(p, DEBUG).words().collect::<Vec<_>>();
    assert_eq!(words.len(), 14 + 4 * Key::ALL.len());
    assert_eq!(
        &words[9..13],
        &[1, 0x0ca68531, 0x0ca684dd, Domain::Dimmer4800 as u32]
    );
    assert_eq!(words[9 + 4 * Key::WristHours as usize], 2);
}
