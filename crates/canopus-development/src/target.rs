//! The SDK's target names are independent of the watchface resource IDs.
//! This small static index also works before installing the SDK.
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{fs::File, io};
use velalab_emulator::{Device, Model};

#[derive(Debug, Clone, Serialize)]
pub struct Target {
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
        let target = Self::select(device.model(), device.firmware().version)?;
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

    pub(super) fn select(model: &Model, version: &str) -> Result<Self> {
        // A global board may share a watchface ID with a mainland model.
        // The board comes from Host::device, which also verifies its product.
        let board = model.board;
        let family = match board {
            "p65" => "redmi-watch",
            "n67" => "xiaomi-band-9-pro",
            "o66" | "o66nfc" => "xiaomi-band-10",
            "p67" => "xiaomi-band-10-pro",
            "q66" | "q66nfc" => "xiaomi-band-11",
            _ => anyhow::bail!("Canopus 开发环境未适配此机型或地区 {board}"),
        };
        // Watch 6 shares an installer directory with the redmi-watch
        // family, but the SDK target ID includes the model generation.
        let prefix = if board == "p65" {
            "redmi-watch-6"
        } else {
            family
        };
        let target_id = format!("{prefix}-{version}");
        let &(_, firmware_sha256) = TARGETS
            .iter()
            .chain([&WATCH_6])
            .find(|(id, _)| *id == target_id)
            .with_context(|| format!("Canopus 开发环境未适配 {board}@{version}"))?;
        Ok(Self {
            board,
            family,
            resource: model.astrobox_id,
            startup_note: match target_id.as_str() {
                WATCH_6_ID => Some(
                    "此目标仅验证开源开发版 cc4eb43。公开 Manager 2.1.1 无对应资源。开发版使用上游脚本的 -Oz 选项，实测 Debian LLVM 19.1.7。若配对页仍在，请先查看设备与安装回执。",
                ),
                "xiaomi-band-11-4.100.139" => Some(
                    "上游 cc4eb43 开发版缺少本固件的 WearPacket L2 后端。Linux 实测 Debian LLVM 19.1.7 可构建，Clang 23.1.0 失败。设备页面可显示正确目标，但未收到配对通道 CPC2 应答，无法据此部署本地模块。",
                ),
                "xiaomi-band-11-4.100.230" => Some(
                    "早期 Guest Tools 启动卷上有加载失败（-201）记录。保留原厂属性位置后，开源开发版已实测部署和激活模块。旧实例请正常关机后使用配套新版本启动，遇“待更新”先查看设备提示。仍需核对当前 CPC2 应答。",
                ),
                _ => None,
            },
            target_id,
            firmware_sha256,
        })
    }
}

// Developer-only. No Watch 6 package in the 2.1.1 resource index.
pub(super) const WATCH_6_ID: &str = "redmi-watch-6-3.100.031";
const WATCH_6: (&str, &str) = (
    WATCH_6_ID,
    "ad3701867dd2c6a74cfefd2f8506269471822a521479c92825c9d26558a13620",
);

// AstralSightStudios/Canopus cc4eb43, targets/*/target.toml.
// Only mainland combinations listed by the upstream 2.1.1 install guide.
// Neither an SDK entry nor an AP match establishes that a Supervisor is live.
pub(super) const TARGETS: &[(&str, &str)] = &[
    (
        "xiaomi-band-10-3.1.28",
        "fb726472416e99ba11d1c20ce8f0d4f0831a6e9a673d63bb5918e2c3921d8845",
    ),
    (
        "xiaomi-band-10-3.1.33",
        "f8d5e314c6297e43d24078c5dc1f3b7205612d9a49f8d29d2ec45a2f959b9df7",
    ),
    (
        "xiaomi-band-10-pro-3.101.036",
        "662d67f5e247e31e194d3161024890ba93b9d29d70b290fadb9aac8ce8ec3c81",
    ),
    (
        "xiaomi-band-10-pro-3.101.043",
        "519307675665e4866d722a8119a98589c397b614ac3294cb87bfc86de45756ec",
    ),
    (
        "xiaomi-band-11-4.100.139",
        "31ce82257f7c127950dc5070b86316730cf468a41f0d004559e41e7d923b2c74",
    ),
    (
        "xiaomi-band-11-4.100.155",
        "ea0bdf1920cb30223d616432af00565ca67622e6468328f5eab155f8cdc2fb9f",
    ),
    (
        "xiaomi-band-11-4.100.179",
        "307adabe0ff61c77be73d045a8260e279cddd131c7a535a2678eb34199278a2b",
    ),
    (
        "xiaomi-band-11-4.100.188",
        "d8c517e3e9a7414876492e940e3e9d5b19de35619ceace1c079e3e097499e325",
    ),
    (
        "xiaomi-band-11-4.100.211",
        "88b17bc5b6f7942985b59421ff0521ca37d14d51b388f0d8ad1ec2932e61126b",
    ),
    (
        "xiaomi-band-11-4.100.230",
        "44388c5afac1381767abd2c5e72605cb78b3697d9a812233d8f89369953c5f7c",
    ),
    (
        "xiaomi-band-9-pro-3.1.190",
        "3e264bc267431ec71843cc7c2e4acd928b9280ea39ee1cd888636adcebabf82f",
    ),
];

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
        assert!(watch.startup_note.unwrap().contains("-Oz"));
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
