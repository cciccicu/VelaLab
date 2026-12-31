//! VLT2, little endian. Only one request owns the mailbox at a time.
pub const MAGIC: u32 = 0x32544c56;
pub const HEADER: usize = 6 * 4;
pub const CAPACITY: usize = 16384;
pub const ABI_OFFSET: usize = 0x3c00;
pub const ROM_SIZE: usize = 0x4000;
pub const VERSION: u32 = 14;
// A normal response from the stock pairing service, never a transport
// error. The owner has not seen a request and has not sent a decision.
pub const NO_PAIR_REQUEST: u32 = 11;
pub const ZONE_SIZE: usize = 64;
pub const INFO_WORDS: usize = 12;
pub const DEBUG: u32 = 1;
pub const SETUP: u32 = 2;
pub const INDEPENDENT_KMSG: u32 = 4;
pub const LAUNCHER_GUIDE: u32 = 8;
pub const WAIT_FOR_PROPERTIES: u32 = 16;
pub const DEVICE_TYPE: &core::ffi::CStr = c"ro.product.device.devicetype";
pub const LAUNCHER_KEY: &core::ffi::CStr = c"persist.launcher.guide";

// Catch stale host/service builds before calling even the first import.
// This is a build identifier, not an authenticity check. Ignore CRLF.
const fn tag(mut h: u32, bytes: &[u8]) -> u32 {
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'\r' {
            h = (h ^ bytes[i] as u32).wrapping_mul(16777619);
        }
        i += 1;
    }
    h
}
pub const ABI_TAG: u32 = tag(
    tag(
        tag(2166136261, include_bytes!("abi.rs")),
        include_bytes!("preferences.rs"),
    ),
    include_bytes!("wire.rs"),
);

macro_rules! operations {
    ($($name:ident = $code:literal,)+) => {
        #[repr(u32)]
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub enum Op { $($name = $code,)+ }

        #[cfg(target_os="none")]
        impl Op {
            pub fn decode(code:u32)->Result<Self,i32> {
                match code { $($code=>Ok(Self::$name),)+ _=>Err(38) }
            }
        }
    }
}

operations! {
    Info = 1,
    Stat = 2,
    Mkdir = 3,
    Rename = 4,
    Remove = 5,
    List = 6,
    Read = 7,
    Write = 8,
    Reports = 9,
    Storage = 10,
    ShellOpen = 11,
    ShellIo = 12,
    ShellClose = 13,
    Settings = 14,
    Kmsg = 15,
    SyncLog = 16,
    AppEvents = 17,
    Preference = 18,
    CommitPreferences = 19,
    SetupConfirmation = 20,
    SystemReady = 22,
    ClockFormat = 23,
    AppPage = 24,
    AppExit = 25,
    Wake = 26,
    ScreenOff = 27,
    KeepAwake = 28,
}
