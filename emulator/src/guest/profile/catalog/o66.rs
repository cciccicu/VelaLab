//! Full AP identity and the corresponding system services.
use super::super::super::controls::Bindings;
use super::*;

const fn release(
    sha256: &'static str,
    controls: &'static Bindings,
    pending: u32,
    finish: u32,
    layout: Layout,
    app_exit: AppExit,
    imports: Imports,
) -> Profile {
    Profile {
        sha256,
        controls,
        confirmation: Confirmation::System {
            topic: 0x0022_0006,
            br_edr: 1,
            pending,
            finish,
        },
        nor: Some(0xa0000),
        layout,
        log: RING,
        app_exit,
        imports,
    }
}

#[rustfmt::skip]
pub(super) static IMAGES: &[Binding] = &[
    bind(
        &[ota::O66_3_1_16],
        release(
            "8df4bebc9fb2cc977ce3c945ba32f2c280660fed82b4f09bda80b3e9d0231bdf",
            &preferences::o66::O66_16, 0xc469a8c, 0xc344d00,
            STAT24,
            Named { resolve: 0xc443124, finish: 0xc445338 },
            Imports {
                task: Create(0xc0eb0d8), usleep: 0xc11ce00, clock_gettime: 0xc0e8238, errno: 0xc110e68,
                open: 0xc38e744, read: 0xc38d578, write: 0xc38d5b8, close: 0xc38b350,
                lseek: 0xc38cf98, stat: 0xc38b630, statfs: 0xc38b998,
                opendir: 0xc110e80, readdir: 0xc110ee0, closedir: 0xc110eb8,
                mkdir: 0xc38bc78, rename: 0xc38bd34, unlink: 0xc38c1b0, rmdir: 0xc38c014,
                mkfifo: 0xc52f130, sh: 0xc1b7624, fcntl: Some(0xc38dd80),
                property_get: 0xc4d0858, property_set: 0xc4c7f30,
            },
        ),
    ),
    bind(
        &[ota::O66_3_1_23],
        release(
            "ea455686bd4dcf55eab93ac03382734b20a959db1ec73448f8f6c8bd06773c50",
            &preferences::o66::O66_23, 0xc46ff74, 0xc347ae8,
            STAT24,
            Named { resolve: 0xc449a20, finish: 0xc44bef0 },
            Imports {
                task: Create(0xc0eb1f4), usleep: 0xc11ce10, clock_gettime: 0xc0e8354, errno: 0xc111adc,
                open: 0xc3906d0, read: 0xc38f35c, write: 0xc38f39c, close: 0xc38c088,
                lseek: 0xc38f1f0, stat: 0xc38d20a, statfs: 0xc38d574,
                opendir: 0xc111af4, readdir: 0xc111b54, closedir: 0xc111b2c,
                mkdir: 0xc38d70c, rename: 0xc38d7c8, unlink: 0xc38dde0, rmdir: 0xc38daa8,
                mkfifo: 0xc536264, sh: 0xc1bd62a, fcntl: Some(0xc38ef68),
                property_get: 0xc4d6780, property_set: 0xc4ce040,
            },
        ),
    ),
    bind(
        &[ota::O66_3_1_26],
        release(
            "185fc5737fa203ff3f109a282feca89a09c12d84bccd44fd7b61d74853f7fa49",
            &preferences::o66::O66_26, 0xc4723b0, 0xc34f4b0,
            STAT24,
            Named { resolve: 0xc44b53c, finish: 0xc44e41c },
            Imports {
                task: Create(0xc0ed0a0), usleep: 0xc11ed98, clock_gettime: 0xc0ea200, errno: 0xc112e00,
                open: 0xc38feb0, read: 0xc38f734, write: 0xc3943f6, close: 0xc38d210,
                lseek: 0xc38f0d8, stat: 0xc3942e8, statfs: 0xc394324,
                opendir: 0xc112e18, readdir: 0xc112e78, closedir: 0xc112e50,
                mkdir: 0xc3909e0, rename: 0xc393f4c, unlink: 0xc3943d8, rmdir: 0xc39422c,
                mkfifo: 0xc539298, sh: 0xc17a46c, fcntl: Some(0xc38f8e8),
                property_get: 0xc4d2efc, property_set: 0xc4d9a34,
            },
        ),
    ),
    bind(
        &[ota::O66_3_1_28],
        release(
            "fb726472416e99ba11d1c20ce8f0d4f0831a6e9a673d63bb5918e2c3921d8845",
            &preferences::o66::O66_28, 0xc4722c0, 0xc33f548,
            STAT24,
            Named { resolve: 0xc44b44c, finish: 0xc44e32c },
            Imports {
                task: Create(0xc0ed0a0), usleep: 0xc11ed98, clock_gettime: 0xc0ea200, errno: 0xc112e00,
                open: 0xc390e1c, read: 0xc38f8d0, write: 0xc38f910, close: 0xc38de04,
                lseek: 0xc38f272, stat: 0xc38fce2, statfs: 0xc390250,
                opendir: 0xc112e18, readdir: 0xc112e78, closedir: 0xc112e50,
                mkdir: 0xc39034c, rename: 0xc390408, unlink: 0xc391818, rmdir: 0xc3906e8,
                mkfifo: 0xc539534, sh: 0xc184e7a, fcntl: Some(0xc390084),
                property_get: 0xc4d2de8, property_set: 0xc4d994c,
            },
        ),
    ),
    bind(
        &[ota::O66_3_1_33],
        release(
            "f8d5e314c6297e43d24078c5dc1f3b7205612d9a49f8d29d2ec45a2f959b9df7",
            &preferences::o66::O66_33, 0xc472a28, 0xc34b4a8,
            STAT24_NAME95,
            Named { resolve: 0xc44b9bc, finish: 0xc44eedc },
            Imports {
                task: Create(0xc0ed0a0), usleep: 0xc11ed98, clock_gettime: 0xc0ea200, errno: 0xc112e00,
                open: 0xc39547c, read: 0xc3955dc, write: 0xc395ac6, close: 0xc394d10,
                lseek: 0xc395374, stat: 0xc3959b8, statfs: 0xc3959f4,
                opendir: 0xc112e18, readdir: 0xc112e78, closedir: 0xc112e50,
                mkdir: 0xc3953c0, rename: 0xc39561c, unlink: 0xc395aa8, rmdir: 0xc3958fc,
                mkfifo: 0xc53a1a8, sh: 0xc17a4a8, fcntl: Some(0xc394d2c),
                property_get: 0xc4d3d90, property_set: 0xc4da8f4,
            },
        ),
    ),
    bind(
        &[ota::O66_4_105_002],
        release(
            "b6dee8f0ad7dd170ea10692905972e27c9099e60d0f1f501ba287b95cd2da4cb",
            &preferences::o66::O66_4_105_002, 0xc480b24, 0xc34f1cc,
            STAT24_NAME95,
            Named { resolve: 0xc454cb6, finish: 0xc457148 },
            Imports {
                task: Create(0xc0ed136), usleep: 0xc11edd0, clock_gettime: 0xc0ea200, errno: 0xc113ba8,
                open: 0xc399fd8, read: 0xc398500, write: 0xc398540, close: 0xc39679c,
                lseek: 0xc397ea2, stat: 0xc398bf0, statfs: 0xc398f90,
                opendir: 0xc113bc0, readdir: 0xc113c20, closedir: 0xc113bf8,
                mkdir: 0xc399270, rename: 0xc39932c, unlink: 0xc399944, rmdir: 0xc39960c,
                mkfifo: 0xc544cb0, sh: 0xc17fe14, fcntl: Some(0xc39b534),
                property_get: 0xc4e48c4, property_set: 0xc4db5ec,
            },
        ),
    ),
    bind(
        &[ota::O66GL_3_2_7],
        release(
            "e6bda6749acc3fbf634c49bf732b6fa720e33a0418ac687ec7dda833e713c9a8",
            &preferences::o66::O66GL_3_2_7, 0xc4517ac, 0xc31e3b0,
            STAT24,
            Named { resolve: 0xc42bca0, finish: 0xc42ec3c },
            Imports {
                task: Create(0xc0ebcb4), usleep: 0xc11b5e0, clock_gettime: 0xc0e8fd4, errno: 0xc11123c,
                open: 0xc372428, read: 0xc370950, write: 0xc370990, close: 0xc36ef68,
                lseek: 0xc3702f2, stat: 0xc37103e, statfs: 0xc3713e0,
                opendir: 0xc111254, readdir: 0xc1112b4, closedir: 0xc11128c,
                mkdir: 0xc3716c0, rename: 0xc37177c, unlink: 0xc371d94, rmdir: 0xc371a5c,
                mkfifo: 0xc5143d0, sh: 0xc1b9fb4, fcntl: Some(0xc37395c),
                property_get: 0xc4bb270, property_set: 0xc4b38e8,
            },
        ),
    ),
];
