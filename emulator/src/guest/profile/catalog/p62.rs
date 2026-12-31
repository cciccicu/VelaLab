//! Watch S5 base and cellular builds share the pairing route and page lookup ABI.
use super::super::super::controls::Bindings;
use super::*;
use crate::guest::abi::TaskApi::Allocated;

const fn release(
    sha256: &'static str,
    controls: &'static Bindings,
    (pending, finish): (u32, u32),
    layout: Layout,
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
        layout,
        log: RING,
        app_exit,
        imports,
    }
}

#[rustfmt::skip]
pub(super) static IMAGES: &[Binding] = &[
    bind(
        &[ota::P62_4_103_055],
        release(
            "bdcb435f793d536f8eaf7397f72ce04d6bd1eac0efa82ecf199bc25d2026ff37",
            &preferences::p62::P62_4_103_055, (0x10af0cb4, 0x10a5329c), NUTTX_12_7,
            Named { resolve: 0x10ac77e8, finish: 0x10accdfc },
            Imports {
                task: Create(0x10be61fc), usleep: 0x10bc688c, clock_gettime: 0x10be26bc, errno: 0x10bb3ad0,
                open: 0x10bbd6e0, read: 0x10bbb640, write: 0x10bbba80, close: 0x10bb3af0,
                lseek: 0x10bb3b24, stat: 0x10bb96dc, statfs: 0x10bb4b10,
                opendir: 0x10bbd724, readdir: 0x10bbb654, closedir: 0x10bb3ba2,
                mkdir: 0x10bbb0a4, rename: 0x10bbc718, unlink: 0x10bbc1a4, rmdir: 0x10bbbfb4,
                mkfifo: 0x10bb4c0c, sh: 0x1053f2ec, fcntl: None,
                property_get: 0x10cefb3c, property_set: 0x1085cbf8,
            },
        ),
    ),
    bind(
        &[ota::P62_4_103_084],
        release(
            "c1cf43f06fdef008a6e0c9be2b5a79e292af1bacd79ce849710d6af729316066",
            &preferences::p62::P62_4_103_084, (0x10af72c0, 0x10a59c0c), NUTTX_12_7,
            Named { resolve: 0x10acce68, finish: 0x10ad36d8 },
            Imports {
                task: Create(0x10bebea8), usleep: 0x10bcd290, clock_gettime: 0x10be8768, errno: 0x10bba304,
                open: 0x10bc4340, read: 0x10bc2324, write: 0x10bc26e0, close: 0x10bba324,
                lseek: 0x10bba358, stat: 0x10bc03c4, statfs: 0x10bbb7f8,
                opendir: 0x10bc4384, readdir: 0x10bc2338, closedir: 0x10bba3d6,
                mkdir: 0x10bc1d88, rename: 0x10bc3378, unlink: 0x10bc2e04, rmdir: 0x10bc2c14,
                mkfifo: 0x10bbb8f4, sh: 0x105406e4, fcntl: None,
                property_get: 0x10cf60a8, property_set: 0x108552cc,
            },
        ),
    ),
    bind(
        &[ota::P62LTE_4_113_071],
        release(
            "bfcd1a26547e0c367e3b5117666efc9b2ff3044703bd994a451abc6601f9ffdc",
            &preferences::p62::P62LTE_4_113_071, (0x10bd6494, 0x10b1d324), NUTTX_12_7,
            Named { resolve: 0x10ba96c0, finish: 0x10bb13f4 },
            Imports {
                task: Create(0x10cc8b20), usleep: 0x10ca9668, clock_gettime: 0x10cc5454, errno: 0x10c927e0,
                open: 0x10ca2c80, read: 0x10ca02f4, write: 0x10ca10fa, close: 0x10c9d976,
                lseek: 0x10c9e2b8, stat: 0x10c947a0, statfs: 0x10c9365c,
                opendir: 0x10ca2cc4, readdir: 0x10ca0308, closedir: 0x10c9d990,
                mkdir: 0x10c9eb54, rename: 0x10c9f9e4, unlink: 0x10c9f4de, rmdir: 0x10c9f2a8,
                mkfifo: 0x10c937c2, sh: 0x105a58e0, fcntl: None,
                property_get: 0x10de280c, property_set: 0x108f44fa,
            },
        ),
    ),
    bind(
        &[ota::P62LTE_4_113_084],
        release(
            "ab02bd840af9fab34b46137190de9574e1f375b52a236c08e30f39743b1cedfd",
            &preferences::p62::P62LTE_4_113_084, (0x10bd7284, 0x10b1dce4), NUTTX_12_7,
            Named { resolve: 0x10ba9edc, finish: 0x10bb1f80 },
            Imports {
                task: Create(0x10cc992c), usleep: 0x10caa440, clock_gettime: 0x10cc6260, errno: 0x10c935bc,
                open: 0x10ca3a58, read: 0x10ca10cc, write: 0x10ca1ed2, close: 0x10c9e74e,
                lseek: 0x10c9f090, stat: 0x10c95578, statfs: 0x10c94438,
                opendir: 0x10ca3a9c, readdir: 0x10ca10e0, closedir: 0x10c9e768,
                mkdir: 0x10c9f92c, rename: 0x10ca07bc, unlink: 0x10ca02b6, rmdir: 0x10ca0080,
                mkfifo: 0x10c9459e, sh: 0x105a6020, fcntl: None,
                property_get: 0x10de392c, property_set: 0x108f4c5e,
            },
        ),
    ),
    bind(
        &[ota::P62_3_101_044],
        release(
            "e6fa318f3312d44733b534f65a4cc736c512935a5016117128b0535dbbc7a1b8",
            &preferences::p62::P62_3_101_044, (0x10dffef0, 0x109b74b8), STAT32,
            Named { resolve: 0x18229010, finish: 0x1822897a },
            Imports {
                task: Create(0x105aef98), usleep: 0x10596590, clock_gettime: 0x105a94cc, errno: 0x10587560,
                open: 0x10584b98, read: 0x10585170, write: 0x10585e26, close: 0x105793a0,
                lseek: 0x10584860, stat: 0x10585934, statfs: 0x10585b44,
                opendir: 0x10587458, readdir: 0x105874b8, closedir: 0x10587490,
                mkdir: 0x1058488c, rename: 0x10585188, unlink: 0x10585d14, rmdir: 0x10585458,
                mkfifo: 0x10589388, sh: 0x10aa4f3c, fcntl: None,
                property_get: 0x10868b40, property_set: 0x10868b34,
            },
        ),
    ),
    bind(
        &[ota::P62_3_101_038],
        release(
            "79b47a5fdc5adcefa00e296139e5090aa879da363289b9751fbdcf9f532a784b",
            &preferences::p62::P62_3_101_038, (0x10dfe8c8, 0x109b6090), STAT32,
            Named { resolve: 0x18229010, finish: 0x1822897a },
            Imports {
                task: Create(0x105ae538), usleep: 0x10595b30, clock_gettime: 0x105a8a6c, errno: 0x10586b00,
                open: 0x10584138, read: 0x10584710, write: 0x105853c6, close: 0x10578940,
                lseek: 0x10583e00, stat: 0x10584ed4, statfs: 0x105850e4,
                opendir: 0x105869f8, readdir: 0x10586a58, closedir: 0x10586a30,
                mkdir: 0x10583e2c, rename: 0x10584728, unlink: 0x105852b4, rmdir: 0x105849f8,
                mkfifo: 0x10588928, sh: 0x10aa3b14, fcntl: None,
                property_get: 0x10867d30, property_set: 0x10867d24,
            },
        ),
    ),
    #[cfg(velalab_device_lab)]
    bind(
        &[ota::P62G_3_222_007],
        release(
            "a59f15df021560a33ae51c8761b0322291c1eedf1fcddb940704f74fad178d58",
            &preferences::p62::P62G_3_222_007, (0x10bbbd68, 0x108e9880), STAT32,
            Named { resolve: 0x182293d8, finish: 0x18228d42 },
            Imports {
                task: Create(0x1053b7cc), usleep: 0x10522ae8, clock_gettime: 0x10535aa8, errno: 0x1051379c,
                open: 0x10510dd4, read: 0x105113ac, write: 0x10512062, close: 0x105057e8,
                lseek: 0x10510a9c, stat: 0x10511b70, statfs: 0x10511d80,
                opendir: 0x10513694, readdir: 0x105136f4, closedir: 0x105136cc,
                mkdir: 0x10510ac8, rename: 0x105113c4, unlink: 0x10511f50, rmdir: 0x10511694,
                mkfifo: 0x105155c4, sh: 0x1099d94c, fcntl: None,
                property_get: 0x107ad1fc, property_set: 0x107ad1f0,
            },
        ),
    ),
    bind(
        &[ota::P62LTE_3_111_044],
        release(
            "8e71a73e94d3e3c346ee04d8e8ff31ab7a4cded5b1956de44ed744c7a4d523d5",
            &preferences::p62::P62LTE_3_111_044, (0x10ea50a4, 0x10a411a0), STAT32,
            Named { resolve: 0x18229070, finish: 0x182289da },
            Imports {
                task: Create(0x10602cb4), usleep: 0x105e8e28, clock_gettime: 0x105fc974, errno: 0x105d90b4,
                open: 0x105d601c, read: 0x105d65f4, write: 0x105d72aa, close: 0x105ca64c,
                lseek: 0x105d5ce4, stat: 0x105d6db8, statfs: 0x105d6fc8,
                opendir: 0x105d8f90, readdir: 0x105d8ff0, closedir: 0x105d8fc8,
                mkdir: 0x105d5d10, rename: 0x105d660c, unlink: 0x105d7198, rmdir: 0x105d68dc,
                mkfifo: 0x105db104, sh: 0x10b37afc, fcntl: None,
                property_get: 0x108cd318, property_set: 0x108cd30c,
            },
        ),
    ),
    bind(
        &[ota::P62LTE_3_111_038],
        release(
            "7389d0fdcfe2fe7774cfe9a80468f963557c2cf6640cfe262dd39376ac130e0c",
            &preferences::p62::P62LTE_3_111_038, (0x10ea3abc, 0x10a3fdc0), STAT32,
            Named { resolve: 0x18229070, finish: 0x182289da },
            Imports {
                task: Create(0x10602294), usleep: 0x105e8408, clock_gettime: 0x105fbf54, errno: 0x105d8694,
                open: 0x105d55fc, read: 0x105d5bd4, write: 0x105d688a, close: 0x105c9c2c,
                lseek: 0x105d52c4, stat: 0x105d6398, statfs: 0x105d65a8,
                opendir: 0x105d8570, readdir: 0x105d85d0, closedir: 0x105d85a8,
                mkdir: 0x105d52f0, rename: 0x105d5bec, unlink: 0x105d6778, rmdir: 0x105d5ebc,
                mkfifo: 0x105da6e4, sh: 0x10b36714, fcntl: None,
                property_get: 0x108cc548, property_set: 0x108cc53c,
            },
        ),
    ),
    bind(
        &[ota::P62LTE_3_112_036],
        release(
            "a16bfbe6afd5846d7221968105e8b39605b28e859019056332faac5f7d4d8b99",
            &preferences::p62::P62LTE_3_112_036, (0x10c5a824, 0x109419c8), STAT32,
            Named { resolve: 0x10c2d914, finish: 0x10c3550c },
            Imports {
                task: Allocated(0x10cead38), usleep: 0x1056dde8, clock_gettime: 0x1057ec70, errno: 0x105607a8,
                open: 0x105599a4, read: 0x10559862, write: 0x10560ae8, close: 0x10557fcc,
                lseek: 0x105595c8, stat: 0x105607c4, statfs: 0x105609c4,
                opendir: 0x10560d44, readdir: 0x10560da4, closedir: 0x10560d7c,
                mkdir: 0x10557c84, rename: 0x105578e4, unlink: 0x10560a84, rmdir: 0x10557550,
                mkfifo: 0x105613e0, sh: 0x10a2a4c8, fcntl: None,
                property_get: 0x107e49a4, property_set: 0x107e3602,
            },
        ),
    ),
    bind(
        &[ota::P62LTE_3_112_035],
        release(
            "f3b3b4b9fd673c0fa263a4917b8bc1bb7fdfa48c7f5dddf7a9ec4f2f007fb999",
            &preferences::p62::P62LTE_3_112_035, (0x10c5bcac, 0x10942a38), STAT32,
            Named { resolve: 0x10c2ed9c, finish: 0x10c36994 },
            Imports {
                task: Allocated(0x10cec1c0), usleep: 0x1056e668, clock_gettime: 0x1057f728, errno: 0x10561028,
                open: 0x10559eb4, read: 0x10559d72, write: 0x10561368, close: 0x105584dc,
                lseek: 0x10559ad8, stat: 0x10561044, statfs: 0x10561244,
                opendir: 0x105615c4, readdir: 0x10561624, closedir: 0x105615fc,
                mkdir: 0x10558194, rename: 0x10557df4, unlink: 0x10561304, rmdir: 0x10557a60,
                mkfifo: 0x10561c60, sh: 0x10a2b4f8, fcntl: None,
                property_get: 0x107e5a1c, property_set: 0x107e467a,
            },
        ),
    ),
    bind(
        &[ota::P62_3_102_036],
        release(
            "61c230ddab8f07715e0b5cefae058de11e0253d45c1e0615088d74b432d3a05c",
            &preferences::p62::P62_3_102_036, (0x10e35c90, 0x109e2618), STAT32,
            Named { resolve: 0x18229e48, finish: 0x182297b2 },
            Imports {
                task: Create(0x105c5e74), usleep: 0x105ad130, clock_gettime: 0x105c016c, errno: 0x1059df88,
                open: 0x1059b504, read: 0x1059bae4, write: 0x1059c83a, close: 0x1058f144,
                lseek: 0x1059b1ac, stat: 0x1059c334, statfs: 0x1059c544,
                opendir: 0x1059de80, readdir: 0x1059dee0, closedir: 0x1059deb8,
                mkdir: 0x1059b1d8, rename: 0x1059bafc, unlink: 0x1059c720, rmdir: 0x1059be54,
                mkfifo: 0x1059fdb0, sh: 0x10ad527c, fcntl: None,
                property_get: 0x10887e20, property_set: 0x10887e14,
            },
        ),
    ),
    bind(
        &[ota::P62_3_102_035],
        release(
            "aab5324beffb0e1627d7da3c65c255602d1e23d6bed31e4f6687465ebebd9456",
            &preferences::p62::P62_3_102_035, (0x10e37210, 0x109e3790), STAT32,
            Named { resolve: 0x18229e48, finish: 0x182297b2 },
            Imports {
                task: Create(0x105c700c), usleep: 0x105ada68, clock_gettime: 0x105c0a9c, errno: 0x1059e480,
                open: 0x1059b9fc, read: 0x1059bfdc, write: 0x1059cd32, close: 0x1058f640,
                lseek: 0x1059b6a4, stat: 0x1059c82c, statfs: 0x1059ca3c,
                opendir: 0x1059e378, readdir: 0x1059e3d8, closedir: 0x1059e3b0,
                mkdir: 0x1059b6d0, rename: 0x1059bff4, unlink: 0x1059cc18, rmdir: 0x1059c34c,
                mkfifo: 0x105a02a8, sh: 0x10ad67fc, fcntl: None,
                property_get: 0x10888fb8, property_set: 0x10888fac,
            },
        ),
    ),
];
