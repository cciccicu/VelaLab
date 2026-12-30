//! Verified AP bindings. These are even instruction addresses, not
//! function pointers. Thumb state is set when assembling the ROM.
use super::abi::Imports;
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};

pub(super) struct Profile {
    pub sha256: &'static str,
    pub nor: Option<usize>,
    pub layout: Layout,
    pub imports: Imports,
    pub confirmation: Confirmation,
    pub log: Logging,
    pub controls: &'static super::controls::Bindings,
}

#[derive(Clone, Copy)]
pub(super) struct Logging {
    pub reader: LogReader,
    /// Only when stock logging suppresses framework INFO on a fresh boot.
    pub enable_info: Option<LogControl>,
}

/// LTO may inline the C API into the stock setlogmask application.
#[derive(Clone, Copy)]
pub(super) enum LogControl {
    Mask(u32),
    Builtin(u32),
}

impl Logging {
    // Same order as Firmware, including absent slots.
    pub fn imports(self) -> [(&'static str, Option<u32>); 3] {
        let (mask, builtin) = match self.enable_info {
            Some(LogControl::Mask(addr)) => (Some(addr), None),
            Some(LogControl::Builtin(addr)) => (None, Some(addr)),
            None => (None, None),
        };
        [
            ("offline_log", self.reader.sync_entry()),
            ("setlogmask", mask),
            ("setlogmask_main", builtin),
        ]
    }
}

#[derive(Clone, Copy)]
pub(super) enum LogReader {
    /// Verified independent read cursors.
    Ring,
    /// Never read a destructive kernel log. Optionally request a flush
    /// via the stock offline_log built-in before making app decisions.
    Saved { sync: Option<u32> },
}

impl LogReader {
    pub fn sync_entry(self) -> Option<u32> {
        match self {
            Self::Ring => None,
            Self::Saved { sync } => sync,
        }
    }
}

/// Board memory window, NuttX ABI and service scheduling.
#[derive(Clone, Copy)]
pub(super) struct Layout {
    /// Maximum round-trippable UTF-8 component observed through readdir.
    pub dirent_bytes: Option<usize>,
    pub priority: u8,
    pub stat_size: u32, // offsetof(struct stat, st_size)
    pub realtime: u32,  // CLOCK_MONOTONIC follows CLOCK_REALTIME
    pub rom: u32,
    pub ram: u32,
}

/// Exactly one verified confirmation route for each AP image.
#[derive(Clone, Copy)]
pub(super) enum Confirmation {
    Screen(Pairing),
    System {
        topic: u32,
        br_edr: u32,
        pending: u32,
        finish: u32,
    },
    Framework {
        create: u32,
        confirm: u32,
        delete: u32,
    },
}

impl Confirmation {
    pub fn native(self) -> bool {
        !matches!(self, Self::Screen(_))
    }

    pub fn imports(self, flags: u32) -> [u32; 7] {
        if flags & super::wire::SETUP == 0 {
            return [0; 7];
        }
        match self {
            Self::System {
                topic,
                br_edr,
                pending,
                finish,
            } => [topic, br_edr, pending | 1, finish | 1, 0, 0, 0],
            Self::Framework {
                create,
                confirm,
                delete,
            } => [0, 0, 0, 0, create | 1, confirm | 1, delete | 1],
            Self::Screen(_) => [0; 7],
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Pairing {
    pub cancel: [u16; 2],
    pub accept: [u16; 2],
    pub expected: u32,
}

mod catalog;
pub(super) fn profile(board: &str, version: &str) -> Result<Profile> {
    catalog::lookup(board, version)
        .ok_or_else(|| anyhow::anyhow!("Guest Tools 尚未验证 {board}@{version}"))
}

impl Profile {
    pub fn verify(&self, ap: &[u8]) -> Result<()> {
        ensure!(
            hex::encode(Sha256::digest(ap)) == self.sha256,
            "实例 AP 与已验证的 Guest Tools 固件不一致"
        );
        Ok(())
    }

    pub fn id(&self) -> u32 {
        u32::from_str_radix(&self.sha256[..8], 16).unwrap()
    }
}

/// Review the imported NuttX entry points of an exact stock AP offline.
/// Addresses have the Thumb state bit cleared. No instance is opened.
pub fn firmware_bindings(
    board: &str,
    version: &str,
    ap: &[u8],
) -> Result<Vec<(&'static str, u32)>> {
    let profile = profile(board, version)?;
    profile.verify(ap)?;
    let mut bindings: Vec<_> = profile.imports.named().collect();
    for (name, address) in profile.log.imports() {
        if let Some(address) = address {
            bindings.push((name, address));
        }
    }
    Ok(bindings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn all_presets_have_unambiguous_abi_and_screen_geometry() -> Result<()> {
        let mut ids = HashMap::new();
        for board in crate::MODELS {
            for firmware in board.versions {
                let profile = profile(board.board, firmware.version)?;
                let digest = hex::decode(profile.sha256)?;
                assert_eq!(digest.len(), 32);
                if let Some(previous) = ids.insert(profile.id(), profile.sha256) {
                    assert_eq!(previous, profile.sha256, "conflicting wire image IDs");
                }
                let mut words = profile.imports.words();
                assert!(matches!(words.next(), Some(0 | 1)));
                for (name, addr) in profile.imports.named() {
                    assert!(addr != 0 && addr & 1 == 0, "unaligned import {name}");
                    assert_eq!(words.next(), Some(addr + 1), "missing Thumb bit on {name}");
                }
                if profile.imports.fcntl.is_none() {
                    assert_eq!(words.next(), Some(0), "missing null for optional fcntl");
                }
                assert_eq!(words.next(), None);
                for entry in profile
                    .log
                    .imports()
                    .into_iter()
                    .filter_map(|(_, address)| address)
                {
                    assert!(entry > 0 && entry & 1 == 0);
                }
                // --debug alone does not authorize paired initialization.
                use super::super::wire::{DEBUG, SETUP};
                for flags in [0, DEBUG] {
                    assert_eq!(profile.confirmation.imports(flags), [0; 7]);
                }
                let expected = match profile.confirmation {
                    Confirmation::System {
                        topic,
                        br_edr,
                        pending,
                        finish,
                    } => {
                        assert!(pending > 0 && finish > 0);
                        assert!(matches!(topic, 0x0022_0006 | 0x0022_0007));
                        assert!(br_edr <= 1);
                        [topic, br_edr, pending, finish, 0, 0, 0]
                    }
                    Confirmation::Framework {
                        create,
                        confirm,
                        delete,
                    } => {
                        assert!(create > 0 && confirm > 0 && delete > 0);
                        [0, 0, 0, 0, create, confirm, delete]
                    }
                    Confirmation::Screen(_) => [0; 7],
                };
                assert!(expected[2..].iter().all(|a| a & 1 == 0));
                let mut expected = expected;
                for address in &mut expected[2..] {
                    if *address != 0 {
                        *address |= 1;
                    }
                }
                for flags in [SETUP, SETUP | DEBUG] {
                    assert_eq!(profile.confirmation.imports(flags), expected);
                }
                let layout = profile.layout;
                assert_eq!(layout.rom as usize % super::super::wire::ROM_SIZE, 0);
                assert!(matches!(layout.stat_size, 24 | 32));
                assert!(layout.priority > 0);
                if let Confirmation::Screen(pairing) = profile.confirmation {
                    assert_ne!(pairing.accept, pairing.cancel);
                    for [x, y] in [pairing.cancel, pairing.accept] {
                        assert!((24..=board.screen[0] - 24).contains(&x));
                        assert!((24..=board.screen[1] - 24).contains(&y));
                    }
                }
            }
        }
        assert!(profile("n66", "0").is_err());
        Ok(())
    }
}
