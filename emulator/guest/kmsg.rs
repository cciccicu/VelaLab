//! Only for ramlog variants with a separate cursor per open. Keep it for
//! one snapshot, across frames only. Never flush the log or wait for data.
use crate::{Packet, abi::Imports, virtual_ms};

pub(super) struct Reader {
    fd: i32,
    next: u32,
    last: u32,
}

pub(super) fn expire(fw: &Imports, current: &mut Option<Reader>) {
    if current
        .as_ref()
        .is_some_and(|r| virtual_ms().wrapping_sub(r.last) > 3000)
    {
        unsafe { (fw.close)(current.take().unwrap().fd) };
    }
}

pub(super) fn read(
    fw: &Imports,
    current: &mut Option<Reader>,
    packet: &mut Packet,
) -> Result<usize, i32> {
    const RDONLY: i32 = 1;
    const NONBLOCK: i32 = 64;
    const CLOEXEC: i32 = 1024;
    const NOFOLLOW: i32 = 4096;
    let fd = if packet.arg == 0 {
        if let Some(r) = current.take() {
            fw.check(unsafe { (fw.close)(r.fd) })?;
        }
        fw.check(unsafe {
            (fw.open)(
                c"/dev/kmsg".as_ptr().cast(),
                RDONLY | NONBLOCK | CLOEXEC | NOFOLLOW,
                0,
            )
        })? as i32
    } else {
        if current.as_ref().map(|r| r.next) != Some(packet.arg) {
            return Err(3);
        }
        current.take().unwrap().fd
    };
    let result = fw.check(unsafe { (fw.read)(fd, packet.data.as_mut_ptr(), packet.data.len()) });
    if matches!(result,Ok(n) if n == packet.data.len()) {
        packet.arg = packet.id.max(1);
        *current = Some(Reader {
            fd,
            next: packet.arg,
            last: virtual_ms(),
        });
        return result;
    }
    packet.arg = 0;
    let closed = fw.check(unsafe { (fw.close)(fd) });
    match result {
        Ok(n) => closed.map(|_| n),
        Err(11) => closed.map(|_| 0),
        Err(e) => Err(e),
    }
}
