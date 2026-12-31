//! Both regions use framework pairing, 24-byte stat and the ring log.
use super::super::super::controls::Bindings;
use super::*;
use crate::guest::abi::PageLookup;

const fn release(
    sha256: &'static str,
    controls: &'static Bindings,
    create: u32,
    confirm: u32,
    delete: u32,
    app_exit: AppExit,
    imports: Imports,
) -> Profile {
    Profile {
        sha256,
        controls,
        confirmation: Confirmation::Framework {
            create,
            confirm,
            delete,
        },
        nor: Some(0xc0000),
        layout: STAT24,
        log: RING,
        app_exit,
        imports,
    }
}

#[rustfmt::skip]
pub(super) static IMAGES: &[Binding] = &[
    bind(
        &[ota::P65_3_1_209],
        release(
            "896c6ce75fabfa597c359171fce0cda0f146e17fbbcbad99ead78f3467842525",
            &preferences::p65::P65_3_1_209, 0xc0f1864, 0xc0f8f94, 0xc0f1900,
            AppExit::Service { slot: 0x3c3c4290, lookup: PageLookup::Standard, finish: 0x1c131cec },
            Imports {
                task: Create(0xc4bd400), usleep: 0xc4fd800, clock_gettime: 0xc4b68e8, errno: 0xc4eb88c,
                open: 0xc8b1128, read: 0xc8b2928, write: 0xc8b2198, close: 0xc8b19a8,
                lseek: 0xc8b2590, stat: 0xc8b2970, statfs: 0xc8b34a8,
                opendir: 0xc4eb7d4, readdir: 0xc4eb83c, closedir: 0xc4eb810,
                mkdir: 0xc8b1d10, rename: 0xc8b1b90, unlink: 0xc8b1ee8, rmdir: 0xc8b2a90,
                mkfifo: 0xc4ecc98, sh: 0xc53e5b0, fcntl: None,
                property_get: 0xcb6656c, property_set: 0xcb66a60,
            },
        ),
    ),
    bind(
        &[ota::P65_3_1_221],
        release(
            "ab8e833e3383c136a935610994edd949a7f5e23cce6ab60f5a76e6f4ba8d38b4",
            &preferences::p65::P65_3_1_221, 0xc0f185c, 0xc0f8f8c, 0xc0f18f8,
            AppExit::Service { slot: 0x3c3c4868, lookup: PageLookup::Standard, finish: 0x1c13200c },
            Imports {
                task: Create(0xc4bd9d8), usleep: 0xc4fde00, clock_gettime: 0xc4b6ec0, errno: 0xc4ebe8c,
                open: 0xc8b3870, read: 0xc8b33c8, write: 0xc8b0fd0, close: 0xc8b2ed0,
                lseek: 0xc8b1628, stat: 0xc8b1fe0, statfs: 0xc8b2a60,
                opendir: 0xc4ebdd4, readdir: 0xc4ebe3c, closedir: 0xc4ebe10,
                mkdir: 0xc8b0f58, rename: 0xc8b0bd8, unlink: 0xc8b3be0, rmdir: 0xc8b29c8,
                mkfifo: 0xc4ed298, sh: 0xc53ebb4, fcntl: None,
                property_get: 0xcb67124, property_set: 0xcb67618,
            },
        ),
    ),
    bind(
        &[ota::P65_3_1_225],
        release(
            "e8a834cc4a41779e086885212e930638ed8cc3aa26f18b8eb9d85e929045ae92",
            &preferences::p65::P65_3_1_225, 0xc0f191c, 0xc0f904c, 0xc0f19b8,
            AppExit::Service { slot: 0x3c3c4738, lookup: PageLookup::Standard, finish: 0x1c13200c },
            Imports {
                task: Create(0xc4bd978), usleep: 0xc4fdca8, clock_gettime: 0xc4b6e60, errno: 0xc4ebd34,
                open: 0xc8b2a88, read: 0xc8b3280, write: 0xc8b3c60, close: 0xc8b0e60,
                lseek: 0xc8b2a98, stat: 0xc8b0a78, statfs: 0xc8b2560,
                opendir: 0xc4ebc7c, readdir: 0xc4ebce4, closedir: 0xc4ebcb8,
                mkdir: 0xc8b1588, rename: 0xc8b3980, unlink: 0xc8b1ef8, rmdir: 0xc8b1738,
                mkfifo: 0xc4ed140, sh: 0xc540dc8, fcntl: None,
                property_get: 0xcb66fac, property_set: 0xcb674a0,
            },
        ),
    ),
    bind(
        &[ota::P65_3_100_023],
        release(
            "88f4b3e21794af3f70969540c5c5230d105a2995bda1159a892973bbf9e21cd9",
            &preferences::p65::P65_3_100_023, 0xc0f1918, 0xc0f9048, 0xc0f19b4,
            AppExit::Service { slot: 0x3c3cf99c, lookup: PageLookup::Standard, finish: 0x1c133304 },
            Imports {
                task: Create(0xc4c8bd8), usleep: 0xc509910, clock_gettime: 0xc4c20bc, errno: 0xc4f799c,
                open: 0xc8bd288, read: 0xc8bd488, write: 0xc8bda20, close: 0xc8bbc48,
                lseek: 0xc8bc3f0, stat: 0xc8bc788, statfs: 0xc8bd550,
                opendir: 0xc4f78e4, readdir: 0xc4f794c, closedir: 0xc4f7920,
                mkdir: 0xc8bd598, rename: 0xc8be120, unlink: 0xc8bc538, rmdir: 0xc8bced0,
                mkfifo: 0xc4f8da8, sh: 0xc5d7ba4, fcntl: None,
                property_get: 0xcb94574, property_set: 0xcb94a68,
            },
        ),
    ),
    bind(
        &[ota::P65_3_100_031],
        release(
            "ad3701867dd2c6a74cfefd2f8506269471822a521479c92825c9d26558a13620",
            &preferences::p65::P65_3_100_031, 0xc0f1918, 0xc0f9048, 0xc0f19b4,
            AppExit::Service { slot: 0x3c3cf98c, lookup: PageLookup::Standard, finish: 0x1c133304 },
            Imports {
                task: Create(0xc4c8bb8), usleep: 0xc5098f0, clock_gettime: 0xc4c209c, errno: 0xc4f797c,
                open: 0xc8bd250, read: 0xc8bd450, write: 0xc8bd9e8, close: 0xc8bbc10,
                lseek: 0xc8bc3b8, stat: 0xc8bc750, statfs: 0xc8bd518,
                opendir: 0xc4f78c4, readdir: 0xc4f792c, closedir: 0xc4f7900,
                mkdir: 0xc8bd560, rename: 0xc8be0e8, unlink: 0xc8bc500, rmdir: 0xc8bce98,
                mkfifo: 0xc4f8d88, sh: 0xc5ac2f8, fcntl: None,
                property_get: 0xcb9454c, property_set: 0xcb94a40,
            },
        ),
    ),
    bind(
        &[ota::P65_3_100_039],
        release(
            "0bf712b6f4f65034fd84612640394cbdfd732f65e3f968fed782296fc19760cf",
            &preferences::p65::P65_3_100_039, 0xc0f1918, 0xc0f9048, 0xc0f19b4,
            AppExit::Service { slot: 0x3c3cf7f4, lookup: PageLookup::Standard, finish: 0x1c133304 },
            Imports {
                task: Create(0xc4c8a38), usleep: 0xc509770, clock_gettime: 0xc4c1f1c, errno: 0xc4f77fc,
                open: 0xc8bcb90, read: 0xc8bc6c8, write: 0xc8bba90, close: 0xc8bd320,
                lseek: 0xc8be3c0, stat: 0xc8be668, statfs: 0xc8be188,
                opendir: 0xc4f7744, readdir: 0xc4f77ac, closedir: 0xc4f7780,
                mkdir: 0xc8bdeb0, rename: 0xc8bc7f0, unlink: 0xc8bd270, rmdir: 0xc8bd170,
                mkfifo: 0xc4f8c08, sh: 0xc56c1f0, fcntl: None,
                property_get: 0xcb930f4, property_set: 0xcb935e8,
            },
        ),
    ),
    bind(
        &[ota::P65_3_100_043],
        release(
            "a19b601477569765103eaf468b937bd8026b4d68ffa5c896bde222a79e475858",
            &preferences::p65::P65_3_100_043, 0xc0f1918, 0xc0f9048, 0xc0f19b4,
            AppExit::Service { slot: 0x3c3cf934, lookup: PageLookup::Standard, finish: 0x1c133304 },
            Imports {
                task: Create(0xc4c8b78), usleep: 0xc5098b0, clock_gettime: 0xc4c205c, errno: 0xc4f793c,
                open: 0xc8bef00, read: 0xc8beaf0, write: 0xc8be040, close: 0xc8bdba8,
                lseek: 0xc8bc178, stat: 0xc8bd290, statfs: 0xc8beb78,
                opendir: 0xc4f7884, readdir: 0xc4f78ec, closedir: 0xc4f78c0,
                mkdir: 0xc8bd850, rename: 0xc8bdf88, unlink: 0xc8befd0, rmdir: 0xc8bbe78,
                mkfifo: 0xc4f8d48, sh: 0xc5ad858, fcntl: None,
                property_get: 0xcb93434, property_set: 0xcb93928,
            },
        ),
    ),
    bind(
        &[ota::P65GL_3_200_085],
        release(
            "8efdd1867126c7ed4a674e0a0ce5f44d92d53b19da2e5acc532c5752cb0bd98b",
            &preferences::p65::P65GL_3_200_085, 0xc0efcfc, 0xc0f6f68, 0xc0efd98,
            AppExit::Service { slot: 0x3c3bf320, lookup: PageLookup::Standard, finish: 0x1c130ab0 },
            Imports {
                task: Create(0xc4b6d50), usleep: 0xc4f79f8, clock_gettime: 0xc4b0994, errno: 0xc4e5adc,
                open: 0xc8acd90, read: 0xc8ac698, write: 0xc8ad1c8, close: 0xc8ab4a0,
                lseek: 0xc8abe00, stat: 0xc8acef8, statfs: 0xc8aaab8,
                opendir: 0xc4e5a24, readdir: 0xc4e5a8c, closedir: 0xc4e5a60,
                mkdir: 0xc8ab288, rename: 0xc8ad320, unlink: 0xc8ac8e0, rmdir: 0xc8aabf0,
                mkfifo: 0xc4e6ee8, sh: 0xc5fc63c, fcntl: None,
                property_get: 0xca8878c, property_set: 0xca88c80,
            },
        ),
    ),
    bind(
        &[ota::P65GL_3_200_087],
        release(
            "9e21c674f1b4d409bea3c804eaa84227bfb8d3fad6c47f4574d73d98c51d0731",
            &preferences::p65::P65GL_3_200_087, 0xc0efcfc, 0xc0f6f68, 0xc0efd98,
            AppExit::Service { slot: 0x3c3bf320, lookup: PageLookup::Standard, finish: 0x1c130ab0 },
            Imports {
                task: Create(0xc4b6d50), usleep: 0xc4f79f8, clock_gettime: 0xc4b0994, errno: 0xc4e5adc,
                open: 0xc8acda8, read: 0xc8ac6b0, write: 0xc8ad1e0, close: 0xc8ab4b8,
                lseek: 0xc8abe18, stat: 0xc8acf10, statfs: 0xc8aaad0,
                opendir: 0xc4e5a24, readdir: 0xc4e5a8c, closedir: 0xc4e5a60,
                mkdir: 0xc8ab2a0, rename: 0xc8ad338, unlink: 0xc8ac8f8, rmdir: 0xc8aac08,
                mkfifo: 0xc4e6ee8, sh: 0xc5939a0, fcntl: None,
                property_get: 0xca887a4, property_set: 0xca88c98,
            },
        ),
    ),
];
