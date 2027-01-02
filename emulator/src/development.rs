//! Native provisioning of *new* virtual development devices.
//! Storage conventions: MirageKit fda2da9, BindInfo / BindSeed. No copied
//! device databases, Bluetooth bonds or external provisioning tools.
//! Only the explicit guest option extends the stock startup volume.
mod unqlite;

use crate::{CreateProgress, Host, InstanceIdentity, Model, firmware, provision, write_json};
use anyhow::{Context, Result, ensure};
use std::{collections::BTreeMap, fs, path::Path};
use unqlite::database;

impl Host {
    /// Prepare a development image without preinstalled quick apps. This never starts a device.
    /// Guest settings are applied inside the unpublished staging directory.
    pub async fn create(
        &self,
        board: &str,
        version: Option<&str>,
        name: &str,
        ota: Option<&Path>,
        config: crate::ConfigUpdate,
    ) -> Result<InstanceIdentity> {
        self.create_with_progress(board, version, name, ota, config, |_| {})
            .await
    }

    /// Report actual work on the caller or image-building thread. Only a successful
    /// return means the instance was published. Keep the observer non-blocking.
    pub async fn create_with_progress(
        &self,
        board: &str,
        version: Option<&str>,
        name: &str,
        ota: Option<&Path>,
        config: crate::ConfigUpdate,
        mut report: impl FnMut(CreateProgress) + Send + 'static,
    ) -> Result<InstanceIdentity> {
        report(CreateProgress::Preparing);
        let selected = Model::select(Model::resolve(board)?.board, version)?;
        let (display_name, guest) = config.apply(None)?;
        let dest = self.path(name)?;
        if let Some(s) = &guest {
            s.validate(selected)?;
        }
        let explicit = ota.is_some();
        ensure!(
            explicit || !selected.model.requires_local_firmware(),
            "{} 仅支持从本地导入原厂全量 OTA 固件，不支持在线下载或使用缓存",
            selected.model.name
        );
        let host = self.clone();
        let instance = name.to_owned();
        let staging = provision::prepare(&dest)?;
        let (path, download) = match ota {
            Some(path) => {
                report(CreateProgress::Local);
                (std::path::absolute(path)?, None)
            }
            None => {
                firmware::fetch(
                    &velalab_paths::firmware_cache()?,
                    selected.firmware,
                    &mut report,
                )
                .await?
            }
        };
        let (staging, identity) = tokio::task::spawn_blocking(move || -> Result<_> {
            let dir = staging.path();
            let source = download.as_ref().map_or(path.as_path(), |tmp| tmp.path());
            ensure!(
                source.is_file(),
                "请提供原厂全量 OTA 文件 {}",
                source.display()
            );
            let _source_lock = firmware::cache::hold(source, explicit)?;
            report(CreateProgress::Verifying);
            let mut config = provision::from_ota(dir, source, selected, &mut report)
                .with_context(|| format!("从 {} 创建开发实例 {}", path.display(), instance))?;
            config.identity.display_name = display_name;
            if let Some(tmp) = download {
                firmware::cache::publish(tmp, &path, selected.firmware)?;
                config.identity.firmware = path.to_string_lossy().into_owned();
            }
            if let Some(settings) = guest {
                report(CreateProgress::Tools);
                let d = crate::Device {
                    host,
                    path: dir.to_owned(),
                    name: instance,
                    model: selected.model,
                    firmware: selected.firmware,
                    config,
                };
                d.stage_development(Some(settings))?;
                config = d.config;
            }
            report(CreateProgress::Saving);
            write_json(&dir.join("device.json"), &config)?;
            Ok((staging, config.identity))
        })
        .await??;
        // Only a caller still waiting for this creation can publish the instance.
        provision::publish(staging, &dest)?;
        Ok(identity)
    }
}

// Deliberately not Debug/Serialize. Only the one value needed by the virtual
// companion leaves the guest images, in the private instance directory.
pub(super) struct Binding {
    token: [u8; 16],
    beacon: [u8; 16],
    ir: [u8; 16],
    user: String,
}

impl Binding {
    pub(super) fn generate() -> Result<Self> {
        let mut binding = Self {
            token: [0; 16],
            beacon: [0; 16],
            ir: [0; 16],
            user: String::new(),
        };
        getrandom::fill(&mut binding.token)?;
        getrandom::fill(&mut binding.beacon)?;
        getrandom::fill(&mut binding.ir)?;
        // The record database stores an eight-digit virtual user in packed BCD.
        binding.user = (10_000_000 + getrandom::u32()? % 90_000_000).to_string();
        Ok(binding)
    }

    fn properties(&self) -> [(&'static str, String); 8] {
        [
            ("persist.miwear_token_key", hex::encode(self.token)),
            ("persist.miwear_user_id", self.user.clone()),
            ("persist.miwear_beacon_key", hex::encode(self.beacon)),
            ("persist.miwear_ir_key", hex::encode(self.ir)),
            ("persist.miwear_seqnum", "1".into()),
            ("persist.setup_wizard", "1".into()),
            ("persist.miwear_companion_device_type", "0".into()),
            // The emulated HCI bridge's local BD_ADDR, in guest byte order.
            ("persist.miwear_companion_device_mac", "010000eeffc0".into()),
        ]
    }

    pub(super) fn append_factory(&self, text: &mut String) {
        for (key, value) in self.properties() {
            text.push_str(key);
            text.push('=');
            text.push_str(&value);
            text.push('\n');
        }
    }

    pub(super) fn data_files(&self) -> Result<BTreeMap<&'static str, Vec<u8>>> {
        // Properties include both terminators. MiWear records are binary and
        // use unterminated keys. Neither database contains a BT link key.
        self.data_files_with(&[])
    }

    pub(super) fn data_files_with(
        &self,
        platform: &[(&str, &str)],
    ) -> Result<BTreeMap<&'static str, Vec<u8>>> {
        let props: Vec<_> = self
            .properties()
            .into_iter()
            .chain(platform.iter().map(|&(k, v)| (k, v.to_owned())))
            .map(|(k, v)| (format!("{k}\0"), v + "\0"))
            .collect();

        let persist = database(props.iter().map(|(k, v)| (k.as_bytes(), v.as_bytes())))?;
        let user = hex::decode(&self.user)?;
        let record = database([
            ("miwear_token_key".as_bytes(), self.token.as_slice()),
            (b"miwear_beacon_key", &self.beacon),
            (b"miwear_ir_key", &self.ir),
            (b"miwear_user_id", &user),
        ])?;
        Ok(BTreeMap::from([
            ("persist.db", persist),
            ("misc/bt/miwear_record.db", record),
        ]))
    }

    pub(super) fn write_companion(&self, dir: &Path) -> Result<()> {
        let path = dir.join("companion");
        fs::create_dir(&path)?;
        write_json(
            &path.join("companion.json"),
            &serde_json::json!({"authkey":hex::encode(self.token)}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use memchr::memmem::find;

    #[test]
    fn private_records_match_only_the_new_virtual_device() -> Result<()> {
        let first = Binding::generate()?;
        let second = Binding::generate()?;
        let images = first.data_files()?;
        let mut text = String::new();
        first.append_factory(&mut text);
        let dir = tempfile::tempdir()?;
        first.write_companion(dir.path())?;
        let host: serde_json::Value =
            crate::read_json(&dir.path().join("companion/companion.json"))?;
        assert!(host["authkey"] == hex::encode(first.token));
        assert!(!dir.path().join("companion/link-keys").exists());
        let persist = &images["persist.db"];
        let record = &images["misc/bt/miwear_record.db"];
        for key in [first.token, first.beacon, first.ir] {
            let hex = hex::encode(key);
            assert!(text.contains(&hex));
            assert!(find(persist, hex.as_bytes()).is_some());
            assert!(find(record, &key).is_some());
        }
        assert!(find(record, &hex::decode(first.user)?).is_some());
        for key in [second.token, second.beacon, second.ir] {
            assert!(find(record, &key).is_none());
            assert!(find(persist, hex::encode(key).as_bytes()).is_none());
        }
        assert!(database([(b"x".as_slice(), vec![0; 4096].as_slice())]).is_err());
        Ok(())
    }

    #[tokio::test]
    async fn failed_create_leaves_no_instance_or_modified_input() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let instances = dir.path().join("instances");
        let host = Host::new("unused-worker", "unused-qemu", &instances);
        let ota = dir.path().join("bad.bin");
        let original = b"PK\x03\x04incomplete";
        fs::write(&ota, original)?;
        assert!(
            host.create("o66", None, "broken", Some(&ota), Default::default())
                .await
                .is_err()
        );
        assert!(
            host.create(
                "o66",
                None,
                "bad-name",
                Some(dir.path()),
                Default::default()
            )
            .await
            .is_err()
        );
        assert!(
            host.create("o66", None, "../outside", Some(&ota), Default::default())
                .await
                .is_err()
        );
        assert!(host.devices()?.is_empty());
        assert!(fs::read_dir(instances)?.next().is_none());
        assert_eq!(fs::read(ota)?, original);
        Ok(())
    }
}
