//! Offline Canopus targets and finished developer Manager packages.
use crate::{Device, Model, guest::GuestSettings};
use anyhow::{Context, Result};
use serde::Serialize;
use std::{fs, path::PathBuf};

pub const REVISION: &str = "cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2";
pub const FACE_ID: &str = "000000000031";
pub(crate) const PENDING: &str = "pending-canopus.face";

/// Bundled development support for one board, independent of the running device.
#[derive(Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Support {
    /// 至少有一版固件支持 Canopus 模块开发。
    pub supported: bool,
    /// 不指定版本创建设备时，默认固件是否支持。
    pub default_supported: bool,
    /// 支持开发版 Manager 的固件版本，按设备列表顺序排列。
    pub versions: Vec<&'static str>,
}

impl Model {
    pub fn canopus_support(&self) -> Support {
        let versions: Vec<_> = self
            .versions
            .iter()
            .filter(|fw| {
                Profile::select(self, fw.version).is_some_and(|p| p.supports_development())
            })
            .map(|fw| fw.version)
            .collect();
        Support {
            supported: !versions.is_empty(),
            default_supported: versions.contains(&self.versions[0].version),
            versions,
        }
    }
}

pub struct Profile {
    pub family: &'static str,
    pub target_id: &'static str,
    pub firmware_sha256: &'static str,
}

impl Profile {
    pub fn select(model: &Model, version: &str) -> Option<Self> {
        // Global boards may share a watchface resource ID with another device.
        let family = match model.board {
            "p65" => "redmi-watch",
            "n67" => "xiaomi-band-9-pro",
            "o66" | "o66nfc" => "xiaomi-band-10",
            "p67" => "xiaomi-band-10-pro",
            "q66" | "q66nfc" => "xiaomi-band-11",
            _ => return None,
        };
        let prefix = if model.board == "p65" {
            "redmi-watch-6"
        } else {
            family
        };
        let &(target_id, firmware_sha256) = TARGETS
            .iter()
            .chain([&WATCH_6])
            .find(|(id, _)| id.rsplit_once('-') == Some((prefix, version)))?;
        Some(Self {
            family,
            target_id,
            firmware_sha256,
        })
    }

    fn supports_development(&self) -> bool {
        // This firmware has a community entry but no developer CPC2 transport.
        self.target_id != "xiaomi-band-11-4.100.139"
    }

    pub fn package(&self, device: &Device) -> Option<PathBuf> {
        self.supports_development().then(|| {
            device
                .host
                .executable
                .with_file_name("canopus")
                .join(format!("{}.face", self.target_id))
        })
    }
}

impl Device {
    // Only fresh images get a pending install. Reopening a device or changing
    // its preferences must never undo a user's decision to uninstall a face.
    pub(crate) fn stage_development(&self, guest: Option<GuestSettings>) -> Result<()> {
        if guest
            .as_ref()
            .is_some_and(|s| s.enabled && s.setup.is_some())
            && let Some(path) =
                Profile::select(self.model, self.firmware.version).and_then(|p| p.package(self))
        {
            fs::copy(&path, self.path.join(PENDING)).with_context(|| {
                format!(
                    "无法预装 Canopus 开发版 Manager，请检查 VelaLab 安装文件 {}",
                    path.display()
                )
            })?;
        }
        self.stage_guest(guest)
    }
}

// Developer-only. No Watch 6 package in the 2.1.1 resource index.
pub const WATCH_6_ID: &str = "redmi-watch-6-3.100.031";
const WATCH_6: (&str, &str) = (
    WATCH_6_ID,
    "ad3701867dd2c6a74cfefd2f8506269471822a521479c92825c9d26558a13620",
);

// AstralSightStudios/Canopus cc4eb43, targets/*/target.toml.
// Only mainland combinations listed by the upstream 2.1.1 install guide.
// Neither an SDK entry nor an AP match establishes that a Supervisor is live.
pub const TARGETS: &[(&str, &str)] = &[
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
