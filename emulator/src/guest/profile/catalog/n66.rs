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
        nor: Some(0x100000),
        layout,
        log: saved(Some(sync)),
        app_exit,
        imports,
    }
}

#[rustfmt::skip]
pub(super) static IMAGES: &[Binding] = &[
    bind(
        &[ota::N66_3_1_17],
        release(
            "9c4129a2bb62be559b31dce883715264862854504f44b47f6cf27f1e66888498",
            &preferences::n66::N66_17, 0xc46ccbc, 0xc327a74, 0xc2256d4,
            STAT24,
            Named { resolve: 0xc45a674, finish: 0xc45f6ac },
            Imports {
                task: Create(0xc13ef48), usleep: 0xc1688d0, clock_gettime: 0xc13b1d8, errno: 0xc15f0c8,
                open: 0xc398f1c, read: 0xc3957a4, write: 0xc395028, close: 0xc3916a4,
                lseek: 0xc395438, stat: 0xc395e94, statfs: 0xc395ed0,
                opendir: 0xc15f0e0, readdir: 0xc15f140, closedir: 0xc15f118,
                mkdir: 0xc39548c, rename: 0xc3957dc, unlink: 0xc39605c, rmdir: 0xc395ac0,
                mkfifo: 0xc5031f4, sh: 0xc1b030e, fcntl: None,
                property_get: 0xc3f1a10, property_set: 0xc3f015c,
            },
        ),
    ),
    bind(
        &[ota::N66_3_1_32],
        release(
            "9c02dab4020b2cc9666ee7d34cf27d311b76aadcec519a38361bbcbd94c53264",
            &preferences::n66::N66_32, 0xc46b688, 0xc324490, 0xc227070,
            Layout { app_layout: Some(NESTED), ..STAT24_NAME95 },
            Named { resolve: 0xc458ff8, finish: 0xc45e63c },
            Imports {
                task: Create(0xc13ef48), usleep: 0xc1688d0, clock_gettime: 0xc13b1d8, errno: 0xc15f0c8,
                open: 0xc3942a0, read: 0xc393466, write: 0xc39349e, close: 0xc39025c,
                lseek: 0xc3932bc, stat: 0xc391f32, statfs: 0xc391f70,
                opendir: 0xc15f0e0, readdir: 0xc15f140, closedir: 0xc15f118,
                mkdir: 0xc39146c, rename: 0xc391974, unlink: 0xc3920fc, rmdir: 0xc391c58,
                mkfifo: 0xc503740, sh: 0xc1cad64, fcntl: None,
                property_get: 0xc3e6b08, property_set: 0xc3e4f7c,
            },
        ),
    ),
    bind(
        &[ota::N66_3_1_35],
        release(
            "03e838857f68a98688173053c19990571c44a561cbb90d92a7fa798c85a32522",
            &preferences::n66::N66_35, 0xc46b800, 0xc324470, 0xc2260f8,
            Layout { app_layout: Some(NESTED), ..STAT24_NAME95 },
            Named { resolve: 0xc459170, finish: 0xc45e7b4 },
            Imports {
                task: Create(0xc13ef3c), usleep: 0xc1688c0, clock_gettime: 0xc13b1cc, errno: 0xc15f0b8,
                open: 0xc394420, read: 0xc3935e6, write: 0xc39361e, close: 0xc3903dc,
                lseek: 0xc39343c, stat: 0xc3920b2, statfs: 0xc3920f0,
                opendir: 0xc15f0d0, readdir: 0xc15f130, closedir: 0xc15f108,
                mkdir: 0xc3915ec, rename: 0xc391af4, unlink: 0xc39227c, rmdir: 0xc391dd8,
                mkfifo: 0xc5038e4, sh: 0xc1c85a8, fcntl: None,
                property_get: 0xc3e6c88, property_set: 0xc3e50fc,
            },
        ),
    ),
    #[cfg(velalab_device_lab)]
    bind(
        &[ota::N66GL_2_3_98],
        release(
            "7c0115d92f7aa5d22dcb3f9a1ff0614904d736609d2d29eebc32f9ab3f7ebab1",
            &preferences::n66::N66GL_2_3_98, 0xc45c864, 0xc318b84, 0xc223e2c,
            STAT24,
            Named { resolve: 0xc44a878, finish: 0xc44f934 },
            Imports {
                task: Create(0xc13ee74), usleep: 0xc164d1c, clock_gettime: 0xc13b104, errno: 0xc15c2ec,
                open: 0xc389d8c, read: 0xc389eea, write: 0xc38a3d6, close: 0xc3833dc,
                lseek: 0xc384058, stat: 0xc38a2c8, statfs: 0xc38a304,
                opendir: 0xc15c304, readdir: 0xc15c364, closedir: 0xc15c33c,
                mkdir: 0xc383404, rename: 0xc389f24, unlink: 0xc38a3b8, rmdir: 0xc38a208,
                mkfifo: 0xc4e8c18, sh: 0xc1b2c14, fcntl: None,
                property_get: 0xc3e2218, property_set: 0xc3df272,
            },
        ),
    ),
];
