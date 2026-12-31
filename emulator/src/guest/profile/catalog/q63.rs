//! S5 41 mm. The pairing animation runs miwear at FIFO 102, so the
//! debug mailbox needs a higher priority on single-threaded TCG.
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
        layout: Layout {
            priority: 104,
            ..STAT32
        },
        log: RING,
        app_exit,
        imports,
    }
}

#[rustfmt::skip]
pub(super) static IMAGES: &[Binding] = &[
    bind(
        &[ota::Q63_4_101_020],
        release(
            "b85ea1f94d907805b8af1e4b52329ef977c1833399a181b337caf74b15dcccc7",
            &preferences::q63::Q63_4_101_020, 0x11093aac, 0x10d7ff98,
            Named { resolve: 0x18213978, finish: 0x18212d24 },
            Imports {
                task: Create(0x10872d8c), usleep: 0x10859a70, clock_gettime: 0x1086d5c0, errno: 0x1084a7bc,
                open: 0x10847de0, read: 0x108483b8, write: 0x1084906e, close: 0x1083c55c,
                lseek: 0x10847aa8, stat: 0x10848b7c, statfs: 0x10848d8c,
                opendir: 0x1084a6b6, readdir: 0x1084a716, closedir: 0x1084a6ee,
                mkdir: 0x10847ad4, rename: 0x108483d0, unlink: 0x10848f5c, rmdir: 0x108486a0,
                mkfifo: 0x1084c5c8, sh: 0x10e94e64, fcntl: None,
                property_get: 0x10beab54, property_set: 0x10beb018,
            },
        ),
    ),
    bind(
        &[ota::Q63_4_101_026],
        release(
            "a31a4c08c4f7439720ffb97d801fe048c425fbd1501669366fd4889248fbbfa5",
            &preferences::q63::Q63_4_101_026, 0x11093a5c, 0x10d7ff48,
            Named { resolve: 0x18213978, finish: 0x18212d24 },
            Imports {
                task: Create(0x10872d8c), usleep: 0x10859a70, clock_gettime: 0x1086d5c0, errno: 0x1084a7bc,
                open: 0x10847de0, read: 0x108483b8, write: 0x1084906e, close: 0x1083c55c,
                lseek: 0x10847aa8, stat: 0x10848b7c, statfs: 0x10848d8c,
                opendir: 0x1084a6b6, readdir: 0x1084a716, closedir: 0x1084a6ee,
                mkdir: 0x10847ad4, rename: 0x108483d0, unlink: 0x10848f5c, rmdir: 0x108486a0,
                mkfifo: 0x1084c5c8, sh: 0x10e94e14, fcntl: None,
                property_get: 0x10beab54, property_set: 0x10beb018,
            },
        ),
    ),
    bind(
        &[ota::Q63_4_101_038],
        release(
            "e9a6c823999acd6ab524d94cd8992e0a7548f60734fb28e134c03fdf13ac7d61",
            &preferences::q63::Q63_4_101_038, 0x110884cc, 0x10d855b4,
            Named { resolve: 0x18213fe0, finish: 0x1821338c },
            Imports {
                task: Create(0x10875ecc), usleep: 0x1085c7e8, clock_gettime: 0x10870704, errno: 0x1084d224,
                open: 0x1084a848, read: 0x1084ae20, write: 0x1084bad6, close: 0x1083efc4,
                lseek: 0x1084a510, stat: 0x1084b5e4, statfs: 0x1084b7f4,
                opendir: 0x1084d11e, readdir: 0x1084d17e, closedir: 0x1084d156,
                mkdir: 0x1084a53c, rename: 0x1084ae38, unlink: 0x1084b9c4, rmdir: 0x1084b108,
                mkfifo: 0x1084f030, sh: 0x10e9de0c, fcntl: None,
                property_get: 0x10bee284, property_set: 0x10bee748,
            },
        ),
    ),
    #[cfg(velalab_device_lab)]
    bind(
        &[ota::Q63GL_4_201_050],
        release(
            "cbf2fb1e42520a1977aa196e646de7137e8ca04a1a6fd68d79561a2cb093d0c2",
            &preferences::q63::Q63GL_4_201_050, 0x10e4bd50, 0x10ad8d74,
            Named { resolve: 0x18213cd0, finish: 0x1821307c },
            Imports {
                task: Create(0x106316e8), usleep: 0x10618760, clock_gettime: 0x1062c1c4, errno: 0x10609748,
                open: 0x10606d54, read: 0x1060732c, write: 0x10607fe2, close: 0x105fb740,
                lseek: 0x10606a1c, stat: 0x10607af0, statfs: 0x10607d00,
                opendir: 0x10609642, readdir: 0x106096a2, closedir: 0x1060967a,
                mkdir: 0x10606a48, rename: 0x10607344, unlink: 0x10607ed0, rmdir: 0x10607614,
                mkfifo: 0x1060b554, sh: 0x10bc57f4, fcntl: None,
                property_get: 0x1095c794, property_set: 0x1095cc58,
            },
        ),
    ),
];
