//! Duplicate guest storage, not the worker process or its host-side history.
use super::{Offline, check_companion, copy_image, provisioned_files, regular};
use crate::{ConfigUpdate, InstanceIdentity, SetupChange, StoredInstance, provision, write_json};
use anyhow::{Context, Result};
use std::{
    fs::{self, File},
    io::ErrorKind,
    path::Path,
};

fn copy(src: &Path, dest: &Path, name: &str, optional: bool) -> Result<()> {
    let input = src.join(name);
    if optional && fs::symlink_metadata(&input).is_err_and(|e| e.kind() == ErrorKind::NotFound) {
        return Ok(());
    }
    let mut new = File::options();
    new.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        new.mode(0o600);
    }
    let mut file = new.open(dest.join(name))?;
    copy_image(regular(&input)?, &mut file)?;
    file.sync_all()?;
    Ok(())
}

impl Offline {
    /// A fresh host UUID prevents stale handles, session subscriptions and
    /// installations from aliasing the source. The virtual hardware address
    /// and isolated peer records belong to the flash snapshot and must agree.
    pub fn clone_to(
        &self,
        name: &str,
        display_name: Option<String>,
    ) -> Result<InstanceIdentity> {
        let device = &self.device;
        let dest = device.host.path(name)?;
        let src = &device.path;
        check_companion(src)?;
        // The original owner's permission to confirm a first pairing was
        // scoped to one instance. A fresh instance needs its own opt-in.
        let (display_name, guest) = ConfigUpdate {
            display_name,
            development_setup: SetupChange::Clear,
            ..Default::default()
        }
        .apply(device.read_guest_settings()?)?;
        let stage = provision::prepare(&dest)?;
        let dir = stage.path();
        fs::create_dir(dir.join("companion"))?;
        for file in provisioned_files(device.model) {
            copy(src, dir, file, false).with_context(|| format!("复制实例文件 {file}"))?;
        }
        copy(src, dir, "companion/link-keys", true)?;
        if let Some(settings) = guest {
            settings.validate(device.model.board, device.firmware.version)?;
            write_json(&dir.join("guest.json"), &settings)?;
            // A disabled service can still have pending NOR cleanup.
            // The worker always rebuilds derived code before enabling it.
            if !settings.enabled {
                copy(src, dir, crate::guest::ROM, true)?;
            }
        }
        let mut identity = device.identity().clone();
        identity.display_name = display_name;
        let config = StoredInstance::new(identity);
        write_json(&dir.join("device.json"), &config)?;
        provision::publish(stage, &dest)?;
        Ok(config.identity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::offline::{live, tests::fixture};
    use crate::{DebugService, model::registered};
    use anyhow::ensure;

    #[test]
    fn every_board_gets_private_images_and_no_run_history() -> Result<()> {
        for model in registered() {
            let root = tempfile::tempdir()?;
            let d = fixture(root.path(), model.board)?;
            fs::create_dir(d.path.join("companion"))?;
            let files: Vec<_> = model
                .firmware_files
                .iter()
                .copied()
                .chain(model.images())
                .chain(model.is_xring().then_some("xring.json"))
                .chain(["companion/companion.json", "companion/link-keys"])
                .collect();
            for file in &files {
                fs::write(d.path.join(file), file)?;
            }
            fs::create_dir(d.path.join("runs"))?;
            fs::write(d.path.join("unrelated.txt"), b"user file")?;
            d.offline()?.clone_to("copy", Some("  测试副本 ".into()))?;
            let other = d.host.device("copy")?;
            assert_ne!(d.config.instance_id, other.config.instance_id);
            assert_eq!(other.display_name(), "测试副本");
            assert_eq!(other.identity().board, model.board);
            assert_eq!(other.identity().version, d.identity().version);
            assert_eq!(other.identity().mac, d.identity().mac);
            for unwanted in [
                "current.json",
                "runs",
                "lifecycle.lock",
                "starting.lock",
                "unrelated.txt",
            ] {
                assert!(!other.path.join(unwanted).exists());
            }
            for file in &files {
                let src = d.path.join(file);
                let dest = other.path.join(file);
                assert_eq!(fs::read(&dest)?, file.as_bytes());
                fs::write(&src, b"source")?;
                assert_eq!(fs::read(&dest)?, file.as_bytes());
                fs::write(dest, b"copy")?;
                assert_eq!(fs::read(src)?, b"source");
            }
        }
        Ok(())
    }

    #[test]
    fn debug_service_is_inherited_but_first_pair_permission_is_not() -> Result<()> {
        let root = tempfile::tempdir()?;
        let d = fixture(root.path(), "n66")?;
        fs::create_dir(d.path.join("companion"))?;
        for name in provisioned_files(d.model).chain([crate::guest::ROM]) {
            fs::write(d.path.join(name), b"fixture")?;
        }
        let (_, guest) = ConfigUpdate {
            debug_service: Some(DebugService::Enabled),
            development_setup: SetupChange::Set(crate::DevelopmentSetup {
                language: "zh_CN".into(),
            }),
            ..Default::default()
        }
        .apply(None)?;
        write_json(&d.path.join("guest.json"), &guest.unwrap())?;
        d.offline()?.clone_to("copy", None)?;
        let copy = d.host.device("copy")?;
        ensure!(d.config()?.development_setup.is_some());
        ensure!(copy.config()?.development_setup.is_none());
        ensure!(copy.config()?.debug_service == DebugService::Enabled);
        ensure!(!copy.path.join(crate::guest::ROM).exists());
        Ok(())
    }

    #[test]
    fn missing_storage_and_conflicts_never_publish_a_partial_copy() -> Result<()> {
        let root = tempfile::tempdir()?;
        let d = fixture(root.path(), "n66")?;
        fs::create_dir(d.path.join("companion"))?;
        let gate = d.offline()?;
        for name in ["../escape", "source", "missing"] {
            assert!(gate.clone_to(name, None).is_err());
        }
        assert_eq!(fs::read_dir(root.path())?.count(), 1);
        assert!(d.check_identity().is_ok());
        Ok(())
    }

    async fn paired_twins(board: &str, version: &str) -> Result<()> {
        const FILE: &str = "/data/clone-check.bin";
        let lab = live::Lab::create(board, version).await?;
        let source = &lab.device;
        live::online(source, async |s| {
            live::companion(&s).await?;
            live::put(&s, FILE, b"before", false).await
        })
        .await?;
        source.offline()?.clone_to("copy", None)?;
        let copy = source.host.device("copy")?;
        ensure!(copy.config()?.development_setup.is_none());
        ensure!(copy.config()?.debug_service == DebugService::Enabled);
        live::online(source, async |a| {
            live::online(&copy, async |b| {
                ensure!(a.id() != b.id());
                tokio::try_join!(live::companion(&a), live::companion(&b))?;
                live::check(&b, FILE, b"before").await?;
                live::put(&a, FILE, b"source-only", true).await?;
                live::check(&b, FILE, b"before").await?;
                live::put(&b, FILE, b"copy-only", true).await?;
                live::check(&a, FILE, b"source-only").await?;
                live::check(&b, FILE, b"copy-only").await
            })
            .await
        })
        .await?;
        for (d, expected) in [(source, b"source-only".as_slice()), (&copy, b"copy-only")] {
            live::online(d, async |s| live::check(&s, FILE, expected).await).await?;
        }
        lab.finish()
    }

    #[tokio::test]
    #[ignore = "needs n66@3.1.32, a built worker, QEMU and Guest Tools"]
    async fn n66_paired_twins_keep_independent_files_and_connections() -> Result<()> {
        paired_twins("n66", "3.1.32").await
    }

    #[tokio::test]
    #[ignore = "needs q66@4.100.179, a built worker, QEMU and Guest Tools"]
    async fn q66_paired_twins_keep_independent_files_and_connections() -> Result<()> {
        paired_twins("q66", "4.100.179").await
    }
}
