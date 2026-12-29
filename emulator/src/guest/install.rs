//! A stopped instance owns its startup volume. Older BES boards boot from
//! persistent NOR. Boards loading -kernel on every boot use a derived AP
//! beside the original, so other firmware components still resolve normally.
use super::{
    profile::{LogReader, Profile, profile},
    romfs,
    wire::*,
};
use crate::{Device, read_json, replace, write_json};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

const SETTINGS: &str = "guest.json";
pub(crate) const ROM: &str = "guest.rom";
const KERNEL: &str = "guest-ap.bin";
const STOCK_KERNEL: &str = "vela_ap.bin";

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct GuestSettings {
    pub enabled: bool,
    /// Opt into confirmation of first pairing with this instance only and
    /// setting its initial language. Paired devices retain their locale.
    pub setup: Option<String>,
}
impl GuestSettings {
    pub(crate) fn validate(&self, board: &str, version: &str) -> Result<()> {
        let profile = profile(board, version)?;
        if let Some(locale) = &self.setup {
            ensure!(profile.pairing.is_some(), "当前固件尚未验证自动配对确认");
            ensure!(
                matches!(
                    locale.as_bytes(),
                    [b'a'..=b'z', b'a'..=b'z', b'_', b'A'..=b'Z', b'A'..=b'Z']
                ),
                "语言使用 xx_XX 格式，例如 zh_CN"
            );
        }
        Ok(())
    }

    pub fn development(locale: String) -> Self {
        Self {
            enabled: true,
            setup: Some(locale),
        }
    }
}

fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

fn service(d: &Device, profile: &Profile, flags: u32) -> Result<Vec<u8>> {
    let (_, mut rom) = super::image::code(d)?;
    for value in [
        MAGIC,
        ABI_TAG,
        profile.id(),
        flags,
        profile.layout.stat_size,
        profile.layout.realtime,
        u32::from(profile.layout.priority),
    ]
    .into_iter()
    .chain(profile.imports.words())
    .chain(
        profile
            .log
            .imports()
            .map(|(_, p)| p.map_or(0, |addr| addr | 1)),
    ) {
        rom.extend(value.to_le_bytes());
    }
    ensure!(
        rom.len() + ZONE_SIZE <= ROM_SIZE - 8,
        "Guest Tools 导入表过大"
    );
    if flags & SETUP != 0 {
        let zone = companion::host_zone()?;
        ensure!(zone.len() < ZONE_SIZE, "宿主机时区名称过长");
        rom.extend(zone.as_bytes());
    }
    rom.resize(ROM_SIZE - 8, 0);
    rom.extend(profile.layout.rom.to_le_bytes());
    rom.extend(profile.layout.ram.to_le_bytes());
    Ok(rom)
}

/// Refuse to replace a foreign startup script. Preserve all runtime writes
/// outside the init volume, including other changes within the AP slot.
fn prepare_nor(
    nor: &mut [u8],
    slot: usize,
    ap: &[u8],
    at: usize,
    volume: &[u8],
    enable: bool,
) -> Result<bool> {
    let image = nor
        .get_mut(slot..slot + ap.len())
        .context("实例 NOR 容量不足")?;
    let original = &ap[at..at + volume.len()];
    if image.iter().all(|&byte| byte == 0xff) {
        if !enable {
            return Ok(false);
        }
        image.copy_from_slice(ap);
    }
    let end = ap.len() - 256;
    ensure!(
        image[..64] == ap[..64] && image[end..] == ap[end..],
        "NOR 内的 AP 与实例固件不匹配"
    );
    let init = &mut image[at..at + volume.len()];
    ensure!(
        init == original || init == volume,
        "实例启动卷已被修改，保留原状"
    );
    let wanted = if enable { volume } else { original };
    if init == wanted {
        return Ok(false);
    }
    init.copy_from_slice(wanted);
    Ok(true)
}

impl Device {
    pub fn guest_settings(&self) -> Result<Option<GuestSettings>> {
        self.check_identity()?;
        let path = self.path.join(SETTINGS);
        if path.try_exists()? {
            Ok(Some(read_json(&path)?))
        } else {
            Ok(None)
        }
    }

    pub(super) fn guest_profile(&self) -> Result<Profile> {
        profile(&self.config.board, &self.config.version)
    }

    pub fn disable_guest(&self) -> Result<()> {
        let _lifecycle = self.lifecycle_lock()?;
        let _startup = self.startup_lock()?;
        if let Some(mut s) = self.guest_settings()? {
            s.enabled = false;
            self.stage_guest(Some(s))?;
        }
        Ok(())
    }

    /// None removes the instance installation. Disabling keeps its settings.
    pub fn configure_guest(&self, settings: Option<GuestSettings>) -> Result<()> {
        let _lifecycle = self.lifecycle_lock()?;
        let _startup = self.startup_lock()?;
        if let Some(s) = &settings {
            s.validate(&self.config.board, &self.config.version)?;
        }
        self.stage_guest(settings)
    }

    pub(crate) fn stage_guest(&self, settings: Option<GuestSettings>) -> Result<()> {
        let path = self.path.join(SETTINGS);
        let enable = settings.as_ref().is_some_and(|s| s.enabled);
        if !enable && !path.try_exists()? {
            return Ok(());
        }
        self.prepare_guest(
            settings.as_ref().unwrap_or(&GuestSettings::default()),
            false,
        )?;
        if let Some(settings) = settings {
            write_json(&path, &settings)
        } else {
            remove(&path)
        }
    }

    /// Under startup_lock, finish any interrupted volume change according to
    /// the saved setting. The worker only needs the kernel and active options.
    pub(crate) fn guest_boot(&self, debug: bool) -> Result<(&'static str, Option<GuestSettings>)> {
        let Some(settings) = self.guest_settings()? else {
            return Ok((STOCK_KERNEL, None));
        };
        if !settings.enabled {
            if self.path.join(ROM).try_exists()? {
                self.prepare_guest(&settings, false)?;
            }
            return Ok((STOCK_KERNEL, None));
        }
        Ok((self.prepare_guest(&settings, debug)?, Some(settings)))
    }

    fn prepare_guest(&self, settings: &GuestSettings, debug: bool) -> Result<&'static str> {
        let profile = self.guest_profile()?;
        let enable = settings.enabled;
        let mut flags = if debug { DEBUG } else { 0 };
        if settings.setup.is_some() {
            flags |= SETUP;
        }
        if matches!(profile.log.reader, LogReader::Ring) {
            flags |= INDEPENDENT_KMSG;
        }
        let mut ap = fs::read(self.path.join(STOCK_KERNEL))?;
        profile.verify(&ap)?;
        let (at, volume) = romfs::extended(&ap, profile.layout.rom)?;
        let rom = self.path.join(ROM);
        let kernel = self.path.join(KERNEL);
        // Validate the *actual* boot volume before touching any instance
        // file. A foreign NOR must not leave a pending installation that
        // would prevent the next ordinary boot.
        let mut boot = STOCK_KERNEL;
        let mut update = None;
        if let Some(offset) = profile.nor {
            let file = self.path.join("nor.img");
            let mut nor = fs::read(&file)?;
            if prepare_nor(&mut nor, offset, &ap, at, &volume, enable)? {
                update = Some((file, nor));
            }
        } else if enable {
            ap[at..at + volume.len()].copy_from_slice(&volume);
            if !kernel.try_exists()? || fs::read(&kernel)? != ap {
                update = Some((kernel.clone(), ap));
            }
            boot = KERNEL;
        }
        if enable {
            let code = service(self, &profile, flags)?;
            let path = self.path.join(SETTINGS);
            // A disabled setting plus guest.rom tells the next worker
            // to undo an interrupted first installation under its lock.
            if !path.try_exists()? {
                write_json(&path, &GuestSettings::default())?;
            }
            replace(&rom, &code)?;
        }
        if let Some((path, image)) = update {
            replace(&path, &image)?;
        }
        if !enable {
            remove(&kernel)?;
            remove(&rom)?;
        }
        Ok(boot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_then_restore_only_the_known_volume() -> Result<()> {
        let ap = vec![0x5a; 4096];
        let mut nor = vec![0xff; 8192];
        let volume = vec![0x66; 512];
        let apply = |nor: &mut [u8], enabled| prepare_nor(nor, 512, &ap, 128, &volume, enabled);
        assert!(apply(&mut nor, true)?);
        assert!(!apply(&mut nor, true)?);
        nor[3000] = 7;
        assert!(apply(&mut nor, false)?);
        assert_eq!(&nor[640..1152], &ap[128..640]);
        assert_eq!(nor[3000], 7);
        assert_eq!(nor[5000], 0xff);
        nor[640] = 9;
        let before = nor.clone();
        assert!(apply(&mut nor, true).is_err());
        assert_eq!(nor, before);
        Ok(())
    }

    #[tokio::test]
    #[ignore = "needs the n66 3.1.32 OTA and the built libexec/velalab-guest.elf"]
    async fn foreign_volume_never_publishes_a_recovery_marker() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let worker = Path::new(env!("CARGO_MANIFEST_DIR")).join("../libexec/velalab-emulator");
        let host = crate::Host::new(worker, "unused-qemu", dir.path());
        host.create("n66", Some("3.1.32"), "test", None, None)
            .await?;
        let d = host.device("test")?;
        let p = d.guest_profile()?;
        let slot = p.nor.unwrap();
        let path = d.path.join("nor.img");
        let ap = fs::read(d.path.join("vela_ap.bin"))?;
        let (at, volume) = romfs::extended(&ap, p.layout.rom)?;
        let mut nor = fs::read(&path)?;
        nor[slot..slot + ap.len()].copy_from_slice(&ap);
        let byte = slot + at + volume.len() - 1;
        nor[byte] ^= 1;
        fs::write(&path, &nor)?;
        let settings = Some(GuestSettings::development("zh_CN".into()));
        assert!(d.configure_guest(settings.clone()).is_err());
        assert!(d.guest_settings()?.is_none());
        assert!(!d.path.join(ROM).exists());
        assert_eq!(fs::read(&path)?, nor);

        nor[byte] ^= 1;
        fs::write(&path, &nor)?;
        d.configure_guest(settings)?;
        assert!(fs::read(&path)? != nor);
        d.configure_guest(None)?;
        assert_eq!(fs::read(path)?, nor);
        Ok(())
    }
}
