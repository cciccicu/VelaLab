//! A normal built-in sh on its own file table and stack. The service
//! uses only non-blocking ends of two private FIFOs. No UART is taken over.
use crate::{Firmware, Packet, abi::Imports, imports, ram, virtual_ms, wire::*};
use core::{
    ptr,
    sync::atomic::{AtomicI32, Ordering},
};

const INPUT: *const u8 = c"/dev/velalab.in".as_ptr().cast();
const OUTPUT: *const u8 = c"/dev/velalab.out".as_ptr().cast();
const RD: i32 = 1;
const WR: i32 = 2;
const NONBLOCK: i32 = 64;
const CLOEXEC: i32 = 1024;
const F_SETFD: i32 = 8;
const FD_CLOEXEC: i32 = 1;
const AGAIN: i32 = 11;
const EOF: u32 = 1 << 31;
const STARTING: i32 = 0;
const ATTACHED: i32 = 1;
const CANCELLED: i32 = 2;
const ABORTED: i32 = 3;

fn ready() -> *const AtomicI32 {
    ram(0x5400) as _
}

// Do not recycle either FIFO while a delayed child might still open it.
// Only the child that wins the handoff is allowed to invoke sh.
fn attach(result: i32) -> bool {
    let state = unsafe { &*ready() };
    if state
        .compare_exchange(STARTING, result, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        true
    } else {
        state.store(ABORTED, Ordering::Release);
        false
    }
}
type Result<T> = core::result::Result<T, i32>;

pub(super) struct Terminal {
    id: u32,
    last: u32,
    input: i32,
    output: i32,
}

extern "C" fn shell(argc: i32, argv: *mut *mut u8) -> i32 {
    let fw = unsafe { &(*imports()).imports };
    for (fd, name, flags) in [(0, INPUT, RD), (1, OUTPUT, WR), (2, OUTPUT, WR)] {
        if fw.fcntl.is_none() {
            unsafe { (fw.close)(fd) };
        }
        let actual = unsafe { (fw.open)(name, flags, 0) };
        if actual != fd {
            let err = if actual < 0 { fw.error() } else { 5 };
            attach(-err);
            return 1;
        }
    }
    if !attach(ATTACHED) {
        return 1;
    }
    unsafe { (fw.sh)(argc, argv) }
}

impl Terminal {
    fn close(self, fw: &Imports) {
        unsafe {
            if self.input >= 0 {
                (fw.close)(self.input);
            }
            if self.output >= 0 {
                (fw.close)(self.output);
            }
            (fw.unlink)(INPUT);
            (fw.unlink)(OUTPUT);
        }
    }

    fn start(firmware: &Firmware, id: u32, cmd: &[u8]) -> Result<(Self, u32)> {
        let fw = &firmware.imports;
        let args = [c"-c".as_ptr().cast(), cmd.as_ptr(), ptr::null()];
        let params = if cmd.is_empty() {
            ptr::null()
        } else {
            let line = cmd.strip_suffix(&[0]).ok_or(22)?;
            if line.is_empty() || line.len() > 1024 || line.contains(&0) {
                return Err(22);
            }
            args.as_ptr()
        };
        // This task has its own file table. On firmware that warns and
        // dumps a stack on close(0..2), avoid inheriting them in sh.
        if let Some(fcntl) = fw.fcntl {
            for fd in 0..3 {
                fw.check(unsafe { fcntl(fd, F_SETFD, FD_CLOEXEC) })?;
            }
        }
        fw.check(unsafe { (fw.mkfifo)(INPUT, 0o600) })?;
        if let Err(e) = fw.check(unsafe { (fw.mkfifo)(OUTPUT, 0o600) }) {
            unsafe { (fw.unlink)(INPUT) };
            return Err(e);
        }
        let mut t = Self {
            id,
            input: -1,
            output: -1,
            last: virtual_ms(),
        };
        let result = (|| {
            t.input =
                fw.check(unsafe { (fw.open)(INPUT, RD | WR | NONBLOCK | CLOEXEC, 0) })? as i32;
            t.output = fw.check(unsafe { (fw.open)(OUTPUT, RD | NONBLOCK | CLOEXEC, 0) })? as i32;
            // NuttX copies the argument strings into the new stack before
            // returning. A command can sleep or exit without owning the frame.
            unsafe { (*ready()).store(STARTING, Ordering::Release) };
            let pid = unsafe {
                fw.task.start(
                    c"sh".as_ptr().cast(),
                    firmware.priority as u8 - 1,
                    ptr::null_mut(),
                    8192,
                    shell,
                    params,
                )
            };
            if pid <= 0 {
                return Err((-pid).max(1));
            }
            Ok(pid as u32)
        })();
        match result {
            Ok(pid) => Ok((t, pid)),
            Err(e) => {
                t.close(fw);
                Err(e)
            }
        }
    }

    fn io(&self, fw: &Imports, packet: &mut Packet) -> Result<usize> {
        packet.arg = 0;
        match unsafe { (*ready()).load(Ordering::Acquire) } {
            STARTING => return Ok(0),
            CANCELLED | ABORTED => return Err(3),
            ATTACHED => (),
            e => return Err(-e),
        }
        let n = packet.len as usize - HEADER;
        if n > 0 {
            match fw.check(unsafe { (fw.write)(self.input, packet.data.as_ptr(), n) }) {
                Ok(written) => packet.arg = written as u32,
                Err(AGAIN) => (),
                Err(e) => return Err(e),
            }
        }
        match fw
            .check(unsafe { (fw.read)(self.output, packet.data.as_mut_ptr(), packet.data.len()) })
        {
            Ok(0) => {
                packet.arg |= EOF;
                Ok(0)
            }
            Err(AGAIN) => Ok(0),
            other => other,
        }
    }
}

fn release(fw: &Imports, current: &mut Option<Terminal>) {
    let state = unsafe { &*ready() };
    match state.compare_exchange(STARTING, CANCELLED, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) | Err(CANCELLED) => (),
        Err(_) => current.take().unwrap().close(fw),
    }
}

pub(super) fn expire(fw: &Imports, current: &mut Option<Terminal>) {
    if current.as_ref().is_some_and(|s| {
        virtual_ms().wrapping_sub(s.last) > 30_000
            || unsafe { (*ready()).load(Ordering::Acquire) } == ABORTED
    }) {
        release(fw, current);
    }
}

pub(super) fn handle(
    firmware: &Firmware,
    current: &mut Option<Terminal>,
    packet: &mut Packet,
) -> Result<usize> {
    if firmware.flags & DEBUG == 0 {
        return Err(13);
    }
    let fw = &firmware.imports;
    if packet.op == Op::ShellOpen as u32 {
        if current.is_some() {
            return Err(16);
        }
        let n = packet.len as usize - HEADER;
        let (term, pid) = Terminal::start(firmware, packet.arg, &packet.data[..n])?;
        *current = Some(term);
        packet.arg = pid;
        return Ok(0);
    }
    let term = current.as_mut().filter(|t| t.id == packet.arg).ok_or(3)?;
    term.last = virtual_ms();
    let result = if packet.op == Op::ShellClose as u32 {
        packet.arg = EOF;
        Ok(0)
    } else {
        term.io(fw, packet)
    };
    if result.is_err() || packet.arg & EOF != 0 {
        release(fw, current);
    }
    result
}
