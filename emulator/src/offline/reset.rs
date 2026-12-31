//! Rebuild all device-owned images before replacing any old one. Keep the
//! existing lock files and run logs in place. A missing device.json prevents
//! a partially replaced set from being started, including after a crash.
use super::{Offline, check_companion, provisioned_files, regular};
use crate::{
    InstanceIdentity,
    model::{Factory, Selection},
    provision::{self, nor},
    write_json,
};
use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};
use tempfile::TempDir;

pub struct Reset {
    pub identity: InstanceIdentity,
    /// Replacement succeeded even if removing its private backup did not.
    pub cleanup_error: Option<anyhow::Error>,
}

impl Offline {
    /// Use only the requested full OTA or the recorded source. Missing
    /// sources are explicit errors and never trigger a new download.
    pub fn factory_reset(self, ota: Option<&Path>) -> Result<Reset> {
        let d = &self.device;
        let selected = Selection::from_identity(d.identity())?;
        let source = std::path::absolute(ota.unwrap_or_else(|| Path::new(&d.identity().firmware)))?;
        ensure!(source.is_file(), "需要原厂全量 OTA {}", source.display());
        ensure!(
            !source.canonicalize()?.starts_with(d.path.canonicalize()?),
            "请使用实例目录外的原厂全量 OTA"
        );
        let guest = d.read_guest_settings()?;
        if let Some(settings) = &guest {
            settings.validate(d.model.board, d.firmware.version)?;
        }
        let stage = tempfile::Builder::new()
            .prefix(".reset-")
            .tempdir_in(&d.path)?;
        let fresh = stage.path().join("new");
        fs::create_dir(&fresh)?;
        let _source_lock = crate::firmware::cache::hold(&source, ota.is_some())?;
        let mut config = provision::from_ota(&fresh, &source, selected, &mut |_| {})?;
        self.retain_hardware(&fresh)?;
        config.instance_id = d.config.instance_id;
        config.identity.mac.clone_from(&d.identity().mac);
        config
            .identity
            .display_name
            .clone_from(&d.identity().display_name);
        let staged = crate::Device {
            path: fresh.clone(),
            config,
            ..d.clone()
        };
        staged.stage_guest(guest)?;
        write_json(&fresh.join("device.json"), &staged.config)?;

        let cleanup_error = replace_set(&d.path, stage, owned_files(d.model))?;
        Ok(Reset {
            identity: staged.config.identity,
            cleanup_error,
        })
    }

    fn retain_hardware(&self, fresh: &Path) -> Result<()> {
        let d = &self.device;
        match d.model.factory {
            // XRING's virtual H4 address lives in device.json alone. Always
            // re-provision NVRAM and eMMC together.
            Factory::Xring => return Ok(()),
            Factory::LittleFs { .. } => return self.retain_factory_identity(fresh),
            _ => {}
        }
        let (name, size) = nor::factory_flash(d.model)?;
        let mut source = regular(&d.path.join(name))?;
        ensure!(
            source.metadata()?.len() == size as u64,
            "源 NOR 容量与机型不符"
        );
        let mut old = vec![0; size];
        source.read_exact(&mut old)?;
        let path = fresh.join(name);
        let mut new = fs::read(&path)?;
        nor::retain_record(d.model, &d.identity().mac, &old, &mut new)?;
        File::options().write(true).open(path)?.write_all(&new)?;
        Ok(())
    }
}

fn owned_files(model: &crate::Model) -> impl Iterator<Item = &'static str> {
    provisioned_files(model).chain([
        "companion/link-keys",
        "guest.json",
        crate::guest::ROM,
        "guest-ap.bin",
    ])
}

const ID: &str = "device.json";

fn exists(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn replace_set(
    dir: &Path,
    mut stage: TempDir,
    files: impl Iterator<Item = &'static str>,
) -> Result<Option<anyhow::Error>> {
    let new = stage.path().join("new");
    let old = stage.path().join("old");
    check_companion(dir)?;
    fs::create_dir(&old)?;
    fs::create_dir(old.join("companion"))?;
    let mut saved = Vec::new();
    let mut installed = Vec::new();
    let rename =
        |from: &Path, to: &Path, name: &'static str, log: &mut Vec<&'static str>| -> Result<()> {
            let source = from.join(name);
            ensure!(
                fs::symlink_metadata(&source)?.is_file(),
                "拒绝替换链接或特殊文件 {name}"
            );
            fs::rename(&source, to.join(name)).with_context(|| format!("替换实例文件 {name}"))?;
            log.push(name);
            Ok(())
        };
    // Prevent a panic, interruption or rollback failure from deleting the
    // only remaining copy. Publish device.json last in either direction.
    stage.disable_cleanup(true);
    let result: Result<()> = (|| {
        rename(dir, &old, ID, &mut saved)?;
        for name in files {
            if exists(&dir.join(name))? {
                rename(dir, &old, name, &mut saved)?;
            }
            if exists(&new.join(name))? {
                rename(&new, dir, name, &mut installed)?;
            }
        }
        rename(&new, dir, ID, &mut installed)
    })();
    let location = stage.path().to_owned();
    if let Err(error) = result {
        let rollback = || -> Result<()> {
            for name in installed.into_iter().rev() {
                fs::rename(dir.join(name), new.join(name))?;
            }
            for name in saved.into_iter().rev() {
                fs::rename(old.join(name), dir.join(name))?;
            }
            Ok(())
        };
        rollback().with_context(|| {
            format!(
                "恢复出厂失败（{error:#}）且未回滚，请保留 {}",
                location.display()
            )
        })?;
        stage.disable_cleanup(false);
        return Err(error).context("未恢复出厂，原实例已回滚");
    }
    Ok(stage
        .close()
        .with_context(|| format!("已恢复出厂，未清理备份 {}", location.display()))
        .err())
}

#[cfg(test)]
mod experiment;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::offline::{live, tests::fixture};

    #[test]
    fn failed_replacement_rolls_back_before_republishing_identity() -> Result<()> {
        let root = tempfile::tempdir()?;
        let d = fixture(root.path(), "n66")?;
        fs::create_dir(d.path.join("companion"))?;
        fs::write(d.path.join("nor.img"), b"old")?;
        fs::write(d.path.join("guest.rom"), b"old-service")?;
        fs::create_dir(d.path.join("nand.img"))?;
        let stage = tempfile::tempdir_in(&d.path)?;
        let new = stage.path().join("new");
        fs::create_dir(&new)?;
        fs::write(new.join("device.json"), b"new")?;
        fs::write(new.join("nor.img"), b"new")?;
        fs::write(new.join("guest.json"), b"new-service")?;
        let _guard = d.offline()?;
        let files = ["nor.img", "guest.rom", "guest.json", "nand.img"];
        assert!(replace_set(&d.path, stage, files.into_iter()).is_err());
        assert!(d.check_identity().is_ok());
        assert_eq!(fs::read(d.path.join("nor.img"))?, b"old");
        assert_eq!(fs::read(d.path.join("guest.rom"))?, b"old-service");
        assert!(!d.path.join("guest.json").exists());
        assert!(d.path.join("nand.img").is_dir());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "downloads n66@3.1.32 into an explicitly empty VELALAB_HOME"]
    async fn explicit_reset_source_is_protected_from_cleanup() -> Result<()> {
        use crate::firmware::cache::{inventory, managed};
        use crate::{ConfigUpdate, Host, Model};

        let home = velalab_paths::home()?;
        ensure!(
            std::env::var_os("VELALAB_HOME").is_some() && fs::read_dir(&home)?.next().is_none(),
            "请显式设置全新的空 VELALAB_HOME"
        );
        let host = Host::at_root(&std::env::current_dir()?)?;
        let cache = velalab_paths::firmware_cache()?;
        let fw = Model::select("n66", Some("3.1.32"))?.firmware;
        let source = cache.join(fw.filename());
        let id = host
            .create(
                "n66",
                Some(fw.version),
                "cache-reset",
                None,
                ConfigUpdate::default(),
            )
            .await?;
        let d = host.device("cache-reset")?;
        for ota in [None, Some(source.as_path())] {
            let reset = d.offline()?.factory_reset(ota)?;
            if let Some(e) = reset.cleanup_error {
                return Err(e);
            }
            assert_eq!(reset.identity.mac, id.mac);
            assert_eq!(
                inventory(&cache)?.files[fw.filename()].managed,
                ota.is_none()
            );
        }
        assert_eq!(managed::remove(&cache, fw)?, managed::Cleanup::Protected);
        assert_eq!(fs::metadata(source)?.len(), fw.bytes);
        Ok(())
    }

    async fn reset(board: &str, version: &str, paired: bool) -> Result<()> {
        const FILE: &str = "/data/reset-check.bin";
        let lab = if paired {
            live::Lab::create(board, version).await?
        } else {
            live::Lab::guest_only(board, version).await?
        };
        let d = &lab.device;
        let initial = d.config()?;
        // Compare fresh NVRAM states without exposing either image.
        let nvram = d
            .model
            .is_xring()
            .then(|| fs::read(d.path.join("xring.nvram")))
            .transpose()?;
        let factory = if matches!(d.model.factory, Factory::LittleFs { .. }) {
            Some(d.offline()?.factory_info()?)
        } else {
            None
        };
        ensure!(initial.development_setup.is_some() == paired);
        let volume = if d.model.is_xring() {
            "user_data"
        } else {
            "data"
        };
        let filename = FILE.strip_prefix("/data").unwrap();
        let session = live::online(d, async |s| {
            live::put(&s, FILE, b"before", false).await?;
            live::check(&s, FILE, b"before").await?;
            Ok(s.id().to_owned())
        })
        .await?;
        let bond = d.path.join("companion/link-keys");
        let peer = d.path.join("companion/companion.json");
        let bonded = bond.is_file();
        ensure!(!paired || bonded);
        let previous_peer = fs::read(&peer)?;
        let bad = lab.root.path().join("bad.bin");
        fs::write(&bad, b"PK\x03\x04broken")?;
        ensure!(d.offline()?.factory_reset(Some(&bad)).is_err());
        ensure!(bond.is_file() == bonded && d.check_identity().is_ok());
        ensure!(d.offline()?.files(volume)?.read(filename, 6)? == b"before");
        let result = d.offline()?.factory_reset(None)?;
        if let Some(e) = result.cleanup_error {
            return Err(e);
        }
        ensure!(result.identity.version == version && result.identity.board == board);
        ensure!(result.identity.mac == d.identity().mac);
        let rebuilt = d.check_identity()?;
        if let Some(previous) = nvram {
            ensure!(
                fs::read(rebuilt.path.join("xring.nvram"))? != previous,
                "玄戒 NVRAM 未更新"
            );
        }
        if let Some(id) = &factory {
            ensure!(
                &rebuilt.offline()?.factory_info()? == id,
                "重置后工厂标识变化"
            );
        }
        ensure!(rebuilt.config.instance_id == d.config.instance_id && rebuilt.config()? == initial);
        ensure!(
            rebuilt
                .offline()?
                .files(volume)?
                .list("/")?
                .iter()
                .all(|e| e.name != &filename[1..])
        );
        ensure!(!bond.exists() && fs::read(&peer)? != previous_peer);
        ensure!(d.logs_dir(&session).is_dir() && d.running()?.is_none());
        live::online(&rebuilt, async |s| {
            live::absent(&s, FILE).await?;
            if paired {
                ensure!(bond.is_file());
                live::companion(&s).await?;
            }
            Ok(())
        })
        .await?;
        if let Some(id) = factory {
            ensure!(
                rebuilt.offline()?.factory_info()? == id,
                "首次重新挂载后工厂标识变化"
            );
        }
        lab.finish()
    }

    #[tokio::test]
    #[ignore = "needs n66@3.1.32, a built worker, QEMU and Guest Tools"]
    async fn reset_n66_repeats_setup() -> Result<()> {
        reset("n66", "3.1.32", true).await
    }

    #[tokio::test]
    #[ignore = "needs q66@4.100.179, a built worker, QEMU and Guest Tools"]
    async fn reset_q66_repeats_setup() -> Result<()> {
        reset("q66", "4.100.179", true).await
    }

    #[tokio::test]
    #[ignore = "needs o62@3.101.47, a built worker, QEMU and Guest Tools"]
    async fn reset_o62_repeats_setup() -> Result<()> {
        reset("o62", "3.101.47", true).await
    }

    #[tokio::test]
    #[ignore = "needs o65m@3.110.078, a built worker, QEMU and Guest Tools"]
    async fn reset_o65m_rebuilds_xring_storage() -> Result<()> {
        reset("o65m", "3.110.078", false).await
    }
}
