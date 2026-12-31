//! REDMI Watch 7. The panel, NOR offset and service ABI are shared.
use super::super::super::controls::Bindings;
use super::*;
use crate::guest::abi::PageLookup;

const fn release(
    sha256: &'static str,
    controls: &'static Bindings,
    (pending, finish): (u32, u32),
    log_mask: u32,
    app_exit: AppExit,
    imports: Imports,
) -> Profile {
    Profile {
        sha256,
        controls,
        confirmation: Confirmation::System {
            topic: 0x0022_0007,
            br_edr: 1,
            pending,
            finish,
        },
        nor: Some(0xb0000),
        layout: Layout {
            priority: 106,
            ..NUTTX_12_7
        },
        log: Logging {
            enable_info: Some(Builtin(log_mask)),
            ..RING
        },
        app_exit,
        imports,
    }
}

#[rustfmt::skip]
pub(super) static IMAGES: &[Binding] = &[
    bind(
        &[ota::Q65_4_100_121],
        release(
            "68276069f633cd4bdd82ff9df1e4366606afc7e62155755ba50fd35727440d9b",
            &preferences::q65::Q65_4_100_121, (0xcb85f38, 0xcac0948), 0xc3b425c,
            AppExit::Service { slot: 0x3c2a73dc, lookup: PageLookup::Extended, finish: 0xcb47dc4 },
            Imports {
                task: Create(0xcd18038), usleep: 0xccf61d4, clock_gettime: 0xcd0fba0, errno: 0xcce2110,
                open: 0xcccbdb0, read: 0xcccc51c, write: 0xcccdd60, close: 0xccca17c,
                lseek: 0xcccb968, stat: 0xcccd33c, statfs: 0xcccd700,
                opendir: 0xcce0728, readdir: 0xcce0788, closedir: 0xcce0760,
                mkdir: 0xcccba24, rename: 0xcccc7a8, unlink: 0xcccdbb0, rmdir: 0xccccaf8,
                mkfifo: 0xcce3e68, sh: 0xc3b3c2c, fcntl: None,
                property_get: 0xc8544f0, property_set: 0xc85330c,
            },
        ),
    ),
    bind(
        &[ota::Q65_4_100_133],
        release(
            "15b390c64f29911ed22b271fc9ec0c9cfe236878098717bf8d8a51a9042c8d8e",
            &preferences::q65::Q65_4_100_133, (0xcb6cbac, 0xcaa3e50), 0xc3abd9c,
            AppExit::Service { slot: 0x3c29f54c, lookup: PageLookup::Extended, finish: 0xcb2de5c },
            Imports {
                task: Create(0xccfcb00), usleep: 0xccdbdac, clock_gettime: 0xccf5778, errno: 0xccc8e08,
                open: 0xccb2aa8, read: 0xccb3214, write: 0xccb4a58, close: 0xccb0e74,
                lseek: 0xccb2660, stat: 0xccb4034, statfs: 0xccb43f8,
                opendir: 0xccc7420, readdir: 0xccc7480, closedir: 0xccc7458,
                mkdir: 0xccb271c, rename: 0xccb34a0, unlink: 0xccb48a8, rmdir: 0xccb37f0,
                mkfifo: 0xcccab60, sh: 0xc3ab76c, fcntl: None,
                property_get: 0xc849dc8, property_set: 0xc848be4,
            },
        ),
    ),
];
