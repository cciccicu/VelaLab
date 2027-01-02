//! Fixed, validated system preferences on the firmware's own event loop.
use crate::{
    Firmware, Packet,
    preferences::{COMMIT_NO_REPLY, DAY, Domain, HOME_DELAYS, Key, MANUAL_IF_UNSET, Method},
    wire::{DEBUG, HEADER, Op},
};
const READ: u32 = 0x00ff_ffff;

// The firmware keeps the automatic flag directly after the duration.
// Automatic uses a 10 s ceiling. Turning it off can otherwise leave an old
// manual setting on disk when the in-memory duration was already 10 s.
unsafe fn adaptive_dimmer(
    fw: &Firmware,
    source: *const u32,
    value: u32,
    apply: impl Fn(u32, u32),
) -> u32 {
    unsafe {
        let automatic = source.add(1).cast::<u8>();
        if value != READ {
            let auto = value == 0;
            let redundant =
                !auto && automatic.read_volatile() != 0 && source.read_volatile() == value;
            apply(if auto { 10000 } else { value }, u32::from(auto));
            if redundant && let Some(publish) = fw.preferences.republish {
                publish(
                    Key::ScreenTimeout
                        .property(Domain::AdaptiveDimmer)
                        .as_ptr()
                        .cast(),
                    value,
                );
            }
        }
        if automatic.read_volatile() != 0 {
            0
        } else {
            source.read_volatile()
        }
    }
}

// Stock getters copy two 44-byte struct tm values. Preserve date fields.
// Setters consume local hours and minutes, with no conversion through UTC.
fn window(
    value: u32,
    get: impl Fn(*mut i32, *mut i32),
    set: Option<crate::preferences::Times>,
) -> u32 {
    let mut start = [0i32; 11];
    let mut end = [0i32; 11];
    get(start.as_mut_ptr(), end.as_mut_ptr());
    if value != READ
        && let Some(set) = set
    {
        for (tm, minutes) in [(&mut start, value / DAY), (&mut end, value % DAY)] {
            tm[1] = (minutes % 60) as i32;
            tm[2] = (minutes / 60) as i32;
        }
        unsafe { set(start.as_mut_ptr(), end.as_mut_ptr()) };
        get(start.as_mut_ptr(), end.as_mut_ptr());
    }
    let minutes = |tm: [i32; 11]| tm[2] as u32 * 60 + tm[1] as u32;
    minutes(start) * DAY + minutes(end)
}

pub(super) fn apply(fw: &Firmware, index: usize, value: u32) -> u32 {
    let key = Key::ALL[index];
    let control = &fw.preferences.accessors[index];
    unsafe {
        match control.method {
            Method::Scalar(get, set) => {
                if value != READ {
                    set(value);
                }
                get()
            }
            Method::CachedWord(source, set) if control.domain == Domain::AdaptiveDimmer => {
                adaptive_dimmer(fw, source, value, |duration, auto| {
                    set(duration);
                    fw.preferences.auto_set.unwrap()(auto);
                })
            }
            Method::Timeout(source, set) => {
                adaptive_dimmer(fw, source, value, |duration, auto| set(0, duration, auto))
            }
            Method::CachedWord(source, set) => {
                if value != READ {
                    set(value);
                }
                source.read_volatile()
            }
            Method::DialPreset(get, set) => {
                // The settings page serializes the decimal selector into a
                // zero-filled 32-byte blob. The dial timer reads this record
                // independently of the screen service's millisecond cache.
                let name = key.property(control.domain).as_ptr().cast();
                let mut buf = [0u8; 32];
                if value != READ {
                    let Some(index) = HOME_DELAYS.iter().position(|v| *v == value) else {
                        return (-22i32) as u32;
                    };
                    if let Some(set_delay) = fw.preferences.set_home_delay {
                        set_delay(value);
                    }
                    buf[0] = b'0' + index as u8;
                    let rc = set(name, buf.as_ptr(), 32);
                    if rc < 0 {
                        return rc as u32;
                    }
                    buf.fill(0);
                }
                let n = get(name, buf.as_mut_ptr(), 32);
                if n == 0 {
                    return HOME_DELAYS[0];
                }
                if n < 0 {
                    return n as u32;
                }
                match buf {
                    [digit @ b'0'..=b'2', 0, ..] => HOME_DELAYS[(digit - b'0') as usize],
                    _ => (-5i32) as u32,
                }
            }
            Method::ReadWord(source) => source.read_volatile(),
            Method::OptionSwitch(source, set) => {
                if value != READ {
                    set(core::ptr::null_mut(), value);
                }
                u32::from(source.read_volatile())
            }
            Method::ReadByte(source) => u32::from(source.read_volatile()),
            Method::SplitSwitch(source, disable) => {
                match value {
                    READ => (),
                    0 => disable(0),
                    _ => fw.preferences.enable_all_day.unwrap()(),
                }
                u32::from(source.read_volatile())
            }
            Method::PackedWindow(source, set) => {
                let packed = source.read_volatile();
                // -1 is the stock unconfigured state. There is no previous
                // date or weekday to preserve in these four one-byte fields.
                if packed == u32::MAX && value == READ {
                    return u32::MAX;
                }
                let unpack = |a: *mut i32, b: *mut i32| {
                    let [ah, am, bh, bm] = source.read_volatile().to_be_bytes();
                    a.add(2).write(ah.into());
                    a.add(1).write(am.into());
                    b.add(2).write(bh.into());
                    b.add(1).write(bm.into());
                };
                window(value, unpack, set)
            }
            Method::CachedByte(source, set) => {
                if value != READ {
                    set(value);
                }
                u32::from(source.read_volatile())
            }
            Method::Window(get, set) => window(value, |a, b| get(a, b), Some(set)),
            Method::CachedWindow(source, set) => window(
                value,
                |a, b| {
                    for i in 0..11 {
                        a.add(i).write(source.add(i).read_volatile() as i32);
                        b.add(i).write(source.add(11 + i).read_volatile() as i32);
                    }
                },
                set,
            ),
            Method::CachedWindowRange(source, set) => {
                let mut range = [0i32; 22];
                let read = |range: &mut [i32; 22]| {
                    for i in 0..22 {
                        range[i] = source.add(i).read_volatile() as i32;
                    }
                };
                read(&mut range);
                if value != READ
                    && let Some(set) = set
                {
                    for (index, minutes) in [(0, value / DAY), (11, value % DAY)] {
                        range[index + 1] = (minutes % 60) as i32;
                        range[index + 2] = (minutes / 60) as i32;
                    }
                    set(0, range.as_mut_ptr());
                    read(&mut range);
                }
                let minutes = |tm: &[i32]| tm[2] as u32 * 60 + tm[1] as u32;
                minutes(&range[..11]) * DAY + minutes(&range[11..])
            }
            Method::Indexed(access, selector) => {
                if value != READ {
                    access(selector, 1, value);
                }
                access(selector, 0, 0)
            }
            Method::SwitchCache(get, set) => {
                let id = key.switch_index().unwrap();
                if value != READ {
                    set(id, value);
                }
                get(id)
            }
            Method::Named(get, set) => {
                let name = key.property(control.domain).as_ptr().cast();
                if value != READ {
                    // Local change. Do not suppress the normal companion report.
                    set(name, value, 0);
                }
                get(name)
            }
            Method::Property(..) | Method::Toggle(..) => {
                let name = key.property(control.domain).as_ptr().cast();
                let (get, set, default_value, apply) = match control.method {
                    Method::Toggle(default, apply) => (
                        fw.preferences.get_bool.unwrap(),
                        fw.preferences.set_bool,
                        default,
                        apply,
                    ),
                    Method::Property(get, set) => {
                        let default = match key {
                            Key::WatchfaceEdit => 1,
                            Key::GnssMode => 2,
                            _ => 0,
                        };
                        (get, set, default, None)
                    }
                    _ => unreachable!(),
                };
                if let Some(set) = set
                    && value != READ
                {
                    let rc = set(name, value);
                    if rc < 0 {
                        return rc as u32;
                    }
                    // These settings pages send a no-payload notification
                    // after the property write. Other builds use a service
                    // setter which already publishes its own event.
                    if let Some(publish) = fw.preferences.publish {
                        match key {
                            Key::WatchfaceEdit => publish(0x0016_0002, 0, 1),
                            Key::ControlLabels => publish(9, 0, 1),
                            _ => (),
                        }
                    }
                }
                let current = get(name, default_value);
                if value != READ
                    && let Some(apply) = apply
                {
                    apply(current);
                }
                current
            }
            Method::Unsupported => unreachable!(),
        }
    }
}
pub(super) fn access(fw: &Firmware, packet: &mut Packet) -> Result<usize, i32> {
    if fw.flags & DEBUG == 0 {
        return Err(1);
    }
    let prefs = &fw.preferences;
    let index = packet.arg as usize;
    let key = Key::ALL.get(index).ok_or(22)?;
    let control = &prefs.accessors[index];
    if matches!(control.method, Method::Unsupported) {
        return Err(38);
    }
    let value = match packet.len as usize - HEADER {
        0 => READ,
        4 if !control.method.writable() => return Err(30),
        4 => {
            let value = u32::from_le_bytes(packet.data[..4].try_into().unwrap());
            if !control.domain.accepts(value) {
                return Err(22);
            }
            value
        }
        _ => return Err(22),
    };
    packet.arg = crate::dispatch::run(fw, Op::Preference, packet.arg, value)?;
    if matches!(
        control.method,
        Method::Property(..) | Method::Toggle(..) | Method::DialPreset(..)
    ) && (packet.arg as i32) < 0
    {
        // Some blob getters return EINVAL for a missing key. Confirm
        // absence separately. Never mask a failed write or a bad record.
        if value == READ
            && control.domain == Domain::DialDelay
            && matches!(packet.arg as i32, -2 | -22)
            && fw.property(key.property(control.domain), &mut packet.data)? == 0
        {
            packet.arg = HOME_DELAYS[0];
            packet.data[..4].fill(0);
            return Ok(4);
        }
        return Err((packet.arg as i32).saturating_neg());
    }
    // The system loop already returned a live value. A subsequent
    // property read has its own status and must not erase that value.
    let (status, data) = packet.data.split_at_mut(4);
    let (errno, size) = match published(fw, *key, control.domain, packet.arg, data) {
        Ok(n) => (0, n),
        Err(errno) => (errno, 0),
    };
    status.copy_from_slice(&errno.to_le_bytes());
    Ok(4 + size)
}

fn published(
    fw: &Firmware,
    key: Key,
    domain: Domain,
    live: u32,
    out: &mut [u8],
) -> Result<usize, i32> {
    if domain == Domain::DialDelay && fw.preferences.set_home_delay.is_some() {
        // On the dual-store variant, do not confirm publication until
        // the duration has caught up with the selected preset as well.
        let n = fw.property(key.property(Domain::HomeDelay), out)?;
        let published = match &out[..n] {
            b"10000" => HOME_DELAYS[0],
            b"120000" => HOME_DELAYS[1],
            b"600000" => HOME_DELAYS[2],
            _ => return Ok(0),
        };
        if published != live {
            return Ok(0);
        }
    }
    if domain == Domain::AdaptiveDimmer {
        let n = fw.property(c"persist.screen.auto_screen_timeout", out)?;
        match &out[..n] {
            // Do not publish a dormant duration as the active policy.
            b"1" => {
                out[0] = b'0';
                return Ok(1);
            }
            b"0" => {}
            // Both single and split setters can default to manual.
            // An unset flag on other firmware does not confirm a write.
            b"" if fw.preferences.flags & MANUAL_IF_UNSET != 0 => {}
            b"" => return Ok(0),
            _ => return Err(5),
        }
    }
    fw.property(key.property(domain), out)
}

// Explicitly request the same database-wide flush as property_commit().
// Some APs retain the kvdbd "C" transaction but link out the wrapper.
// Do not issue this while reading a setting or implicitly on shutdown.
pub(super) fn commit(fw: &Firmware, packet: &mut Packet) -> Result<usize, i32> {
    if fw.flags & DEBUG == 0 {
        return Err(1);
    }
    if packet.arg != 0 || packet.len as usize != HEADER {
        return Err(22);
    }
    let connect = fw.preferences.property_connect.ok_or(38)?;
    let fd = unsafe { connect() };
    if fd < 0 {
        return Err(5);
    }
    let io = &fw.imports;
    let mut status = [0u8; 4];
    let count = unsafe {
        if (io.write)(fd, b"C".as_ptr(), 1) == 1 {
            (io.read)(fd, status.as_mut_ptr(), status.len())
        } else {
            -1
        }
    };
    unsafe { (io.close)(fd) };
    if count == 0 && fw.preferences.flags & COMMIT_NO_REPLY != 0 {
        // The request was sent. EOF does not confirm a successful flush.
        packet.arg = 1;
        return Ok(0);
    }
    if count != 4 {
        return Err(5);
    }
    match i32::from_le_bytes(status) {
        0 => Ok(0),
        value if value < 0 => Err(value.saturating_neg()),
        _ => Err(5),
    }
}
