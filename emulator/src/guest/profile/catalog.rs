//! The per-image registry. Only share a row when the complete AP,
//! startup volume, ABI and pairing controls have all been verified.
//! Instruction addresses are even. They are never probed at boot.
use super::{
    AppExit::{self, Foreground, Named},
    Confirmation, Imports, Layout,
    LogControl::{Builtin, Mask},
    LogReader::{Ring, Saved},
    Logging, Pairing, Profile,
};

use super::super::controls::catalog as preferences;
use crate::firmware::catalog as ota;
use crate::guest::{
    abi::PageLookup,
    data::{FLAT, NESTED},
};

mod n66;
mod n67;
mod o65;
mod o66;
mod p62;
mod p65;
mod p67;
mod q63;
#[cfg(velalab_device_lab)]
mod q65;
mod q66;
mod s4;

const RING: Logging = Logging {
    reader: Ring,
    enable_info: None,
};

const fn saved(sync: Option<u32>) -> Logging {
    Logging {
        reader: Saved { sync },
        enable_info: None,
    }
}

const STAT24: Layout = Layout {
    dirent_bytes: None,
    app_layout: None,
    priority: 101,
    stat_size: 24,
    realtime: 0,
    rom: 0x0a000000,
    ram: 0x2a000000,
};
const STAT24_NAME95: Layout = Layout {
    dirent_bytes: Some(95),
    ..STAT24
};
const STAT32: Layout = Layout {
    stat_size: 32,
    ..STAT24
};
const NUTTX_12_7: Layout = Layout {
    realtime: 1,
    ..STAT32
};
const PSRAM_WINDOW: Layout = Layout {
    rom: 0x2f000000,
    ram: 0x3b000000,
    ..STAT24
};

use super::super::abi::TaskApi::{Create, Spawn};

// These stock builds inline the system decision. A standalone
// framework response pairs successfully but can leave the reminder
// above every app. Complete the original prompt exactly once instead.
const RECT_432: Pairing = Pairing {
    cancel: [122, 458],
    accept: [310, 458],
    expected: 0xe42a8257,
};

const ROUND_466: Pairing = Pairing {
    cancel: [158, 382],
    accept: [310, 382],
    expected: 0x56859082,
};

// Model selection owns the allowed packages and their order. Here an
// immutable package digest maps to exactly one reviewed AP. Several
// packages can carry the same AP, including different regional releases.
struct Binding {
    packages: &'static [crate::Firmware],
    profile: Profile,
}

const fn bind(packages: &'static [crate::Firmware], profile: Profile) -> Binding {
    Binding { packages, profile }
}

fn bindings() -> impl Iterator<Item = &'static Binding> {
    [
        OTHER,
        n66::IMAGES,
        n67::IMAGES,
        o65::IMAGES,
        o66::IMAGES,
        p62::IMAGES,
        p65::IMAGES,
        p67::IMAGES,
        q63::IMAGES,
        #[cfg(velalab_device_lab)]
        q65::IMAGES,
        q66::IMAGES,
        s4::IMAGES,
    ]
    .into_iter()
    .flatten()
}

pub(in crate::guest) fn lookup(firmware: &crate::Firmware) -> Option<&'static Profile> {
    bindings()
        .find(|b| b.packages.iter().any(|fw| fw.sha256 == firmware.sha256))
        .map(|b| &b.profile)
}

#[cfg(test)]
#[test]
fn each_installed_package_has_one_reviewed_ap() {
    use std::collections::BTreeSet;
    let selected = crate::model::registered()
        .flat_map(|board| board.versions.iter().map(|fw| fw.sha256))
        .collect::<BTreeSet<_>>();
    let mut packages = BTreeSet::new();
    let mut images = BTreeSet::new();
    for binding in bindings() {
        assert!(!binding.packages.is_empty());
        assert!(
            images.insert(binding.profile.sha256),
            "duplicate AP {}",
            binding.profile.sha256
        );
        for fw in binding.packages {
            assert!(packages.insert(fw.sha256), "ambiguous OTA {}", fw.sha256);
        }
    }
    assert_eq!(selected, packages);
}

#[rustfmt::skip]
static OTHER: &[Binding] = &[
    bind(
        &[ota::N62_4_8_0],
        Profile {
            sha256: "30ad2cbebc0b12849441e135508b7488899000c15eed6a85dd46c286c8559646",
            app_exit: Named { resolve: 0x2c69b0ec, finish: 0x2c69d634 },
            confirmation: Confirmation::System { topic: 0x0022_0007, br_edr: 1, pending: 0x2c6c4274, finish: 0x2c5a1748 },
            controls: &preferences::N62,
            nor: None, layout: STAT24, log: RING,
            imports: Imports {
                task: Create(0x2c32c314), usleep: 0x2c347fa4, clock_gettime: 0x2c329f64, errno: 0x2c338300,
                open: 0x2c5ffc74, read: 0x2c5ff000, write: 0x2c5ff590, close: 0x2c5f939c,
                lseek: 0x2c5fedb8, stat: 0x2c5ff47c, statfs: 0x2c5ff4b8,
                opendir: 0x2c33831c, readdir: 0x2c33837c, closedir: 0x2c338354,
                mkdir: 0x2c5fee04, rename: 0x2c5ff03c, unlink: 0x2c5ff570, rmdir: 0x2c5ff3b8,
                mkfifo: 0x2c79782e, sh: 0x2c416e16, fcntl: None,
                property_get: 0x2c742494, property_set: 0x2c73f170,
            },
        },
    ),
    bind(
        &[ota::O65M_3_110_078],
        Profile {
            sha256: "5854008a0df5e2d2a04e0dc1187403bcbf56c7b0254d6c5d589cbb311457f400",
            app_exit: AppExit::Service { slot: 0x61a7d788, lookup: PageLookup::Standard, finish: 0x60ea5738 },
            confirmation: Confirmation::Screen(RECT_432),
            controls: &preferences::O65M_078,
            nor: None, layout: Layout { dirent_bytes: Some(96), app_layout: Some(NESTED), ..STAT24 }, log: Logging { enable_info: Some(Mask(0x6060658c)), ..RING },
            imports: Imports {
                task: Create(0x605c87a4), usleep: 0x6060bb18, clock_gettime: 0x605c0474, errno: 0x605f5e94,
                open: 0x60b75ffc, read: 0x60b766cc, write: 0x60b77a04, close: 0x60b728b4,
                lseek: 0x60b75aa8, stat: 0x60b77554, statfs: 0x60b77708,
                opendir: 0x605f5d04, readdir: 0x605f5d6c, closedir: 0x605f5d40,
                mkdir: 0x60b75b74, rename: 0x60b7674c, unlink: 0x60b778c4, rmdir: 0x60b76a90,
                mkfifo: 0x605f82c8, sh: 0x6084f9cc, fcntl: Some(0x60b74388),
                property_get: 0x6116ef34, property_set: 0x6116f4ac,
            },
        },
    ),
    bind(
        &[ota::N67GL_2_1_59],
        Profile {
            sha256: "70e6ec72112965e496c00df811f433737fe62335e96c6d6cf2e5fd575132ab61",
            app_exit: Foreground,
            confirmation: Confirmation::System { topic: 0x0022_0006, br_edr: 0, pending: 0x0c3f6d44, finish: 0x0c2c0dd4 },
            controls: &preferences::N67GL,
            nor: Some(0x80000), layout: STAT24, log: saved(None),
            imports: Imports {
                task: Create(0xc0bfb54), usleep: 0xc0eb044, clock_gettime: 0xc0bbe60, errno: 0xc0dfb6c,
                open: 0xc31ea9c, read: 0xc31ba10, write: 0xc31adb4, close: 0xc313de4,
                lseek: 0xc31b4a0, stat: 0xc31c100, statfs: 0xc31c13c,
                opendir: 0xc0dfb84, readdir: 0xc0dfbe4, closedir: 0xc0dfbbc,
                mkdir: 0xc31b4f4, rename: 0xc31ba48, unlink: 0xc31c2c8, rmdir: 0xc31bd2c,
                mkfifo: 0xc48a698, sh: 0xc1020f0, fcntl: None,
                property_get: 0xc434d10, property_set: 0xc43492a,
            },
        },
    ),
    bind(
        &[ota::O65M_3_110_075],
        Profile {
            sha256: "34483d1796430a60148b204188cf52f6951ecefff7d4c5f31a0705b0901b0597",
            app_exit: AppExit::Service { slot: 0x61a7d848, lookup: PageLookup::Standard, finish: 0x60ea57d8 },
            confirmation: Confirmation::Screen(RECT_432),
            controls: &preferences::O65M_075,
            nor: None, layout: STAT24, log: Logging { enable_info: Some(Mask(0x6060658c)), ..RING },
            imports: Imports {
                task: Create(0x605c87a4), usleep: 0x6060bb18, clock_gettime: 0x605c0474, errno: 0x605f5e94,
                open: 0x60b7600c, read: 0x60b7676c, write: 0x60b77aa4, close: 0x60b728c4,
                lseek: 0x60b75ab8, stat: 0x60b775f4, statfs: 0x60b777a8,
                opendir: 0x605f5d04, readdir: 0x605f5d6c, closedir: 0x605f5d40,
                mkdir: 0x60b75b84, rename: 0x60b767ec, unlink: 0x60b77964, rmdir: 0x60b76b30,
                mkfifo: 0x605f82c8, sh: 0x607f5dc4, fcntl: Some(0x60b74398),
                property_get: 0x6116efd4, property_set: 0x6116f54c,
            },
        },
    ),
    bind(
        &[ota::O65M_3_110_029],
        Profile {
            sha256: "5855970beb89ab811ee841ffb4d61bb414cc018a1a50350d245fd73a12031bb6",
            app_exit: AppExit::Service { slot: 0x61a6f358, lookup: PageLookup::Standard, finish: 0x60e9d370 },
            confirmation: Confirmation::Screen(RECT_432),
            controls: &preferences::O65M_029,
            nor: None, layout: STAT24, log: Logging { enable_info: Some(Mask(0x6060650c)), ..RING },
            imports: Imports {
                task: Create(0x605c87a4), usleep: 0x6060ba98, clock_gettime: 0x605c0474, errno: 0x605f5e14,
                open: 0x60b7015c, read: 0x60b7082c, write: 0x60b71b64, close: 0x60b6ca14,
                lseek: 0x60b6fc08, stat: 0x60b716b4, statfs: 0x60b71868,
                opendir: 0x605f5c84, readdir: 0x605f5cec, closedir: 0x605f5cc0,
                mkdir: 0x60b6fcd4, rename: 0x60b708ac, unlink: 0x60b71a24, rmdir: 0x60b70bf0,
                mkfifo: 0x605f8248, sh: 0x60763da4, fcntl: Some(0x60b6e4e8),
                property_get: 0x6116554c, property_set: 0x61165ac4,
            },
        },
    ),
    bind(
        &[ota::N62CAR_5_3_0],
        Profile {
            sha256: "4f92fd88a7b3c8f8e22aa36c8c060faef241800b9bdcd53b37d1f9552d44a48c",
            app_exit: Named { resolve: 0x2c6ca3b0, finish: 0x2c6ce5c8 },
            confirmation: Confirmation::System { topic: 0x0022_0007, br_edr: 1, pending: 0x2c70f2f4, finish: 0x2c5c6ec4 },
            controls: &preferences::N62CAR,
            nor: None, layout: STAT24, log: RING,
            imports: Imports {
                task: Create(0x2c335f54), usleep: 0x2c34c31c, clock_gettime: 0x2c332948, errno: 0x2c341a50,
                open: 0x2c627604, read: 0x2c625bb0, write: 0x2c626140, close: 0x2c61f788,
                lseek: 0x2c625968, stat: 0x2c62602c, statfs: 0x2c626068,
                opendir: 0x2c341a6c, readdir: 0x2c341acc, closedir: 0x2c341aa4,
                mkdir: 0x2c6259b4, rename: 0x2c625bec, unlink: 0x2c626120, rmdir: 0x2c625f68,
                mkfifo: 0x2c844018, sh: 0x2c416b4e, fcntl: None,
                property_get: 0x2c7d86ec, property_set: 0x2c7d416c,
            },
        },
    ),
    bind(
        &[ota::N62CG_5_4_0],
        Profile {
            sha256: "fb5d9798d685718947b3a60a338ca1aa0821309ead033f417c3617148651ac47",
            app_exit: Named { resolve: 0x2c6c962c, finish: 0x2c6cd274 },
            confirmation: Confirmation::System { topic: 0x0022_0007, br_edr: 1, pending: 0x2c70f14c, finish: 0x2c5c545c },
            controls: &preferences::N62CG,
            nor: None, layout: STAT24, log: RING,
            imports: Imports {
                task: Create(0x2c335f74), usleep: 0x2c34c33c, clock_gettime: 0x2c332968, errno: 0x2c341a70,
                open: 0x2c626064, read: 0x2c625de6, write: 0x2c625e20, close: 0x2c623054,
                lseek: 0x2c6252dc, stat: 0x2c623782, statfs: 0x2c623adc,
                opendir: 0x2c341a8c, readdir: 0x2c341aec, closedir: 0x2c341ac4,
                mkdir: 0x2c623da4, rename: 0x2c623e90, unlink: 0x2c624776, rmdir: 0x2c62420c,
                mkfifo: 0x2c8430a4, sh: 0x2c43ac80, fcntl: None,
                property_get: 0x2c7d8544, property_set: 0x2c7d3fc4,
            },
        },
    ),
    bind(
        &[ota::N62LTE_4_7_0],
        Profile {
            sha256: "ae71d608a3a55b75b2e6c296927b2d3b086e281a042517162bb42fd2bb6e2eed",
            app_exit: Named { resolve: 0x2c6c9ce4, finish: 0x2c6cdc4c },
            confirmation: Confirmation::System { topic: 0x0022_0007, br_edr: 1, pending: 0x2c70f3bc, finish: 0x2c5c6eb4 },
            controls: &preferences::N62LTE,
            nor: None, layout: STAT24, log: RING,
            imports: Imports {
                task: Create(0x2c335f74), usleep: 0x2c34c33c, clock_gettime: 0x2c332968, errno: 0x2c341a70,
                open: 0x2c6275fc, read: 0x2c625ba8, write: 0x2c626138, close: 0x2c61f780,
                lseek: 0x2c625960, stat: 0x2c626024, statfs: 0x2c626060,
                opendir: 0x2c341a8c, readdir: 0x2c341aec, closedir: 0x2c341ac4,
                mkdir: 0x2c6259ac, rename: 0x2c625be4, unlink: 0x2c626118, rmdir: 0x2c625f60,
                mkfifo: 0x2c8441e0, sh: 0x2c4313a4, fcntl: None,
                property_get: 0x2c7d878c, property_set: 0x2c7d420c,
            },
        },
    ),
    bind(
        &[ota::O62GL_5_4_2],
        Profile {
            sha256: "44eaac5831cbae612ead1e371e26a5c142965605a8065605ec0db701a50b3c82",
            app_exit: AppExit::Service { slot: 0x3c219ea8, lookup: PageLookup::Standard, finish: 0x2c7dc9b0 },
            confirmation: Confirmation::Screen(ROUND_466),
            controls: &preferences::O62GL,
            nor: None, layout: STAT24, log: RING,
            imports: Imports {
                task: Create(0x2c1ef53c), usleep: 0x2c21ac10, clock_gettime: 0x2c1e906c, errno: 0x2c20761c,
                open: 0x2c664564, read: 0x2c664bb4, write: 0x2c665eac, close: 0x2c661284,
                lseek: 0x2c663ff4, stat: 0x2c665a24, statfs: 0x2c665bd8,
                opendir: 0x2c207564, readdir: 0x2c2075cc, closedir: 0x2c2075a0,
                mkdir: 0x2c6640c0, rename: 0x2c664c5c, unlink: 0x2c665d94, rmdir: 0x2c664f98,
                mkfifo: 0x2c209790, sh: 0x2c24bc9c, fcntl: None,
                property_get: 0x2c880f9c, property_set: 0x2c881514,
            },
        },
    ),
    bind(
        &[ota::N62S_3_111_032],
        Profile {
            sha256: "86a8580db2f603101de017607b509b1968c10122c62c33323684bc13a54b9158",
            app_exit: Named { resolve: 0x2c75c2e4, finish: 0x2c75f59c },
            confirmation: Confirmation::System { topic: 0x0022_0007, br_edr: 1, pending: 0x2c7a3d48, finish: 0x2c642bac },
            controls: &preferences::N62S,
            nor: None, layout: STAT24, log: RING,
            imports: Imports {
                task: Spawn(0x2c8b53b0), usleep: 0x2c356348, clock_gettime: 0x2c339ce0, errno: 0x2c34a0cc,
                open: 0x2c6a74c4, read: 0x2c6a7738, write: 0x2c6ae7f8, close: 0x2c6a6c2c,
                lseek: 0x2c6a738c, stat: 0x2c6ae6e2, statfs: 0x2c6ae720,
                opendir: 0x2c34a0e8, readdir: 0x2c34a148, closedir: 0x2c34a120,
                mkdir: 0x2c6a73d8, rename: 0x2c6ae028, unlink: 0x2c6ae7d8, rmdir: 0x2c6ae3a4,
                mkfifo: 0x2c8db32c, sh: 0x2c4298da, fcntl: None,
                property_get: 0x2c867a54, property_set: 0x2c863178,
            },
        },
    ),
    bind(
        &[ota::O62M_3_1_115],
        Profile {
            sha256: "c60ec97e12de3959b03a5963f05ade29f7843af835e83a528d4ef1b55f3d6428",
            app_exit: Named { resolve: 0x60ad9394, finish: 0x60add824 },
            confirmation: Confirmation::System { topic: 0x0022_0007, br_edr: 1, pending: 0x60b1f6b4, finish: 0x6094aa1c },
            controls: &preferences::O62M,
            nor: None, layout: STAT24, log: RING,
            imports: Imports {
                task: Spawn(0x605d084c), usleep: 0x605e4474, clock_gettime: 0x605c7e24, errno: 0x605d384c,
                open: 0x609c27b4, read: 0x609c2a34, write: 0x609c3390, close: 0x609c1e88,
                lseek: 0x609c267e, stat: 0x609c3270, statfs: 0x609c32ac,
                opendir: 0x605d3868, readdir: 0x605d38c8, closedir: 0x605d38a0,
                mkdir: 0x609c26cc, rename: 0x609c2a50, unlink: 0x609c3370, rmdir: 0x609c2dd0,
                mkfifo: 0x605d3fd6, sh: 0x605f2d48, fcntl: Some(0x609c1eb0),
                property_get: 0x60d07c5a, property_set: 0x60d07b60,
            },
        },
    ),
    bind(
        &[ota::N62W_2_6_0],
        Profile {
            sha256: "0e946be972597db779a3fc980fd3a553d037a8078cb97637ddd17b3e608cf709",
            app_exit: Foreground,
            confirmation: Confirmation::Screen(ROUND_466),
            controls: &preferences::N62W,
            nor: None, layout: PSRAM_WINDOW, log: saved(None),
            imports: Imports {
                task: Create(0x2c327a2c), usleep: 0x2c34e698, clock_gettime: 0x2c321b0c, errno: 0x2c33cc5c,
                open: 0x2c6a126c, read: 0x2c6a17d0, write: 0x2c6a2934, close: 0x2c69e5a8,
                lseek: 0x2c6a0cec, stat: 0x2c6a24c8, statfs: 0x2c6a267c,
                opendir: 0x2c33cba4, readdir: 0x2c33cc0c, closedir: 0x2c33cbe0,
                mkdir: 0x2c6a0d88, rename: 0x2c6a1868, unlink: 0x2c6a282c, rmdir: 0x2c6a1bac,
                mkfifo: 0x2c33ecf4, sh: 0x2c37b808, fcntl: None,
                property_get: 0x2c714428, property_set: 0x2c714858,
            },
        },
    ),
];
