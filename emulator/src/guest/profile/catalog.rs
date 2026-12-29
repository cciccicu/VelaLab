//! The per-image registry. Only share a row when the complete AP,
//! startup volume, ABI and pairing controls have all been verified.
//! Instruction addresses are even. They are never probed at boot.
use super::{
    Imports, Layout,
    LogControl::{Builtin, Mask},
    LogReader::{Ring, Saved},
    Logging, Pairing, Profile,
};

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
    priority: 101,
    stat_size: 24,
    realtime: 0,
    rom: 0x0a000000,
    ram: 0x2a000000,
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

const CAPSULE_192: Pairing = Pairing {
    cancel: [96, 46],
    accept: [96, 444],
    expected: 0x032d5aeb,
    dark: false,
};
const CAPSULE_212: Pairing = Pairing {
    cancel: [106, 46],
    accept: [106, 474],
    expected: 0x705a06da,
    dark: false,
};
const RECT_336: Pairing = Pairing {
    cancel: [86, 436],
    accept: [250, 436],
    expected: 0xe42a8257,
    dark: false,
};
const RECT_432: Pairing = Pairing {
    cancel: [122, 458],
    accept: [310, 458],
    expected: 0xe42a8257,
    dark: false,
};
const RECT_432_BLUE: Pairing = Pairing {
    expected: 0x31c3fe02,
    ..RECT_432
};
const ROUND_466: Pairing = Pairing {
    cancel: [158, 382],
    accept: [310, 382],
    expected: 0x56859082,
    dark: false,
};
const ROUND_466_DARK: Pairing = Pairing {
    cancel: [159, 382],
    accept: [309, 382],
    expected: 0x96869016,
    dark: true,
};
const RECT_336_LARGE: Pairing = Pairing {
    cancel: [84, 432],
    accept: [252, 432],
    expected: 0xf73dda9a,
    dark: false,
};
const CAPSULE_212_TALL: Pairing = Pairing {
    cancel: [106, 49],
    accept: [106, 477],
    expected: 0x4481fd84,
    dark: false,
};
const ROUND_466_LIGHT: Pairing = Pairing {
    expected: 0xab006e54,
    ..ROUND_466
};
const ROUND_480: Pairing = Pairing {
    cancel: [165, 396],
    accept: [315, 396],
    expected: 0xe6e2bb9e,
    dark: false,
};

#[rustfmt::skip]
pub(super) fn lookup(board: &str, version: &str) -> Option<Profile> {
    Some(match (board, version) {
        ("n66" | "n66nfc", "3.1.32") => Profile {
            sha256: "9c02dab4020b2cc9666ee7d34cf27d311b76aadcec519a38361bbcbd94c53264",
            nor: Some(0x100000), layout: STAT24, pairing: Some(CAPSULE_192), log: saved(Some(0x0c227070)),
            imports: Imports {
                task: Create(0xc13ef48), usleep: 0xc1688d0, clock_gettime: 0xc13b1d8, errno: 0xc15f0c8,
                open: 0xc3942a0, read: 0xc393466, write: 0xc39349e, close: 0xc39025c,
                lseek: 0xc3932bc, stat: 0xc391f32, statfs: 0xc391f70,
                opendir: 0xc15f0e0, readdir: 0xc15f140, closedir: 0xc15f118,
                mkdir: 0xc39146c, rename: 0xc391974, unlink: 0xc3920fc, rmdir: 0xc391c58,
                mkfifo: 0xc503740, sh: 0xc1cad64, fcntl: None,
                property_get: 0xc3e6b08, property_set: 0xc3e4f7c,
            },
        },
        ("o66" | "o66nfc", "3.1.33") => Profile {
            sha256: "f8d5e314c6297e43d24078c5dc1f3b7205612d9a49f8d29d2ec45a2f959b9df7",
            nor: Some(0xa0000), layout: STAT24, pairing: Some(CAPSULE_212), log: RING,
            imports: Imports {
                task: Create(0xc0ed0a0), usleep: 0xc11ed98, clock_gettime: 0xc0ea200, errno: 0xc112e00,
                open: 0xc39547c, read: 0xc3955dc, write: 0xc395ac6, close: 0xc394d10,
                lseek: 0xc395374, stat: 0xc3959b8, statfs: 0xc3959f4,
                opendir: 0xc112e18, readdir: 0xc112e78, closedir: 0xc112e50,
                mkdir: 0xc3953c0, rename: 0xc39561c, unlink: 0xc395aa8, rmdir: 0xc3958fc,
                mkfifo: 0xc53a1a8, sh: 0xc17a4a8, fcntl: Some(0xc394d2c),
                property_get: 0xc4d3d90, property_set: 0xc4da8f4,
            },
        },
        ("n67", "3.1.190") => Profile {
            sha256: "3e264bc267431ec71843cc7c2e4acd928b9280ea39ee1cd888636adcebabf82f",
            nor: Some(0x80000), layout: STAT24, pairing: Some(RECT_336), log: saved(Some(0x0c152114)),
            imports: Imports {
                task: Create(0xc0c0010), usleep: 0xc0ee82c, clock_gettime: 0xc0bb094, errno: 0xc0e4120,
                open: 0xc37e30c, read: 0xc37f458, write: 0xc37f0fc, close: 0xc37dba4,
                lseek: 0xc37e1f4, stat: 0xc37fc38, statfs: 0xc37fc74,
                opendir: 0xc0e4138, readdir: 0xc0e4198, closedir: 0xc0e4170,
                mkdir: 0xc37e248, rename: 0xc37f490, unlink: 0xc37fe00, rmdir: 0xc37f774,
                mkfifo: 0xc4fdbbc, sh: 0xc103178, fcntl: None,
                property_get: 0xc49d7c0, property_set: 0xc497d3a,
            },
        },
        ("n62", "4.8.0") => Profile {
            sha256: "30ad2cbebc0b12849441e135508b7488899000c15eed6a85dd46c286c8559646",
            nor: None, layout: STAT24, pairing: Some(ROUND_466), log: RING,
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
        ("p65", "3.100.043") => Profile {
            sha256: "a19b601477569765103eaf468b937bd8026b4d68ffa5c896bde222a79e475858",
            nor: Some(0xc0000), layout: STAT24, pairing: Some(RECT_432_BLUE), log: RING,
            imports: Imports {
                task: Create(0xc4c8b78), usleep: 0xc5098b0, clock_gettime: 0xc4c205c, errno: 0xc4f793c,
                open: 0xc8bef00, read: 0xc8beaf0, write: 0xc8be040, close: 0xc8bdba8,
                lseek: 0xc8bc178, stat: 0xc8bd290, statfs: 0xc8beb78,
                opendir: 0xc4f7884, readdir: 0xc4f78ec, closedir: 0xc4f78c0,
                mkdir: 0xc8bd850, rename: 0xc8bdf88, unlink: 0xc8befd0, rmdir: 0xc8bbe78,
                mkfifo: 0xc4f8d48, sh: 0xc5ad858, fcntl: None,
                property_get: 0xcb93434, property_set: 0xcb93928,
            },
        },
        // The unpaired animation runs miwear at FIFO 102 long enough to
        // starve both the console and the mailbox on single-threaded TCG.
        ("q63", "4.101.020") => Profile {
            sha256: "b85ea1f94d907805b8af1e4b52329ef977c1833399a181b337caf74b15dcccc7",
            nor: None, layout: Layout { priority: 104, ..STAT32 }, pairing: Some(ROUND_466_DARK), log: RING,
            imports: Imports {
                task: Create(0x10872d8c), usleep: 0x10859a70, clock_gettime: 0x1086d5c0, errno: 0x1084a7bc,
                open: 0x10847de0, read: 0x108483b8, write: 0x1084906e, close: 0x1083c55c,
                lseek: 0x10847aa8, stat: 0x10848b7c, statfs: 0x10848d8c,
                opendir: 0x1084a6b6, readdir: 0x1084a716, closedir: 0x1084a6ee,
                mkdir: 0x10847ad4, rename: 0x108483d0, unlink: 0x10848f5c, rmdir: 0x108486a0,
                mkfifo: 0x1084c5c8, sh: 0x10e94e64, fcntl: None,
                property_get: 0x10beab54, property_set: 0x10beb018,
            },
        },
        ("o65m", "3.110.078") => Profile {
            sha256: "5854008a0df5e2d2a04e0dc1187403bcbf56c7b0254d6c5d589cbb311457f400",
            nor: None, layout: STAT24, pairing: Some(RECT_432), log: Logging { enable_info: Some(Mask(0x6060658c)), ..RING },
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
        ("n66" | "n66nfc", "3.1.35") => Profile {
            sha256: "03e838857f68a98688173053c19990571c44a561cbb90d92a7fa798c85a32522",
            nor: Some(0x100000), layout: STAT24, pairing: Some(CAPSULE_192), log: saved(Some(0x0c2260f8)),
            imports: Imports {
                task: Create(0xc13ef3c), usleep: 0xc1688c0, clock_gettime: 0xc13b1cc, errno: 0xc15f0b8,
                open: 0xc394420, read: 0xc3935e6, write: 0xc39361e, close: 0xc3903dc,
                lseek: 0xc39343c, stat: 0xc3920b2, statfs: 0xc3920f0,
                opendir: 0xc15f0d0, readdir: 0xc15f130, closedir: 0xc15f108,
                mkdir: 0xc3915ec, rename: 0xc391af4, unlink: 0xc39227c, rmdir: 0xc391dd8,
                mkfifo: 0xc5038e4, sh: 0xc1c85a8, fcntl: None,
                property_get: 0xc3e6c88, property_set: 0xc3e50fc,
            },
        },
        ("n67gl", "2.1.59") => Profile {
            sha256: "70e6ec72112965e496c00df811f433737fe62335e96c6d6cf2e5fd575132ab61",
            nor: Some(0x80000), layout: STAT24, pairing: Some(RECT_336), log: saved(None),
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
        ("p67", "3.101.043") => Profile {
            sha256: "519307675665e4866d722a8119a98589c397b614ac3294cb87bfc86de45756ec",
            nor: Some(0xc0000), layout: STAT32, pairing: Some(RECT_336_LARGE), log: Logging { enable_info: Some(Mask(0x0c1f0ce0)), ..RING },
            imports: Imports {
                task: Create(0xc208ad8), usleep: 0xc1f5d0c, clock_gettime: 0xc201fe0, errno: 0xc1e45bc,
                open: 0xc1d0a98, read: 0xc1d129c, write: 0xc1d2640, close: 0xc1b9e48,
                lseek: 0xc1d0524, stat: 0xc1d1e9c, statfs: 0xc1d2250,
                opendir: 0xc1e4528, readdir: 0xc1e4590, closedir: 0xc1e4564,
                mkdir: 0xc1d05e8, rename: 0xc1d12e8, unlink: 0xc1d2444, rmdir: 0xc1d1648,
                mkfifo: 0xc1e6d6c, sh: 0xc6ee7b4, fcntl: None,
                property_get: 0xc3da854, property_set: 0xc3dad64,
            },
        },
        ("q66" | "q66nfc", "4.100.179") => Profile {
            sha256: "307adabe0ff61c77be73d045a8260e279cddd131c7a535a2678eb34199278a2b",
            nor: Some(0xc0000), layout: STAT32, pairing: Some(CAPSULE_212_TALL), log: RING,
            imports: Imports {
                task: Create(0xc358870), usleep: 0xc34cb8c, clock_gettime: 0xc34d4dc, errno: 0xc349488,
                open: 0xc342c1c, read: 0xc33d74c, write: 0xc33dc16, close: 0xc33818c,
                lseek: 0xc33d4d8, stat: 0xc33e8f4, statfs: 0xc33db00,
                opendir: 0xc351510, readdir: 0xc3494ba, closedir: 0xc34cc90,
                mkdir: 0xc33d52c, rename: 0xc33d764, unlink: 0xc33dbb4, rmdir: 0xc33da44,
                mkfifo: 0xc9133b4, sh: 0xc7153e6, fcntl: None,
                property_get: 0xc8cbb9e, property_set: 0xc4adfbe,
            },
        },
        ("q66nfc" | "q66", "4.100.211") => Profile {
            sha256: "88b17bc5b6f7942985b59421ff0521ca37d14d51b388f0d8ad1ec2932e61126b",
            nor: Some(0xc0000), layout: STAT32, pairing: Some(CAPSULE_212_TALL), log: RING,
            imports: Imports {
                task: Create(0xc358024), usleep: 0xc34cc3c, clock_gettime: 0xc34d58c, errno: 0xc349538,
                open: 0xc342c98, read: 0xc33ff54, write: 0xc3404ce, close: 0xc3382c8,
                lseek: 0xc33fce0, stat: 0xc340308, statfs: 0xc3403b8,
                opendir: 0xc351748, readdir: 0xc34956a, closedir: 0xc34cd40,
                mkdir: 0xc33fd34, rename: 0xc33ff6c, unlink: 0xc34046c, rmdir: 0xc34024c,
                mkfifo: 0xc924c3c, sh: 0xc72262e, fcntl: None,
                property_get: 0xc8dd566, property_set: 0xc4af06a,
            },
        },
        ("o65m", "3.110.075") => Profile {
            sha256: "34483d1796430a60148b204188cf52f6951ecefff7d4c5f31a0705b0901b0597",
            nor: None, layout: STAT24, pairing: Some(RECT_432), log: Logging { enable_info: Some(Mask(0x6060658c)), ..RING },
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
        ("o65m", "3.110.029") => Profile {
            sha256: "5855970beb89ab811ee841ffb4d61bb414cc018a1a50350d245fd73a12031bb6",
            nor: None, layout: STAT24, pairing: Some(RECT_432), log: Logging { enable_info: Some(Mask(0x6060650c)), ..RING },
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
        ("n62car", "5.3.0") => Profile {
            sha256: "4f92fd88a7b3c8f8e22aa36c8c060faef241800b9bdcd53b37d1f9552d44a48c",
            nor: None, layout: STAT24, pairing: Some(ROUND_466), log: RING,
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
        ("n62cg", "5.4.0") => Profile {
            sha256: "fb5d9798d685718947b3a60a338ca1aa0821309ead033f417c3617148651ac47",
            nor: None, layout: STAT24, pairing: Some(ROUND_466), log: RING,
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
        ("n62lte", "4.7.0") => Profile {
            sha256: "ae71d608a3a55b75b2e6c296927b2d3b086e281a042517162bb42fd2bb6e2eed",
            nor: None, layout: STAT24, pairing: Some(ROUND_466), log: RING,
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
        ("o62", "3.201.79") => Profile {
            sha256: "cfcfe7de7c320c7188977a211fbf145af7b9122274502a5d2f31426eb89f81df",
            nor: None, layout: STAT24, pairing: Some(ROUND_466), log: RING,
            imports: Imports {
                task: Create(0x2c1f3518), usleep: 0x2c20dc10, clock_gettime: 0x2c1f1000, errno: 0x2c1fefec,
                open: 0x2c55d838, read: 0x2c55d5e0, write: 0x2c55d61a, close: 0x2c55af94,
                lseek: 0x2c55ceb0, stat: 0x2c55b592, statfs: 0x2c55b8ec,
                opendir: 0x2c1ff008, readdir: 0x2c1ff068, closedir: 0x2c1ff040,
                mkdir: 0x2c55bbb8, rename: 0x2c55bc7c, unlink: 0x2c55c3ee, rmdir: 0x2c55bf58,
                mkfifo: 0x2c71a8da, sh: 0x2c224cce, fcntl: None,
                property_get: 0x2c6a1968, property_set: 0x2c69de40,
            },
        },
        ("o62lte", "3.202.79") => Profile {
            sha256: "19c3b196413213acdb4d9fab7d902fcf5e3bae0f4dc17759d6368981c98c0703",
            nor: None, layout: STAT24, pairing: Some(ROUND_466), log: RING,
            imports: Imports {
                task: Create(0x2c1fe7a0), usleep: 0x2c20f1ac, clock_gettime: 0x2c1f9b54, errno: 0x2c204de4,
                open: 0x2c5b7584, read: 0x2c5b7304, write: 0x2c5b733e, close: 0x2c5b4a40,
                lseek: 0x2c5b6b98, stat: 0x2c5b50be, statfs: 0x2c5b5424,
                opendir: 0x2c204e00, readdir: 0x2c204e60, closedir: 0x2c204e38,
                mkdir: 0x2c5b5754, rename: 0x2c5b5818, unlink: 0x2c5b604e, rmdir: 0x2c5b5af4,
                mkfifo: 0x2c844ec8, sh: 0x2c251f80, fcntl: None,
                property_get: 0x2c7b075c, property_set: 0x2c7a94dc,
            },
        },
        ("o63", "3.100.032") => Profile {
            sha256: "a75f4f5b3a4e89adebdea3b1e0a9c7ea9091fcd1621db74656dcff353e7406c7",
            nor: None, layout: STAT24, pairing: Some(ROUND_466), log: RING,
            imports: Imports {
                task: Create(0x2c1f2058), usleep: 0x2c20bde4, clock_gettime: 0x2c1efb80, errno: 0x2c1fdd34,
                open: 0x2c54f440, read: 0x2c54f1e8, write: 0x2c54f222, close: 0x2c54d3bc,
                lseek: 0x2c54eb52, stat: 0x2c54d92c, statfs: 0x2c54d968,
                opendir: 0x2c1fdd50, readdir: 0x2c1fddb0, closedir: 0x2c1fdd88,
                mkdir: 0x2c54d4cc, rename: 0x2c54d590, unlink: 0x2c54da20, rmdir: 0x2c54d86c,
                mkfifo: 0x2c70b6ba, sh: 0x2c2f117a, fcntl: None,
                property_get: 0x2c69b428, property_set: 0x2c699a98,
            },
        },
        ("p65gl", "3.200.085") => Profile {
            sha256: "8efdd1867126c7ed4a674e0a0ce5f44d92d53b19da2e5acc532c5752cb0bd98b",
            nor: Some(0xc0000), layout: STAT24, pairing: Some(RECT_432_BLUE), log: RING,
            imports: Imports {
                task: Create(0xc4b6d50), usleep: 0xc4f79f8, clock_gettime: 0xc4b0994, errno: 0xc4e5adc,
                open: 0xc8acd90, read: 0xc8ac698, write: 0xc8ad1c8, close: 0xc8ab4a0,
                lseek: 0xc8abe00, stat: 0xc8acef8, statfs: 0xc8aaab8,
                opendir: 0xc4e5a24, readdir: 0xc4e5a8c, closedir: 0xc4e5a60,
                mkdir: 0xc8ab288, rename: 0xc8ad320, unlink: 0xc8ac8e0, rmdir: 0xc8aabf0,
                mkfifo: 0xc4e6ee8, sh: 0xc5fc63c, fcntl: None,
                property_get: 0xca8878c, property_set: 0xca88c80,
            },
        },
        ("o62gl", "5.4.2") => Profile {
            sha256: "44eaac5831cbae612ead1e371e26a5c142965605a8065605ec0db701a50b3c82",
            nor: None, layout: STAT24, pairing: Some(ROUND_466), log: RING,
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
        ("n62s", "3.111.032") => Profile {
            sha256: "86a8580db2f603101de017607b509b1968c10122c62c33323684bc13a54b9158",
            nor: None, layout: STAT24, pairing: Some(ROUND_466), log: RING,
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
        ("o65", "3.100.105") => Profile {
            sha256: "1e510ba5d1cfa5ff49e58aeb89ffcc39fe9742ac1331929c314ad69ee21f3174",
            nor: Some(0x80000), layout: STAT24, pairing: Some(RECT_432_BLUE), log: Logging { enable_info: Some(Builtin(0x0c300a98)), ..RING },
            imports: Imports {
                task: Spawn(0xc6d96c8), usleep: 0xc284088, clock_gettime: 0xc25b2c0, errno: 0xc2781c8,
                open: 0xc55b498, read: 0xc55b230, write: 0xc55b270, close: 0xc55a660,
                lseek: 0xc55a738, stat: 0xc558b56, statfs: 0xc558f30,
                opendir: 0xc2781e0, readdir: 0xc278240, closedir: 0xc278218,
                mkdir: 0xc5591a8, rename: 0xc559264, unlink: 0xc5596e0, rmdir: 0xc559544,
                mkfifo: 0xc6fd492, sh: 0xc2f8ce2, fcntl: None,
                property_get: 0xc696c7c, property_set: 0xc69589c,
            },
        },
        ("o62m", "3.1.115") => Profile {
            sha256: "c60ec97e12de3959b03a5963f05ade29f7843af835e83a528d4ef1b55f3d6428",
            nor: None, layout: STAT24, pairing: Some(ROUND_466_LIGHT), log: RING,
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
        ("n62w", "2.6.0") => Profile {
            sha256: "0e946be972597db779a3fc980fd3a553d037a8078cb97637ddd17b3e608cf709",
            nor: None, layout: PSRAM_WINDOW, pairing: Some(ROUND_466), log: saved(None),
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
        ("p62", "4.103.055") => Profile {
            sha256: "bdcb435f793d536f8eaf7397f72ce04d6bd1eac0efa82ecf199bc25d2026ff37",
            nor: None, layout: NUTTX_12_7, pairing: Some(ROUND_480), log: RING,
            imports: Imports {
                task: Create(0x10be61fc), usleep: 0x10bc688c, clock_gettime: 0x10be26bc, errno: 0x10bb3ad0,
                open: 0x10bbd6e0, read: 0x10bbb640, write: 0x10bbba80, close: 0x10bb3af0,
                lseek: 0x10bb3b24, stat: 0x10bb96dc, statfs: 0x10bb4b10,
                opendir: 0x10bbd724, readdir: 0x10bbb654, closedir: 0x10bb3ba2,
                mkdir: 0x10bbb0a4, rename: 0x10bbc718, unlink: 0x10bbc1a4, rmdir: 0x10bbbfb4,
                mkfifo: 0x10bb4c0c, sh: 0x1053f2ec, fcntl: None,
                property_get: 0x10cefb3c, property_set: 0x1085cbf8,
            },
        },
        ("p62lte", "4.113.071") => Profile {
            sha256: "bfcd1a26547e0c367e3b5117666efc9b2ff3044703bd994a451abc6601f9ffdc",
            nor: None, layout: NUTTX_12_7, pairing: Some(ROUND_480), log: RING,
            imports: Imports {
                task: Create(0x10cc8b20), usleep: 0x10ca9668, clock_gettime: 0x10cc5454, errno: 0x10c927e0,
                open: 0x10ca2c80, read: 0x10ca02f4, write: 0x10ca10fa, close: 0x10c9d976,
                lseek: 0x10c9e2b8, stat: 0x10c947a0, statfs: 0x10c9365c,
                opendir: 0x10ca2cc4, readdir: 0x10ca0308, closedir: 0x10c9d990,
                mkdir: 0x10c9eb54, rename: 0x10c9f9e4, unlink: 0x10c9f4de, rmdir: 0x10c9f2a8,
                mkfifo: 0x10c937c2, sh: 0x105a58e0, fcntl: None,
                property_get: 0x10de280c, property_set: 0x108f44fa,
            },
        },
        _ => return None,
    })
}
