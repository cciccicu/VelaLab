//! Publish a private data proxy event to the stock UI loop. Both libuv's
//! notification pipe and timer heap belong to the miwear task group.
//! Neither its file descriptors nor timer APIs are usable from this task.
use crate::{Firmware, imports, preferences::WIDE_TOPIC, ram, virtual_ms, wire::Op};
use core::{
    ptr,
    sync::atomic::{
        AtomicU32,
        Ordering::{AcqRel, Acquire, Release},
    },
};

// Firmware data proxy ABI. The topic has exactly one permanent subscriber,
// a built-in handler with no payload. Neither is linked into another list.
// The firmware owns the in-dispatch flag, but not this producer's storage.
#[repr(C)]
struct Link {
    prev: *mut Link,
    next: *mut Link,
}

#[repr(C)]
struct Topic<const N: usize> {
    link: Link,
    descriptor: [u32; N],
    flags: u32,
    dispatcher: usize,
    subscribers: Link,
    reserved: u32,
}

#[repr(C)]
struct Subscriber {
    link: Link,
    notify: unsafe extern "C" fn(*const u8, *mut u8),
    user: *mut u8,
    flags: u32,
    topic: *mut u8,
}

#[repr(C)]
struct Event {
    kind: u32,
    topic: *mut u8,
    data: *const u8,
    size: usize,
}

const _: () = assert!(
    size_of::<Topic<6>>() == 52
        && size_of::<Topic<69>>() == 304
        && size_of::<Subscriber>() == 24
        && size_of::<Event>() == 16
);

#[repr(C)]
struct Completion {
    state: AtomicU32,
    operation: AtomicU32,
    first: AtomicU32,
    second: AtomicU32,
    value: AtomicU32,
    screen: AtomicU32,
}

// Dedicated work RAM after the shell handshake. The queue can outlive the
// request. Nothing in the event may reference the stack or mailbox.
fn completion() -> &'static Completion {
    unsafe { &*(ram(0x5410) as *const Completion) }
}
fn topic() -> *mut u8 {
    ram(0x5440) as _
}

const IDLE: u32 = 0;
const QUEUED: u32 = 1;
const RUNNING: u32 = 2;
const CANCELLED: u32 = 3;
const FINISHED: u32 = 4;
const _: () = assert!(0x5410 + size_of::<Completion>() <= 0x5440);

pub(super) fn initialize(fw: &Firmware) {
    if fw.preferences.mq_open.is_none() {
        return;
    }
    if fw.preferences.flags & WIDE_TOPIC != 0 {
        initialize_topic::<69>();
    } else {
        initialize_topic::<6>();
    }
    completion().screen.store(0, Release);
    completion().state.store(IDLE, Release);
}

fn initialize_topic<const N: usize>() {
    const { assert!(0x5440 + size_of::<Topic<N>>() + size_of::<Subscriber>() <= 0x5600) };
    let topic = topic().cast::<Topic<N>>();
    let sub = unsafe { topic.add(1).cast::<Subscriber>() };
    unsafe {
        let head = &raw mut (*topic).subscribers;
        let link = &raw mut (*sub).link;
        let root = &raw mut (*topic).link;
        topic.write(Topic {
            link: Link {
                prev: root,
                next: root,
            },
            descriptor: [0; N],
            flags: 0,
            dispatcher: 0,
            subscribers: Link {
                prev: link,
                next: link,
            },
            reserved: 0,
        });
        sub.write(Subscriber {
            link: Link {
                prev: head,
                next: head,
            },
            notify: execute,
            user: ptr::null_mut(),
            flags: 0,
            topic: topic.cast(),
        });
    }
}

unsafe extern "C" fn execute(_: *const u8, _: *mut u8) {
    let reply = completion();
    if reply
        .state
        .compare_exchange(QUEUED, RUNNING, AcqRel, Acquire)
        .is_err()
    {
        reply.state.store(IDLE, Release);
        return; // Timed out while still queued.
    }
    let fw = unsafe { &*imports() };

    let first = reply.first.load(Acquire);
    let second = reply.second.load(Acquire);
    let result = match Op::decode(reply.operation.load(Acquire)) {
        // The system loop starts before the Bluetooth pairing model is
        // listening. booting_completed_cb releases its startup session
        // once initialization is complete. Observe on that same loop.
        Ok(Op::SystemReady) => {
            u32::from(unsafe { fw.preferences.boot_session.read_volatile() } == 0)
        }
        Ok(Op::Wake) => {
            // Same software wake reason as the stock uv_brightness callback.
            const UV_BRIGHTNESS: u32 = 25;
            unsafe { (fw.screen_turn_on)(c"VelaLab".as_ptr().cast(), UV_BRIGHTNESS) };
            0
        }
        Ok(Op::ScreenOff) => {
            const OFF: u32 = 4;
            unsafe { (fw.screen_turn_off)(c"VelaLab".as_ptr().cast(), OFF) };
            0
        }
        Ok(Op::KeepAwake) => {
            // Only this callback touches the handle, on the firmware UI loop.
            let current = reply.screen.load(Acquire);
            if first != 0 && current == 0 {
                let handle = unsafe { (fw.screen_create)(c"VelaLab".as_ptr().cast()) };
                if handle == 0 {
                    12
                } else {
                    unsafe {
                        (fw.screen_keep)(handle, 1);
                        (fw.screen_start)(handle, 0);
                    }
                    reply.screen.store(handle, Release);
                    0
                }
            } else {
                if first == 0 && current != 0 {
                    unsafe { (fw.screen_destroy)(current) };
                    reply.screen.store(0, Release);
                }
                0
            }
        }
        Ok(op @ (Op::AppPage | Op::AppExit)) => {
            u32::from(unsafe { fw.app_exit.request(package(), op == Op::AppExit) })
        }
        Ok(Op::Preference) => crate::controls::apply(fw, first as usize, second),
        Ok(Op::SetupConfirmation) => {
            let [a, b, c, d] = first.to_le_bytes();
            let [e, f, _, _] = second.to_le_bytes();
            fw.pairing_request([a, b, c, d, e, f])
        }
        _ => unreachable!(),
    };
    reply.value.store(result, Release);
    reply.state.store(FINISHED, Release);
}

// Only validated, fixed operations can be issued by the guest service.
// The host cannot enqueue event payloads or function pointers.
pub(super) fn run(fw: &Firmware, operation: Op, first: u32, second: u32) -> Result<u32, i32> {
    enqueue(fw, operation, first, second, &[])
}

// The event may still be running after its sender timed out. Reserve a
// dedicated, NUL-terminated package name outside the mailbox and stack.
const _: () = assert!(0x5600 + 256 <= 0x5800);
fn package() -> *mut u8 {
    ram(0x5600) as _
}

pub(super) fn app_page(fw: &Firmware, name: &[u8], exit: bool) -> Result<u32, i32> {
    if name.is_empty() || name.len() > 255 || name.contains(&0) {
        return Err(22);
    }
    if matches!(fw.app_exit, crate::abi::AppExit::Foreground) {
        return Err(38);
    }
    let op = if exit { Op::AppExit } else { Op::AppPage };
    enqueue(fw, op, 0, 0, name)
}

fn enqueue(fw: &Firmware, operation: Op, first: u32, second: u32, name: &[u8]) -> Result<u32, i32> {
    let prefs = &fw.preferences;
    let open = prefs.mq_open.ok_or(38)?;
    let send = prefs.mq_send.ok_or(38)?;
    let ui = unsafe { prefs.ui_loop.read_volatile() };
    if ui == 0 || ui != unsafe { prefs.screen_loop.read_volatile() } {
        return Err(11);
    }
    let reply = completion();
    let state = reply.state.load(Acquire);
    if operation == Op::SystemReady {
        // The one startup event can sit behind initial application imports.
        // Poll it without monopolising the Guest Tools mailbox, cancelling
        // work or sending another event while this one is in flight.
        if reply.operation.load(Acquire) == operation as u32 {
            match state {
                QUEUED | RUNNING => return Ok(0),
                FINISHED => {
                    let value = reply.value.load(Acquire);
                    reply.state.store(IDLE, Release);
                    return Ok(value);
                }
                _ => {}
            }
        }
        // Only a hint. The callback on the owner task makes the decision.
        if unsafe { prefs.boot_session.read_volatile() } != 0 {
            return Ok(0);
        }
    }
    if !matches!(state, IDLE | FINISHED) {
        return Err(16);
    }
    if !name.is_empty() {
        unsafe {
            ptr::copy_nonoverlapping(name.as_ptr(), package(), name.len());
            package().add(name.len()).write(0);
        }
    }
    const WRONLY_NONBLOCK: i32 = 2 | 64;
    let fd = unsafe { open(c"ui_data_msg".as_ptr().cast(), WRONLY_NONBLOCK) };
    if fd < 0 {
        return Err(unsafe { *(fw.imports.errno)() });
    }
    let event = Event {
        kind: 0,
        topic: topic(),
        data: ptr::null(),
        size: 0,
    };
    reply.operation.store(operation as u32, Release);
    reply.first.store(first, Release);
    reply.second.store(second, Release);
    reply.state.store(QUEUED, Release);
    // Pairing observes and answers in one callback on the stock
    // service's loop, within the original observation budget.
    let budget = match operation {
        Op::SetupConfirmation => 6000,
        Op::Wake | Op::ScreenOff | Op::KeepAwake | Op::Preference | Op::AppPage | Op::AppExit => {
            4000
        }
        _ => 1500,
    };
    let started = virtual_ms();
    let rc = unsafe { send(fd, (&raw const event).cast(), size_of::<Event>(), 0) };
    let errno = unsafe { *(fw.imports.errno)() };
    unsafe { (fw.imports.close)(fd) };
    if rc < 0 {
        reply.state.store(IDLE, Release);
        return Err(errno);
    }
    if operation == Op::SystemReady {
        return Ok(0);
    }
    loop {
        if reply.state.load(Acquire) == FINISHED {
            return Ok(reply.value.load(Acquire));
        }
        if virtual_ms().wrapping_sub(started) >= budget {
            // No other caller can reuse this slot while a cancelled event
            // is draining. If execution already began the outcome is unknown.
            return match reply
                .state
                .compare_exchange(QUEUED, CANCELLED, AcqRel, Acquire)
            {
                Ok(_) => Err(125), // cancelled before entering the setter
                Err(FINISHED) => continue,
                Err(_) => Err(110),
            };
        }
        unsafe { (fw.imports.usleep)(2000) };
    }
}
