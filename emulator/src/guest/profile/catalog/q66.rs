//! Exact Band 11 AP imports. A shared package does not imply a shared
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
        layout: STAT32,
        log: RING,
        app_exit,
        imports,
    }
}

// Both APs use the same imports and settings addresses. Keep their
// hashes separate so provisioning still checks the exact selected AP.
#[rustfmt::skip]
const fn release_211_215(sha256: &'static str) -> Profile {
    release(
        sha256,
        &preferences::q66::Q66_211_215, 0xc6b92dc, 0xc5e5e74,
        Named { resolve: 0xc69fe10, finish: 0xc69f5dc },
        Imports {
            task: Create(0xc358024), usleep: 0xc34cc3c, clock_gettime: 0xc34d58c, errno: 0xc349538,
            open: 0xc342c98, read: 0xc33ff54, write: 0xc3404ce, close: 0xc3382c8,
            lseek: 0xc33fce0, stat: 0xc340308, statfs: 0xc3403b8,
            opendir: 0xc351748, readdir: 0xc34956a, closedir: 0xc34cd40,
            mkdir: 0xc33fd34, rename: 0xc33ff6c, unlink: 0xc34046c, rmdir: 0xc34024c,
            mkfifo: 0xc924c3c, sh: 0xc72262e, fcntl: None,
            property_get: 0xc8dd566, property_set: 0xc4af06a,
        },
    )
}

#[rustfmt::skip]
pub(super) static IMAGES: &[Binding] = &[
    bind(
        &[ota::Q66_4_100_139],
        release(
            "31ce82257f7c127950dc5070b86316730cf468a41f0d004559e41e7d923b2c74",
            &preferences::q66::Q66_139, 0xc6aca80, 0xc5e5c60,
            Named { resolve: 0xc69366c, finish: 0xc69b5ac },
            Imports {
                task: Create(0xc357f30), usleep: 0xc34cc3c, clock_gettime: 0xc34d58c, errno: 0xc349538,
                open: 0xc342c54, read: 0xc33d784, write: 0xc33dc4e, close: 0xc33818c,
                lseek: 0xc33d510, stat: 0xc33e92c, statfs: 0xc33db38,
                opendir: 0xc351748, readdir: 0xc34956a, closedir: 0xc34cd40,
                mkdir: 0xc33d564, rename: 0xc33d79c, unlink: 0xc33dbec, rmdir: 0xc33da7c,
                mkfifo: 0xc914ef4, sh: 0xc717016, fcntl: None,
                property_get: 0xc8cd796, property_set: 0xc4ae422,
            },
        ),
    ),
    bind(
        &[ota::Q66_4_100_155],
        release(
            "ea0bdf1920cb30223d616432af00565ca67622e6468328f5eab155f8cdc2fb9f",
            &preferences::q66::Q66_155, 0xc6aca70, 0xc5e5c60,
            Named { resolve: 0xc69365c, finish: 0xc69b59c },
            Imports {
                task: Create(0xc357f30), usleep: 0xc34cc3c, clock_gettime: 0xc34d58c, errno: 0xc349538,
                open: 0xc342c54, read: 0xc33d784, write: 0xc33dc4e, close: 0xc33818c,
                lseek: 0xc33d510, stat: 0xc33e92c, statfs: 0xc33db38,
                opendir: 0xc351748, readdir: 0xc34956a, closedir: 0xc34cd40,
                mkdir: 0xc33d564, rename: 0xc33d79c, unlink: 0xc33dbec, rmdir: 0xc33da7c,
                mkfifo: 0xc914ee4, sh: 0xc717006, fcntl: None,
                property_get: 0xc8cd786, property_set: 0xc4ae422,
            },
        ),
    ),
    bind(
        &[ota::Q66_4_100_177],
        release(
            "ff74c6f467529963b6afd40669437d8ec39a02e48c10d0893739847b3ba3dc2b",
            &preferences::q66::Q66_177, 0xc6aae48, 0xc5e30fc,
            Named { resolve: 0xc691a30, finish: 0xc699974 },
            Imports {
                task: Create(0xc358964), usleep: 0xc34cb8c, clock_gettime: 0xc34d4dc, errno: 0xc349488,
                open: 0xc342c1c, read: 0xc33d74c, write: 0xc33dc16, close: 0xc33818c,
                lseek: 0xc33d4d8, stat: 0xc33e8f4, statfs: 0xc33db00,
                opendir: 0xc351510, readdir: 0xc3494ba, closedir: 0xc34cc90,
                mkdir: 0xc33d52c, rename: 0xc33d764, unlink: 0xc33dbb4, rmdir: 0xc33da44,
                mkfifo: 0xc9132d4, sh: 0xc715366, fcntl: None,
                property_get: 0xc8cbabe, property_set: 0xc4adfb6,
            },
        ),
    ),
    bind(
        &[ota::Q66_4_100_179],
        release(
            "307adabe0ff61c77be73d045a8260e279cddd131c7a535a2678eb34199278a2b",
            &preferences::q66::Q66_179, 0xc6aaec8, 0xc5e317c,
            Named { resolve: 0xc691ab0, finish: 0xc6999f4 },
            Imports {
                task: Create(0xc358870), usleep: 0xc34cb8c, clock_gettime: 0xc34d4dc, errno: 0xc349488,
                open: 0xc342c1c, read: 0xc33d74c, write: 0xc33dc16, close: 0xc33818c,
                lseek: 0xc33d4d8, stat: 0xc33e8f4, statfs: 0xc33db00,
                opendir: 0xc351510, readdir: 0xc3494ba, closedir: 0xc34cc90,
                mkdir: 0xc33d52c, rename: 0xc33d764, unlink: 0xc33dbb4, rmdir: 0xc33da44,
                mkfifo: 0xc9133b4, sh: 0xc7153e6, fcntl: None,
                property_get: 0xc8cbb9e, property_set: 0xc4adfbe,
            },
        ),
    ),
    bind(
        &[ota::Q66_4_100_188],
        release(
            "d8c517e3e9a7414876492e940e3e9d5b19de35619ceace1c079e3e097499e325",
            &preferences::q66::Q66_188, 0xc6b1de4, 0xc5e85b4,
            Named { resolve: 0xc6984e4, finish: 0xc69fec0 },
            Imports {
                task: Create(0xc358024), usleep: 0xc34cc3c, clock_gettime: 0xc34d58c, errno: 0xc349538,
                open: 0xc342c94, read: 0xc33d7c4, write: 0xc33dc8e, close: 0xc33822c,
                lseek: 0xc33d550, stat: 0xc33e96c, statfs: 0xc33db78,
                opendir: 0xc351748, readdir: 0xc34956a, closedir: 0xc34cd40,
                mkdir: 0xc33d5a4, rename: 0xc33d7dc, unlink: 0xc33dc2c, rmdir: 0xc33dabc,
                mkfifo: 0xc91dea4, sh: 0xc71cb96, fcntl: None,
                property_get: 0xc8c4d5a, property_set: 0xc4af01e,
            },
        ),
    ),
    bind(
        &[ota::Q66_4_100_211],
        release_211_215("88b17bc5b6f7942985b59421ff0521ca37d14d51b388f0d8ad1ec2932e61126b"),
    ),
    bind(
        &[ota::Q66_4_100_215],
        release_211_215("32de1cbed9dcf46d49b6f47764663033eefb70627ebf580442e764e40d17a1a6"),
    ),
    bind(
        &[ota::Q66_4_100_230],
        release(
            "44388c5afac1381767abd2c5e72605cb78b3697d9a812233d8f89369953c5f7c",
            &preferences::q66::Q66_230, 0xc6ac3c8, 0xc5e36ec,
            Named { resolve: 0xc692fb0, finish: 0xc69aef4 },
            Imports {
                task: Create(0xc358024), usleep: 0xc34cc3c, clock_gettime: 0xc34d58c, errno: 0xc349538,
                open: 0xc342c54, read: 0xc33d784, write: 0xc33dc4e, close: 0xc33818c,
                lseek: 0xc33d510, stat: 0xc33e92c, statfs: 0xc33db38,
                opendir: 0xc351748, readdir: 0xc34956a, closedir: 0xc34cd40,
                mkdir: 0xc33d564, rename: 0xc33d79c, unlink: 0xc33dbec, rmdir: 0xc33da7c,
                mkfifo: 0xc914854, sh: 0xc7168e6, fcntl: None,
                property_get: 0xc8cd036, property_set: 0xc4ae046,
            },
        ),
    ),
    #[cfg(velalab_device_lab)]
    bind(
        &[ota::Q66GL_4_200_086],
        release(
            "1ba95430d93e67abbeb50861f98497d01330d782150e890bca4dcc8200ab1d4a",
            &preferences::q66::Q66GL_4_200_086, 0xc664370, 0xc5a65b4,
            Named { resolve: 0xc642344, finish: 0xc64b7d0 },
            Imports {
                task: Create(0xc34228c), usleep: 0xc339d88, clock_gettime: 0xc33f9e8, errno: 0xc3359dc,
                open: 0xc32fabc, read: 0xc32a120, write: 0xc32a5ea, close: 0xc324c44,
                lseek: 0xc329eac, stat: 0xc32b418, statfs: 0xc32a4d4,
                opendir: 0xc3359f4, readdir: 0xc335a6e, closedir: 0xc335a46,
                mkdir: 0xc329f00, rename: 0xc32a138, unlink: 0xc32a588, rmdir: 0xc32a418,
                mkfifo: 0xc8d0248, sh: 0xc6ceb84, fcntl: None,
                property_get: 0xc887ec6, property_set: 0xc4988e2,
            },
        ),
    ),
];
