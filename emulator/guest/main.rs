//! The NuttX init script calls a short launcher. The service runs as its
//! own userspace task, without an application or radio dependency.
#![no_std]
#![no_main]

mod abi;
mod controls;
mod dispatch;
mod fs;
mod kmsg;
mod preferences;
mod settings;
mod shell;
mod wire;

use core::{
    mem::size_of_val,
    sync::atomic::{Ordering, compiler_fence},
};
use wire::*;

#[repr(C)]
struct Clock {
    seconds: i64,
    nanos: i32,
}

use abi::Firmware;

const _: () = assert!(size_of::<Firmware>() + 8 <= ROM_SIZE - ABI_OFFSET);

// ROPI code and all immutable data share one aligned 16 KiB window.
fn rom() -> usize {
    (&raw const BUILD_ID as usize) & !(ROM_SIZE - 1)
}

fn imports() -> *const Firmware {
    (rom() + ABI_OFFSET) as _
}

/// QEMU maps the 16 KiB mailbox, the register page and 8 KiB of work
/// RAM relative to this base. All addresses are immutable during a run.
fn ram(offset: usize) -> usize {
    unsafe { *((rom() + ROM_SIZE - 4) as *const usize) + offset }
}

fn doorbell() -> *mut u32 {
    ram(CAPACITY) as _
}

fn virtual_ms() -> u32 {
    unsafe { doorbell().add(2).read_volatile() }
}

#[used]
#[unsafe(link_section = ".build_id")]
static BUILD_ID: [u32; 2] = [MAGIC, ABI_TAG];

#[repr(C)]
struct Packet {
    len: u32,
    magic: u32,
    id: u32,
    op: u32,
    status: i32,
    arg: u32,
    data: [u8; CAPACITY - HEADER],
}

// Keep one named breakpoint per request even with size optimization and LTO.
#[inline(never)]
#[unsafe(no_mangle)]
fn velalab_dispatch(
    fw: &Firmware,
    packet: &mut Packet,
    count: u32,
    setup_errno: i32,
    state: &mut Service,
) -> Result<usize, i32> {
    if packet.op == Op::SystemReady as u32 {
        // A read-only loop barrier. Pairing, settings and log changes keep
        // their own authorization checks, including on a manual first boot.
        if packet.len as usize != wire::HEADER || packet.arg != 0 {
            return Err(22);
        }
        packet.arg = match dispatch::run(fw, Op::SystemReady, 0, 0) {
            // The phone can see page scan before the system task's
            // queues and timer loop are registered.
            Err(2 | 11) => 0,
            result => result?,
        };
        return Ok(0);
    }
    if let Ok(op @ (Op::Wake | Op::ScreenOff | Op::KeepAwake)) = Op::decode(packet.op) {
        if packet.len as usize != wire::HEADER || packet.arg > u32::from(op == Op::KeepAwake) {
            return Err(22);
        }
        let errno = dispatch::run(fw, op, packet.arg, 0)?;
        if errno != 0 {
            return Err(errno as i32);
        }
        return Ok(0);
    }
    if packet.op == Op::SetupConfirmation as u32 {
        return fw.setup_confirmation(packet, &mut state.confirmed);
    }
    if packet.op == Op::AppEvents as u32 {
        // Wait for an explicit request. Some products establish
        // their logging defaults *after* rcS. Preserve subsequent NSH edits.
        if fw.flags & SETUP == 0 {
            return Err(1);
        }
        if !state.app_events {
            fw.enable_app_events()?;
            state.app_events = true;
        }
        return Ok(0);
    }
    if packet.op == Op::SyncLog as u32 {
        // Same name, priority, stack and argv as "offline_log sync" in
        // the firmware. No shell, no arbitrary command and no waiting on
        // the writer. The host must still observe the actual events.
        let sync = fw.offline_log.ok_or(38)?;
        let argv = [c"sync".as_ptr().cast(), core::ptr::null()];
        let pid = unsafe {
            fw.imports.task.start(
                c"offline_log".as_ptr().cast(),
                100,
                core::ptr::null_mut(),
                4096,
                sync,
                argv.as_ptr(),
            )
        };
        return if pid > 0 { Ok(0) } else { Err((-pid).max(1)) };
    }
    if packet.op == Op::Kmsg as u32 {
        if fw.flags & INDEPENDENT_KMSG == 0 {
            return Err(38);
        }
        return kmsg::read(&fw.imports, &mut state.reader, packet);
    }
    if packet.op == Op::CommitPreferences as u32 {
        return controls::commit(fw, packet);
    }
    if packet.op == Op::AppPage as u32 || packet.op == Op::AppExit as u32 {
        if fw.flags & DEBUG == 0 {
            return Err(1);
        }
        let name = &packet.data[..packet.len as usize - HEADER];
        if packet.arg != 0 {
            return Err(22);
        }
        packet.arg = dispatch::app_page(fw, name, packet.op == Op::AppExit as u32)?;
        return Ok(0);
    }
    if packet.op == Op::Preference as u32 {
        return controls::access(fw, packet);
    }
    if packet.op == Op::ClockFormat as u32 {
        return fw.property(c"persist.system_time_format", &mut packet.data);
    }
    if packet.op == Op::Settings as u32 {
        return fw.preferences(packet, setup_errno);
    }
    if packet.op == Op::Info as u32 {
        let mut uptime = Clock {
            seconds: 0,
            nanos: 0,
        };
        if unsafe { (fw.imports.clock_gettime)(fw.realtime + 1, &mut uptime) } != 0 {
            return Err(5);
        }
        let mut rtc = Clock {
            seconds: 0,
            nanos: 0,
        };
        if unsafe { (fw.imports.clock_gettime)(fw.realtime, &mut rtc) } != 0 {
            return Err(5);
        }
        let info: [u32; INFO_WORDS] = [
            packet.arg,
            VERSION,
            fw.image,
            count,
            virtual_ms(),
            uptime.seconds as u32,
            uptime.nanos as u32,
            rtc.seconds as u32,
            (rtc.seconds >> 32) as u32,
            rtc.nanos as u32,
            ABI_TAG,
            state.started,
        ];
        for (slot, word) in packet.data.chunks_exact_mut(4).zip(info) {
            slot.copy_from_slice(&word.to_le_bytes());
        }
        return Ok(size_of_val(&info));
    }
    if matches!(
        Op::decode(packet.op)?,
        Op::ShellOpen | Op::ShellIo | Op::ShellClose
    ) {
        return shell::handle(fw, &mut state.terminal, packet);
    }
    fs::handle(fw, packet)
}

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn velalab() -> i32 {
    let header = imports().cast::<u32>();
    if unsafe {
        header.read() != MAGIC
            || header.add(1).read() != ABI_TAG
            || doorbell().read_volatile() != MAGIC
    } {
        return -1;
    }
    let fw = unsafe { &*imports() };
    // Request a 6 KiB stack. Use the dedicated extension RAM after the
    // scratch area when the task API takes an explicit stack address.
    // Keep the mailbox above its diagnostic shell and use the board's
    // verified FIFO priority, including while waiting for pairing.
    let pid = unsafe {
        fw.imports.task.start(
            c"velalab".as_ptr().cast(),
            fw.priority as u8,
            ram(0x5800) as *mut u8,
            6144,
            run,
            core::ptr::null(),
        )
    };
    if pid > 0 { 0 } else { -1 }
}

struct Service {
    started: u32,
    app_events: bool,
    confirmed: bool,
    terminal: Option<shell::Terminal>,
    reader: Option<kmsg::Reader>,
}

extern "C" fn run(_: i32, _: *mut *mut u8) -> i32 {
    let fw = unsafe { &*imports() };
    let mut count = 0u32;
    let mut state = Service {
        started: virtual_ms(),
        app_events: false,
        confirmed: false,
        terminal: None,
        reader: None,
    };
    dispatch::initialize(fw);
    let setup_errno = fw.initialize().err().unwrap_or(0);
    let mut active = 0u8;
    loop {
        shell::expire(&fw.imports, &mut state.terminal);
        kmsg::expire(&fw.imports, &mut state.reader);
        // Reading length claims a complete frame. Until reply the device
        // excludes other writers, even if the client drops its connection.
        let n = unsafe { doorbell().add(1).read_volatile() };
        if n != 0 {
            compiler_fence(Ordering::Acquire);
            let packet = unsafe { &mut *(ram(0) as *mut Packet) };
            let mut reply = 0;
            if (HEADER as u32..=CAPACITY as u32).contains(&n)
                && packet.len == n
                && packet.magic == MAGIC
            {
                count = count.wrapping_add(1);
                let size = match velalab_dispatch(fw, packet, count, setup_errno, &mut state) {
                    Ok(size) => {
                        packet.status = 0;
                        size
                    }
                    Err(errno) => {
                        packet.status = -errno;
                        0
                    }
                };
                reply = (HEADER + size) as u32;
                packet.len = reply;
                active = 10;
            }
            compiler_fence(Ordering::Release);
            unsafe { doorbell().add(1).write_volatile(reply) };
        }
        let delay = if active > 0 {
            active -= 1;
            1000
        } else {
            80000
        };
        unsafe { (fw.imports.usleep)(delay) };
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // A failing task must never busy-loop on the UI core.
    loop {
        unsafe { ((*imports()).imports.usleep)(1_000_000) };
    }
}
