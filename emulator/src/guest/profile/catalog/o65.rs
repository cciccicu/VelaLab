//! The native confirmation event, process ABI and logger are shared.
use super::super::super::controls::Bindings;
use super::*;

const fn release(
    sha256: &'static str,
    controls: &'static Bindings,
    pending: u32,
    finish: u32,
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
        nor: Some(0x80000),
        layout: STAT24,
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
        &[ota::O65_3_100_038],
        release(
            "ca189f0ec40c49843cdcd09cf750a6a191fbf6f9999803d59c25b3e315669a51",
            &preferences::o65::O65_3_100_038, 0xc647398, 0xc4d5028, 0xc2c1a44,
            Named { resolve: 0xc622d78, finish: 0xc627bbc },
            Imports {
                task: Spawn(0xc6d0890), usleep: 0xc2808b0, clock_gettime: 0xc257810, errno: 0xc274a74,
                open: 0xc555518, read: 0xc5552b0, write: 0xc5552f0, close: 0xc5546e0,
                lseek: 0xc5547b8, stat: 0xc552bd6, statfs: 0xc552fb0,
                opendir: 0xc274a8c, readdir: 0xc274aec, closedir: 0xc274ac4,
                mkdir: 0xc553228, rename: 0xc5532e4, unlink: 0xc553760, rmdir: 0xc5535c4,
                mkfifo: 0xc6f449e, sh: 0xc2c1a38, fcntl: None,
                property_get: 0xc6946f0, property_set: 0xc68de9c,
            },
        ),
    ),
    bind(
        &[ota::O65_3_100_096],
        release(
            "fe5ff826d46e52b814b682c392436770b2c8625915004a689fc5aa183894eac4",
            &preferences::o65::O65_3_100_096, 0xc64ee4c, 0xc4f469c, 0xc3063f8,
            Named { resolve: 0xc62a120, finish: 0xc62ea1c },
            Imports {
                task: Spawn(0xc6d9618), usleep: 0xc283fa8, clock_gettime: 0xc25b1e0, errno: 0xc2780e8,
                open: 0xc559118, read: 0xc5593a0, write: 0xc559b16, close: 0xc5589e0,
                lseek: 0xc55900e, stat: 0xc559a08, statfs: 0xc559a44,
                opendir: 0xc278100, readdir: 0xc278160, closedir: 0xc278138,
                mkdir: 0xc55905c, rename: 0xc5593e0, unlink: 0xc559af8, rmdir: 0xc5596c0,
                mkfifo: 0xc6fd3da, sh: 0xc30a676, fcntl: None,
                property_get: 0xc696bc4, property_set: 0xc6957e4,
            },
        ),
    ),
    bind(
        &[ota::O65_3_100_102],
        release(
            "a9f602106866bb79be978bca9f47bb6b00b1a9d739fa99af8c7a48ef796eefa2",
            &preferences::o65::O65_3_100_102, 0xc64eecc, 0xc4f471c, 0xc30e054,
            Named { resolve: 0xc62a1a0, finish: 0xc62ea9c },
            Imports {
                task: Spawn(0xc6d96b0), usleep: 0xc283fa8, clock_gettime: 0xc25b1e0, errno: 0xc2780e8,
                open: 0xc559198, read: 0xc559420, write: 0xc559b96, close: 0xc558a60,
                lseek: 0xc55908e, stat: 0xc559a88, statfs: 0xc559ac4,
                opendir: 0xc278100, readdir: 0xc278160, closedir: 0xc278138,
                mkdir: 0xc5590dc, rename: 0xc559460, unlink: 0xc559b78, rmdir: 0xc559740,
                mkfifo: 0xc6fd46e, sh: 0xc30b9fa, fcntl: None,
                property_get: 0xc696c44, property_set: 0xc695864,
            },
        ),
    ),
    bind(
        &[ota::O65_3_100_105],
        release(
            "1e510ba5d1cfa5ff49e58aeb89ffcc39fe9742ac1331929c314ad69ee21f3174",
            &preferences::o65::O65_3_100_105, 0xc64ef04, 0xc4f03cc, 0xc300a98,
            Named { resolve: 0xc62a1d8, finish: 0xc62ead4 },
            Imports {
                task: Spawn(0xc6d96c8), usleep: 0xc284088, clock_gettime: 0xc25b2c0, errno: 0xc2781c8,
                open: 0xc55b498, read: 0xc55b230, write: 0xc55b270, close: 0xc55a660,
                lseek: 0xc55a738, stat: 0xc558b56, statfs: 0xc558f30,
                opendir: 0xc2781e0, readdir: 0xc278240, closedir: 0xc278218,
                mkdir: 0xc5591a8, rename: 0xc559264, unlink: 0xc5596e0, rmdir: 0xc559544,
                mkfifo: 0xc6fd492, sh: 0xc2f8ce2, fcntl: None,
                property_get: 0xc696c7c, property_set: 0xc69589c,
            },
        ),
    ),
    #[cfg(velalab_device_lab)]
    bind(
        &[ota::O65W_2_2_111],
        release(
            "dc14ca384d25fb8934ea5c9d0df8a09150276bf784b4f6d39943028beed95122",
            &preferences::o65::O65W_2_2_111, 0xc51e3f8, 0xc45ac80, 0xc2c0790,
            Foreground,
            Imports {
                task: Spawn(0xc579310), usleep: 0xc287e88, clock_gettime: 0xc261fb4, errno: 0xc27fc10,
                open: 0xc4a3ee8, read: 0xc4a3c80, write: 0xc4a3cc0, close: 0xc4a30b0,
                lseek: 0xc4a3188, stat: 0xc4a16a8, statfs: 0xc4a1a80,
                opendir: 0xc27fdd8, readdir: 0xc27fe38, closedir: 0xc27fe10,
                mkdir: 0xc4a1cf8, rename: 0xc4a1db4, unlink: 0xc4a2230, rmdir: 0xc4a2094,
                mkfifo: 0xc599292, sh: 0xc2c056e, fcntl: None,
                property_get: 0xc539574, property_set: 0xc53760e,
            },
        ),
    ),
];
