//! Exact Band 12 AP imports. A shared package does not imply a shared
//! factory identity. Board and region selection stays in the preset.
use super::super::super::controls::Bindings;
use super::*;

const fn release(
    sha256: &'static str,
    controls: &'static Bindings,
    pending: u32,
    finish: u32,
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
        nor: Some(0xc0000),
        layout: NUTTX_12_7,
        log: RING,
        app_exit,
        imports,
    }
}

#[rustfmt::skip]
pub(super) static IMAGES: &[Binding] = &[
    bind(
        &[ota::R66_5_100_002],
        release(
            "29a2f2f5382af0cecfa1b5f9ed2e38c0246de738406a7ad2a7969f41dba602c0",
            &preferences::r66::R66_002, 0xc56fa78, 0xc4f9660,
            Named { resolve: 0xc545f64, finish: 0xc54c5e8 },
            Imports {
                task: Create(0xc661ab0), usleep: 0xc650190, clock_gettime: 0xc6601b0, errno: 0xc64a520,
                open: 0xc642874, read: 0xc63f014, write: 0xc63f5f2, close: 0xc63e960,
                lseek: 0xc63ed9c, stat: 0xc63f47c, statfs: 0xc63f4d8,
                opendir: 0xc652260, readdir: 0xc64a53c, closedir: 0xc651838,
                mkdir: 0xc63edf0, rename: 0xc63f02c, unlink: 0xc63f58c, rmdir: 0xc63f32c,
                mkfifo: 0xc64abf8, sh: 0xc111e00, fcntl: None,
                property_get: 0xc341dc6, property_set: 0xc33db90,
            },
        ),
    ),
    bind(
        &[ota::R66_5_100_005],
        release(
            "da737e158b9aea0a1beecc4a01dc13fa0fcbd3bb00d8af909d01803ea2dc15d8",
            &preferences::r66::R66_005, 0xc5720ec, 0xc5068c0,
            Named { resolve: 0xc546de4, finish: 0xc5527f8 },
            Imports {
                task: Create(0xc6632fc), usleep: 0xc651a98, clock_gettime: 0xc6619fc, errno: 0xc64be34,
                open: 0xc6440c4, read: 0xc640864, write: 0xc640e42, close: 0xc6401b0,
                lseek: 0xc6405ec, stat: 0xc640ccc, statfs: 0xc640d28,
                opendir: 0xc653b88, readdir: 0xc64be50, closedir: 0xc653160,
                mkdir: 0xc640640, rename: 0xc64087c, unlink: 0xc640ddc, rmdir: 0xc640b7c,
                mkfifo: 0xc64c50c, sh: 0xc111044, fcntl: None,
                property_get: 0xc3411da, property_set: 0xc33d044,
            },
        ),
    ),
    bind(
        &[ota::R66_5_100_007],
        release(
            "bdfa6bf1b80ee09833ebf145aafd2473906740a9aeb08f3b8d60f6fcfc019190",
            &preferences::r66::R66_007, 0xc5731d0, 0xc4fcee0,
            Named { resolve: 0xc54a298, finish: 0xc55096c },
            Imports {
                task: Create(0xc6715f4), usleep: 0xc6523a0, clock_gettime: 0xc65e1f8, errno: 0xc64c728,
                open: 0xc6443d4, read: 0xc640b74, write: 0xc641152, close: 0xc6404c0,
                lseek: 0xc6408fc, stat: 0xc640fdc, statfs: 0xc641038,
                opendir: 0xc6527c0, readdir: 0xc64c744, closedir: 0xc6527f8,
                mkdir: 0xc640950, rename: 0xc640b8c, unlink: 0xc6410ec, rmdir: 0xc640e8c,
                mkfifo: 0xc64cd28, sh: 0xc111044, fcntl: None,
                property_get: 0xc3351a2, property_set: 0xc335140,
            },
        ),
    ),
    bind(
        &[ota::R66_5_100_013],
        release(
            "5a6ecd1eb2bdcd1e034ff08baf6ff99510022e2f677d0c525172f68ca9025e18",
            &preferences::r66::R66_013, 0xc574968, 0xc4fe7cc,
            Named { resolve: 0xc54b014, finish: 0xc5516f8 },
            Imports {
                task: Create(0xc6734f8), usleep: 0xc6542a0, clock_gettime: 0xc660398, errno: 0xc64e62c,
                open: 0xc6462d8, read: 0xc642a78, write: 0xc643056, close: 0xc6423c4,
                lseek: 0xc642800, stat: 0xc642ee0, statfs: 0xc642f3c,
                opendir: 0xc6546c0, readdir: 0xc64e648, closedir: 0xc6546f8,
                mkdir: 0xc642854, rename: 0xc642a90, unlink: 0xc642ff0, rmdir: 0xc642d90,
                mkfifo: 0xc64ec2c, sh: 0xc111044, fcntl: None,
                property_get: 0xc33519e, property_set: 0xc33513c,
            },
        ),
    ),
];
