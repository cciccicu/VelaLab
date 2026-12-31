//! BEST1600 Watch S4 releases. The LTE and 41 mm boards have separate APs.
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
        nor: None,
        layout: STAT24,
        log: RING,
        app_exit,
        imports,
    }
}

#[rustfmt::skip]
pub(super) static IMAGES: &[Binding] = &[
    bind(
        &[ota::O62_3_101_47],
        release(
            "643a50e37a1fb38dfb312e267bb45cdf89014e5c509389a9ea0fdd81a4cee181",
            &preferences::s4::O62_47, 0x2c63cc9c, 0x2c4ec290,
            Named { resolve: 0x2c60e254, finish: 0x2c612264 },
            Imports {
                task: Create(0x2c1f3498), usleep: 0x2c209ebc, clock_gettime: 0x2c1f0f80, errno: 0x2c1fe944,
                open: 0x2c55ae44, read: 0x2c55abec, write: 0x2c55ac26, close: 0x2c5585a4,
                lseek: 0x2c55a4bc, stat: 0x2c558ba2, statfs: 0x2c558efc,
                opendir: 0x2c1fe960, readdir: 0x2c1fe9c0, closedir: 0x2c1fe998,
                mkdir: 0x2c5591c8, rename: 0x2c55928c, unlink: 0x2c5599fe, rmdir: 0x2c559568,
                mkfifo: 0x2c7156f2, sh: 0x2c2251b2, fcntl: None,
                property_get: 0x2c69c7f0, property_set: 0x2c698cc8,
            },
        ),
    ),
    bind(
        &[ota::O62_3_201_79],
        release(
            "cfcfe7de7c320c7188977a211fbf145af7b9122274502a5d2f31426eb89f81df",
            &preferences::s4::O62_79, 0x2c64197c, 0x2c4ef148,
            Named { resolve: 0x2c611a38, finish: 0x2c615c78 },
            Imports {
                task: Create(0x2c1f3518), usleep: 0x2c20dc10, clock_gettime: 0x2c1f1000, errno: 0x2c1fefec,
                open: 0x2c55d838, read: 0x2c55d5e0, write: 0x2c55d61a, close: 0x2c55af94,
                lseek: 0x2c55ceb0, stat: 0x2c55b592, statfs: 0x2c55b8ec,
                opendir: 0x2c1ff008, readdir: 0x2c1ff068, closedir: 0x2c1ff040,
                mkdir: 0x2c55bbb8, rename: 0x2c55bc7c, unlink: 0x2c55c3ee, rmdir: 0x2c55bf58,
                mkfifo: 0x2c71a8da, sh: 0x2c224cce, fcntl: None,
                property_get: 0x2c6a1968, property_set: 0x2c69de40,
            },
        ),
    ),
    bind(
        &[ota::O62LTE_3_102_47],
        release(
            "3b11c7f252d040d9f308b7ab545f16e8d26bf69323fb9fdaf810ee1ae684c284",
            &preferences::s4::O62LTE_47, 0x2c6bd0d0, 0x2c53d604,
            Named { resolve: 0x2c67aa9c, finish: 0x2c67e210 },
            Imports {
                task: Create(0x2c1fe63c), usleep: 0x2c20fed8, clock_gettime: 0x2c1f99f0, errno: 0x2c20d758,
                open: 0x2c5b4e6c, read: 0x2c5b4bec, write: 0x2c5b4c26, close: 0x2c5b2328,
                lseek: 0x2c5b4480, stat: 0x2c5b29a6, statfs: 0x2c5b2d0c,
                opendir: 0x2c20d774, readdir: 0x2c20d7d4, closedir: 0x2c20d7ac,
                mkdir: 0x2c5b303c, rename: 0x2c5b3100, unlink: 0x2c5b3936, rmdir: 0x2c5b33dc,
                mkfifo: 0x2c83e9bc, sh: 0x2c230346, fcntl: None,
                property_get: 0x2c7ab598, property_set: 0x2c7a431c,
            },
        ),
    ),
    bind(
        &[ota::O62LTE_3_202_79],
        release(
            "19c3b196413213acdb4d9fab7d902fcf5e3bae0f4dc17759d6368981c98c0703",
            &preferences::s4::O62LTE_79, 0x2c6c2314, 0x2c540274,
            Named { resolve: 0x2c67fd54, finish: 0x2c683338 },
            Imports {
                task: Create(0x2c1fe7a0), usleep: 0x2c20f1ac, clock_gettime: 0x2c1f9b54, errno: 0x2c204de4,
                open: 0x2c5b7584, read: 0x2c5b7304, write: 0x2c5b733e, close: 0x2c5b4a40,
                lseek: 0x2c5b6b98, stat: 0x2c5b50be, statfs: 0x2c5b5424,
                opendir: 0x2c204e00, readdir: 0x2c204e60, closedir: 0x2c204e38,
                mkdir: 0x2c5b5754, rename: 0x2c5b5818, unlink: 0x2c5b604e, rmdir: 0x2c5b5af4,
                mkfifo: 0x2c844ec8, sh: 0x2c251f80, fcntl: None,
                property_get: 0x2c7b075c, property_set: 0x2c7a94dc,
            },
        ),
    ),
    bind(
        &[ota::O63_3_100_006],
        release(
            "2105f3b9509b48c622f0602869dff7ce2348b48ff912f6bf155ac4f50d4da05d",
            &preferences::s4::O63_006, 0x2c631960, 0x2c4dd3b8,
            Named { resolve: 0x2c6029b4, finish: 0x2c6061c0 },
            Imports {
                task: Create(0x2c1f1f18), usleep: 0x2c208ae8, clock_gettime: 0x2c1efa40, errno: 0x2c1fd5d0,
                open: 0x2c54769c, read: 0x2c547444, write: 0x2c54747e, close: 0x2c54578c,
                lseek: 0x2c546dae, stat: 0x2c545cfc, statfs: 0x2c545d38,
                opendir: 0x2c1fd5ec, readdir: 0x2c1fd64c, closedir: 0x2c1fd624,
                mkdir: 0x2c54589c, rename: 0x2c545960, unlink: 0x2c545df0, rmdir: 0x2c545c3c,
                mkfifo: 0x2c6ffdbe, sh: 0x2c231660, fcntl: None,
                property_get: 0x2c69109c, property_set: 0x2c68f480,
            },
        ),
    ),
    bind(
        &[ota::O63_3_100_032],
        release(
            "a75f4f5b3a4e89adebdea3b1e0a9c7ea9091fcd1621db74656dcff353e7406c7",
            &preferences::s4::O63_032, 0x2c63bec4, 0x2c4e38b0,
            Named { resolve: 0x2c60bce8, finish: 0x2c60f3dc },
            Imports {
                task: Create(0x2c1f2058), usleep: 0x2c20bde4, clock_gettime: 0x2c1efb80, errno: 0x2c1fdd34,
                open: 0x2c54f440, read: 0x2c54f1e8, write: 0x2c54f222, close: 0x2c54d3bc,
                lseek: 0x2c54eb52, stat: 0x2c54d92c, statfs: 0x2c54d968,
                opendir: 0x2c1fdd50, readdir: 0x2c1fddb0, closedir: 0x2c1fdd88,
                mkdir: 0x2c54d4cc, rename: 0x2c54d590, unlink: 0x2c54da20, rmdir: 0x2c54d86c,
                mkfifo: 0x2c70b6ba, sh: 0x2c2f117a, fcntl: None,
                property_get: 0x2c69b428, property_set: 0x2c699a98,
            },
        ),
    ),
    #[cfg(velalab_device_lab)]
    bind(
        &[ota::O63W_3_2_76],
        release(
            "883bb23775b9fa5b989870f02afe2532e63a6b17e07808b16a6a5d56e01aad55",
            &preferences::s4::O63W_76, 0x2c5af470, 0x2c48eecc,
            Named { resolve: 0x2c57a7ac, finish: 0x2c57f370 },
            Imports {
                task: Create(0x2c1ee724), usleep: 0x2c20297c, clock_gettime: 0x2c1ec3e8, errno: 0x2c1f9064,
                open: 0x2c4e438c, read: 0x2c4e9a44, write: 0x2c4e9f30, close: 0x2c4e3b58,
                lseek: 0x2c4e427a, stat: 0x2c4e9e1c, statfs: 0x2c4e9e58,
                opendir: 0x2c1f9080, readdir: 0x2c1f90e0, closedir: 0x2c1f90b8,
                mkdir: 0x2c4e42c8, rename: 0x2c4e9a80, unlink: 0x2c4e9f10, rmdir: 0x2c4e9d5c,
                mkfifo: 0x2c62bbfe, sh: 0x2c25cbe0, fcntl: None,
                property_get: 0x2c5dbc18, property_set: 0x2c5d729c,
            },
        ),
    ),
];
