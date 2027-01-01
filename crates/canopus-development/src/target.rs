//! The SDK's target names are independent of the watchface resource IDs.
//! This small static index also works before installing the SDK.
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{fs::File, io};
#[cfg(test)]
pub(super) use velalab_emulator::canopus_manager::TARGETS;
use velalab_emulator::{
    Device, Model,
    canopus_manager::{Profile, WATCH_6_ID},
};

#[derive(Debug, Clone, Serialize)]
pub struct Target {
    #[serde(skip)]
    pub(super) manager_path: Option<std::path::PathBuf>,
    pub board: &'static str,
    pub resource: &'static str,
    pub family: &'static str,
    pub target_id: String,
    pub firmware_sha256: &'static str,
    /// Known limitations, independent of any live device's current result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub startup_note: Option<&'static str>,
}

impl Target {
    pub fn resolve(device: &Device) -> Result<Self> {
        let profile = Self::profile(device.model(), device.firmware().version)?;
        let mut target = Self::from_profile(device.model(), &profile);
        target.manager_path = profile.package(device);
        // VelaLab keeps the imported stock AP alongside the writable images.
        // Never inspect a patched execution copy or depend on the OTA cache.
        let path = velalab_paths::instances()?
            .join(device.instance())
            .join("vela_ap.bin");
        let file = File::open(&path).with_context(|| format!("读取实例 AP {}", path.display()))?;
        target.check_ap(file)?;
        Ok(target)
    }

    fn check_ap(&self, mut source: impl io::Read) -> Result<()> {
        let mut hash = Sha256::new();
        io::copy(&mut source, &mut hash)?;
        let actual = hex::encode(hash.finalize());
        ensure!(
            actual == self.firmware_sha256,
            "实例 AP 与 {} 不匹配，期望 {}，实际 {actual}",
            self.target_id,
            self.firmware_sha256
        );
        Ok(())
    }

    fn profile(model: &Model, version: &str) -> Result<Profile> {
        Profile::select(model, version)
            .with_context(|| format!("Canopus 开发环境未适配 {}@{version}", model.board))
    }

    #[cfg(test)]
    pub(super) fn select(model: &Model, version: &str) -> Result<Self> {
        let profile = Self::profile(model, version)?;
        let mut target = Self::from_profile(model, &profile);
        target.manager_path = Some(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../emulator/canopus")
                .join(format!("{}.face", profile.target_id)),
        );
        Ok(target)
    }

    fn from_profile(model: &Model, profile: &Profile) -> Self {
        Self {
            manager_path: None,
            board: model.board,
            family: profile.family,
            resource: model.astrobox_id,
            startup_note: match profile.target_id {
                WATCH_6_ID => Some("此目标仅提供开发版 Manager，社区版 2.1.1 无对应资源。"),
                "xiaomi-band-11-4.100.139" => Some(
                    "此固件缺少 WearPacket L2 后端，开发版无法通过 CPC2 部署本地模块。请改用手环 11 的 4.100.155 或更新的受支持固件。",
                ),
                "xiaomi-band-11-4.100.230" => Some(
                    "早期 Guest Tools 启动卷上有加载失败（-201）记录。保留原厂属性位置后，开源开发版已实测部署和激活模块。旧实例请正常关机后使用配套新版本启动，遇“待更新”先查看设备提示。仍需核对当前 CPC2 应答。",
                ),
                _ => None,
            },
            target_id: profile.target_id.into(),
            firmware_sha256: profile.firmware_sha256,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn exact_mainland_coverage_and_distinct_nfc_resources() -> Result<()> {
        let mut targets = HashSet::new();
        for (boards, versions) in [
            (&["n67"][..], &["3.1.190"][..]),
            (&["o66", "o66nfc"], &["3.1.28", "3.1.33"]),
            (&["p67"], &["3.101.036", "3.101.043"]),
            (
                &["q66", "q66nfc"],
                &[
                    "4.100.139",
                    "4.100.155",
                    "4.100.179",
                    "4.100.188",
                    "4.100.211",
                    "4.100.230",
                ],
            ),
        ] {
            for version in versions {
                let first = Target::select(Model::find(boards[0])?, version)?;
                assert!(targets.insert(first.target_id.clone()));
                assert_eq!(hex::decode(first.firmware_sha256)?.len(), 32);
                for board in &boards[1..] {
                    let nfc = Target::select(Model::find(board)?, version)?;
                    assert_ne!(nfc.resource, first.resource);
                    assert_eq!(nfc.target_id, first.target_id);
                    assert_eq!(nfc.firmware_sha256, first.firmware_sha256);
                }
            }
        }
        assert_eq!(targets.len(), TARGETS.len());
        Ok(())
    }

    #[test]
    fn watch_6_has_only_one_developer_target_and_no_release() -> Result<()> {
        let model = Model::find("p65")?;
        let watch = Target::select(model, "3.100.031")?;
        assert_eq!(watch.family, "redmi-watch");
        assert_eq!(watch.resource, "xmrw6");
        assert_eq!(watch.target_id, WATCH_6_ID);
        assert_eq!(hex::decode(watch.firmware_sha256)?.len(), 32);
        assert!(watch.startup_note.unwrap().contains("仅提供开发版"));
        assert!(crate::release::digest(&watch).is_err());
        for version in ["3.100.043", "3.100.039", "3.100.31"] {
            assert!(Target::select(model, version).is_err());
        }
        assert!(Target::select(Model::find("p65gl")?, "3.100.031").is_err());
        Ok(())
    }

    #[test]
    fn notes_identify_the_exact_version_without_prejudging_a_live_session() -> Result<()> {
        for board in ["q66", "q66nfc"] {
            let model = Model::find(board)?;
            for (version, clue) in [("4.100.139", "L2"), ("4.100.230", "-201")] {
                let trial = Target::select(model, version)?;
                let note = trial.startup_note.unwrap();
                assert!(note.contains(clue));
                if version == "4.100.139" {
                    assert!(note.contains("CPC2") && note.contains("L2") && note.contains("部署"));
                } else {
                    assert!(
                        note.contains("CPC2")
                            && note.contains("Guest Tools")
                            && note.contains("待更新")
                    );
                }
                let value = serde_json::to_value(trial)?;
                assert!(value.get("startup_note").is_some());
                assert!(value.get("confirmed").is_none());
            }
            let other = Target::select(model, "4.100.188")?;
            assert!(serde_json::to_value(other)?.get("startup_note").is_none());
        }
        Ok(())
    }

    #[test]
    fn rejects_shared_resource_in_another_region_or_inexact_firmware() -> Result<()> {
        assert_eq!(
            Model::find("n67")?.astrobox_id,
            Model::find("n67gl")?.astrobox_id
        );
        assert!(Target::select(Model::find("n67gl")?, "3.1.190").is_err());
        for version in ["4.100", "4.100.180", "4.100.179-cn"] {
            assert!(Target::select(Model::find("q66")?, version).is_err());
        }
        let mut target = Target::select(Model::find("q66")?, "4.100.179")?;
        assert!(target.check_ap(&b"abc"[..]).is_err());
        target.firmware_sha256 = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        target.check_ap(&b"abc"[..])?;
        Ok(())
    }
}
