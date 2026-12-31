//! Full AP identity and the corresponding system services.
use super::super::super::controls::Bindings;
use super::*;
use crate::guest::abi::PageLookup;
use crate::guest::profile::LogControl;

const fn release(
    sha256: &'static str,
    controls: &'static Bindings,
    (pending, finish): (u32, u32),
    layout: Layout,
    log_control: LogControl,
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
        layout,
        log: Logging {
            enable_info: Some(log_control),
            ..RING
        },
        app_exit,
        imports,
    }
}

#[rustfmt::skip]
pub(super) static IMAGES: &[Binding] = &[
    bind(
        &[ota::P67_3_101_021],
        release(
            "e3a9b4320fcdf333954e9e2dfa885791c66d326c50592c1f022612bb62312159",
            &preferences::p67::P67_021, (0xca7ec74, 0xc5be4cc), STAT32, Mask(0xc1e1148),
            AppExit::Service { slot: 0x200eafd8, lookup: PageLookup::Standard, finish: 0xca51cc4 },
            Imports {
                task: Create(0xc1f2e50), usleep: 0xc1e6174, clock_gettime: 0xc1ec834, errno: 0xc1d50c4,
                open: 0xc1c15a0, read: 0xc1c1da4, write: 0xc1c3148, close: 0xc1aabb8,
                lseek: 0xc1c102c, stat: 0xc1c29a4, statfs: 0xc1c2d58,
                opendir: 0xc1d5030, readdir: 0xc1d5098, closedir: 0xc1d506c,
                mkdir: 0xc1c10f0, rename: 0xc1c1df0, unlink: 0xc1c2f4c, rmdir: 0xc1c2150,
                mkfifo: 0xc1d7830, sh: 0xc6c65c4, fcntl: None,
                property_get: 0xc3bb538, property_set: 0xc3bba48,
            },
        ),
    ),
    bind(
        &[
            ota::P67_3_101_028,
            #[cfg(velalab_device_lab)]
            ota::P67TC_3_101_028,
        ],
        release(
            "bd222f3da1aadc6e510870c24039c2b1802cdc3f65fc8027e276163801eb8cf2",
            &preferences::p67::P67_028, (0xca810b4, 0xc5c0374), STAT32, Mask(0xc1e11c8),
            AppExit::Service { slot: 0x200eb058, lookup: PageLookup::Standard, finish: 0xca53f1c },
            Imports {
                task: Create(0xc1f2ed0), usleep: 0xc1e61f4, clock_gettime: 0xc1ec8b4, errno: 0xc1d5144,
                open: 0xc1c1620, read: 0xc1c1e24, write: 0xc1c31c8, close: 0xc1aac38,
                lseek: 0xc1c10ac, stat: 0xc1c2a24, statfs: 0xc1c2dd8,
                opendir: 0xc1d50b0, readdir: 0xc1d5118, closedir: 0xc1d50ec,
                mkdir: 0xc1c1170, rename: 0xc1c1e70, unlink: 0xc1c2fcc, rmdir: 0xc1c21d0,
                mkfifo: 0xc1d78b0, sh: 0xc6c85d4, fcntl: None,
                property_get: 0xc3bb5c0, property_set: 0xc3bbad0,
            },
        ),
    ),
    bind(
        &[ota::P67_3_101_036],
        release(
            "662d67f5e247e31e194d3161024890ba93b9d29d70b290fadb9aac8ce8ec3c81",
            &preferences::p67::P67_036, (0xca80ff4, 0xc5c09d4), STAT32, Mask(0xc1e11c8),
            AppExit::Service { slot: 0x200eb058, lookup: PageLookup::Standard, finish: 0xca53e5c },
            Imports {
                task: Create(0xc1f2ed0), usleep: 0xc1e61f4, clock_gettime: 0xc1ec8b4, errno: 0xc1d5144,
                open: 0xc1c1620, read: 0xc1c1e24, write: 0xc1c31c8, close: 0xc1aac38,
                lseek: 0xc1c10ac, stat: 0xc1c2a24, statfs: 0xc1c2dd8,
                opendir: 0xc1d50b0, readdir: 0xc1d5118, closedir: 0xc1d50ec,
                mkdir: 0xc1c1170, rename: 0xc1c1e70, unlink: 0xc1c2fcc, rmdir: 0xc1c21d0,
                mkfifo: 0xc1d78b0, sh: 0xc6c84a4, fcntl: None,
                property_get: 0xc3bb680, property_set: 0xc3bbb90,
            },
        ),
    ),
    bind(
        &[ota::P67_3_101_043],
        release(
            "519307675665e4866d722a8119a98589c397b614ac3294cb87bfc86de45756ec",
            &preferences::p67::P67_043, (0xca998d4, 0xc5e4158), Layout { dirent_bytes: Some(95), app_layout: Some(FLAT), ..STAT32 }, Mask(0xc1f0ce0),
            AppExit::Service { slot: 0x200eb658, lookup: PageLookup::Standard, finish: 0xca6c714 },
            Imports {
                task: Create(0xc208ad8), usleep: 0xc1f5d0c, clock_gettime: 0xc201fe0, errno: 0xc1e45bc,
                open: 0xc1d0a98, read: 0xc1d129c, write: 0xc1d2640, close: 0xc1b9e48,
                lseek: 0xc1d0524, stat: 0xc1d1e9c, statfs: 0xc1d2250,
                opendir: 0xc1e4528, readdir: 0xc1e4590, closedir: 0xc1e4564,
                mkdir: 0xc1d05e8, rename: 0xc1d12e8, unlink: 0xc1d2444, rmdir: 0xc1d1648,
                mkfifo: 0xc1e6d6c, sh: 0xc6ee7b4, fcntl: None,
                property_get: 0xc3da854, property_set: 0xc3dad64,
            },
        ),
    ),
    bind(
        &[ota::P67_4_103_053],
        release(
            "808c3c53f773611509011157305f69b183ef93986babdd007a36623008ca13b1",
            &preferences::p67::P67_4_103_053, (0xc8a99e4, 0xc8001dc), NUTTX_12_7, Builtin(0xc1c3a18),
            AppExit::Service { slot: 0x200eb21c, lookup: PageLookup::Extended, finish: 0xc86be20 },
            Imports {
                task: Create(0xca6a2fc), usleep: 0xca545cc, clock_gettime: 0xca61a5c, errno: 0xca40254,
                open: 0xca284b8, read: 0xca28e80, write: 0xca2a76c, close: 0xca2661c,
                lseek: 0xca27eb8, stat: 0xca29b30, statfs: 0xca29fc0,
                opendir: 0xca3e3b0, readdir: 0xca3e418, closedir: 0xca3e3ec,
                mkdir: 0xca27f7c, rename: 0xca28f60, unlink: 0xca2a488, rmdir: 0xca292d0,
                mkfifo: 0xca42c98, sh: 0xc1c3974, fcntl: None,
                property_get: 0xc54d850, property_set: 0xc54c4dc,
            },
        ),
    ),
    bind(
        &[ota::P67_4_103_060],
        release(
            "b9506f022a33fc54cc62af0458ae7f130e7b84f9e800d3e41279ac5c52cffa2f",
            &preferences::p67::P67_4_103_060, (0xc8ad154, 0xc802c9c), NUTTX_12_7, Builtin(0xc1c3bd8),
            AppExit::Service { slot: 0x200eb2ac, lookup: PageLookup::Extended, finish: 0xc86f268 },
            Imports {
                task: Create(0xca6da94), usleep: 0xca57d64, clock_gettime: 0xca651f4, errno: 0xca439ec,
                open: 0xca2bc50, read: 0xca2c618, write: 0xca2df04, close: 0xca29db4,
                lseek: 0xca2b650, stat: 0xca2d2c8, statfs: 0xca2d758,
                opendir: 0xca41b48, readdir: 0xca41bb0, closedir: 0xca41b84,
                mkdir: 0xca2b714, rename: 0xca2c6f8, unlink: 0xca2dc20, rmdir: 0xca2ca68,
                mkfifo: 0xca46430, sh: 0xc1c3b34, fcntl: None,
                property_get: 0xc54db58, property_set: 0xc54c7e8,
            },
        ),
    ),
    #[cfg(velalab_device_lab)]
    bind(
        &[ota::P67GL_3_201_026],
        release(
            "66701c11073aebbd1d925cb6e097aa56a3101fc747d9f0fc280cd250dce72a40",
            &preferences::p67::P67GL_3_201_026, (0xc7db124, 0xc547b04), STAT32, Mask(0xc1bea78),
            Foreground,
            Imports {
                task: Create(0xc1cf488), usleep: 0xc1c3a70, clock_gettime: 0xc1c8e70, errno: 0xc1b2e4c,
                open: 0xc19f398, read: 0xc19fb38, write: 0xc1a0f04, close: 0xc188d0c,
                lseek: 0xc19ee18, stat: 0xc1a07cc, statfs: 0xc1a0b80,
                opendir: 0xc1b2db8, readdir: 0xc1b2e20, closedir: 0xc1b2df4,
                mkdir: 0xc19eedc, rename: 0xc19fbe8, unlink: 0xc1a0d74, rmdir: 0xc19ff48,
                mkfifo: 0xc1b5568, sh: 0xc620c24, fcntl: None,
                property_get: 0xc36ed00, property_set: 0xc36f210,
            },
        ),
    ),
    #[cfg(velalab_device_lab)]
    bind(
        &[ota::P67GLN_3_201_016],
        release(
            "a3b856338683dcefa8913d8ccbd10f8b4472751d76a91c8dca21eb1c59ae2b65",
            &preferences::p67::P67GLN_3_201_016, (0xc7d0674, 0xc544478), STAT32, Mask(0xc1be9c8),
            Foreground,
            Imports {
                task: Create(0xc1cf3a0), usleep: 0xc1c39c0, clock_gettime: 0xc1c8d88, errno: 0xc1b2d9c,
                open: 0xc19f2e8, read: 0xc19fa88, write: 0xc1a0e54, close: 0xc188c5c,
                lseek: 0xc19ed68, stat: 0xc1a071c, statfs: 0xc1a0ad0,
                opendir: 0xc1b2d08, readdir: 0xc1b2d70, closedir: 0xc1b2d44,
                mkdir: 0xc19ee2c, rename: 0xc19fb38, unlink: 0xc1a0cc4, rmdir: 0xc19fe98,
                mkfifo: 0xc1b54b8, sh: 0xc61999c, fcntl: None,
                property_get: 0xc36ecb8, property_set: 0xc36f1c8,
            },
        ),
    ),
];
