//! Full AP identity, stock confirmation service and saved-log writer.
use super::super::super::controls::Bindings;
use super::*;

const fn release(
    sha256: &'static str,
    controls: &'static Bindings,
    pending: u32,
    finish: u32,
    sync: u32,
    layout: Layout,
    app_exit: AppExit,
    imports: Imports,
) -> Profile {
    Profile {
        sha256,
        controls,
        confirmation: Confirmation::System {
            topic: 0x0022_0006,
            br_edr: 0,
            pending,
            finish,
        },
        nor: Some(0x80000),
        layout,
        log: saved(Some(sync)),
        app_exit,
        imports,
    }
}

#[rustfmt::skip]
pub(super) static IMAGES: &[Binding] = &[
    bind(
        &[ota::N67_3_1_171],
        release(
            "7b04219dd18da07f4e81be7fb42ceb0feffdb306fca9b70be2a7879d1f1e8315",
            &preferences::n67::N67_171, 0xc45f440, 0xc306fa8, 0xc13f3e8,
            STAT24,
            Named { resolve: 0xc44a7bc, finish: 0xc450d74 },
            Imports {
                task: Create(0xc0c0a90), usleep: 0xc0efb9c, clock_gettime: 0xc0bbb14, errno: 0xc0e4b6c,
                open: 0xc3821a8, read: 0xc381266, write: 0xc381752, close: 0xc3809e0,
                lseek: 0xc381030, stat: 0xc381644, statfs: 0xc381680,
                opendir: 0xc0e4b84, readdir: 0xc0e4be4, closedir: 0xc0e4bbc,
                mkdir: 0xc381084, rename: 0xc3812a0, unlink: 0xc381734, rmdir: 0xc381584,
                mkfifo: 0xc4fd9d8, sh: 0xc1040d6, fcntl: None,
                property_get: 0xc49f94c, property_set: 0xc49ad46,
            },
        ),
    ),
    bind(
        &[ota::N67_3_1_175],
        release(
            "4f43b325addd6d9e6e7c7e2a4d00ffe3f23d5fb1560d8fe503544002ac1f516b",
            &preferences::n67::N67_175, 0xc45ddb0, 0xc305be8, 0xc15f4c4,
            STAT24,
            Named { resolve: 0xc44967c, finish: 0xc44fd0c },
            Imports {
                task: Create(0xc0c0a8c), usleep: 0xc0efb9c, clock_gettime: 0xc0bbb10, errno: 0xc0e4b6c,
                open: 0xc37f760, read: 0xc37f9ea, write: 0xc380106, close: 0xc37eff8,
                lseek: 0xc37f648, stat: 0xc37fff8, statfs: 0xc380034,
                opendir: 0xc0e4b84, readdir: 0xc0e4be4, closedir: 0xc0e4bbc,
                mkdir: 0xc37f69c, rename: 0xc37fa24, unlink: 0xc3800e8, rmdir: 0xc37fd08,
                mkfifo: 0xc4fdb50, sh: 0xc1042ea, fcntl: None,
                property_get: 0xc49dd18, property_set: 0xc498292,
            },
        ),
    ),
    bind(
        &[ota::N67_3_1_187],
        release(
            "acb9b0e867140f09c90747c0ada98f340e2edb540eb69b999c4b78adbc102595",
            &preferences::n67::N67_187, 0xc45ecb4, 0xc3052cc, 0xc15004c,
            STAT24,
            Named { resolve: 0xc4497e0, finish: 0xc44fdb4 },
            Imports {
                task: Create(0xc0c000c), usleep: 0xc0ee82c, clock_gettime: 0xc0bb090, errno: 0xc0e4120,
                open: 0xc380398, read: 0xc37f456, write: 0xc37f942, close: 0xc37ebd0,
                lseek: 0xc37f220, stat: 0xc37f834, statfs: 0xc37f870,
                opendir: 0xc0e4138, readdir: 0xc0e4198, closedir: 0xc0e4170,
                mkdir: 0xc37f274, rename: 0xc37f490, unlink: 0xc37f924, rmdir: 0xc37f774,
                mkfifo: 0xc4fdd10, sh: 0xc1011d6, fcntl: None,
                property_get: 0xc49f48c, property_set: 0xc49a886,
            },
        ),
    ),
    bind(
        &[ota::N67_3_1_190],
        release(
            "3e264bc267431ec71843cc7c2e4acd928b9280ea39ee1cd888636adcebabf82f",
            &preferences::n67::N67_190, 0xc45b5e8, 0xc303d58, 0xc152114,
            Layout { app_layout: Some(NESTED), ..STAT24 },
            Named { resolve: 0xc446afc, finish: 0xc44d684 },
            Imports {
                task: Create(0xc0c0010), usleep: 0xc0ee82c, clock_gettime: 0xc0bb094, errno: 0xc0e4120,
                open: 0xc37e30c, read: 0xc37f458, write: 0xc37f0fc, close: 0xc37dba4,
                lseek: 0xc37e1f4, stat: 0xc37fc38, statfs: 0xc37fc74,
                opendir: 0xc0e4138, readdir: 0xc0e4198, closedir: 0xc0e4170,
                mkdir: 0xc37e248, rename: 0xc37f490, unlink: 0xc37fe00, rmdir: 0xc37f774,
                mkfifo: 0xc4fdbbc, sh: 0xc103178, fcntl: None,
                property_get: 0xc49d7c0, property_set: 0xc497d3a,
            },
        ),
    ),
];
