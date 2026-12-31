//! Optional consumer of the public Guest Tools file API. These observations
//! also work with a missing or inactive Supervisor. Only the paired Canopus
//! protocol can confirm its running target, modules and safe mode.
use crate::{
    CanopusInfo, Module, Session,
    guest::{GuestEntry, GuestError},
    overview::observe,
};
use anyhow::Result;
use serde::Serialize;
use std::collections::BTreeMap;

const DATA: &str = "/data/canopus";

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct CanopusEnvironment {
    /// Installed watchface ID to packaged Supervisor targets. This is
    /// inventory, never proof that an image is loaded or compatible.
    pub installers: BTreeMap<String, Vec<String>>,
    pub device_node: bool,
    pub data_directory: bool,
    pub registry_bytes: Option<u64>,
    pub inbox: Vec<String>,
    pub module_data: Vec<String>,
    pub resources: Vec<String>,
}

// Only ENOENT is evidence of absence. In particular, a busy device,
// unsupported mount or disconnected transport must stay an error.
fn optional<T>(value: Result<T>) -> Result<Option<T>> {
    match value {
        Err(e) if matches!(e.downcast_ref::<GuestError>(), Some(GuestError(-2))) => Ok(None),
        other => other.map(Some),
    }
}

// Built-in VWF packages extract resources into v<version_code>/ next to
// resource.bin. Public Manager 2.1.1 uses the flat layout instead. Inventory
// only these two levels. Never descend into arbitrary watchface directories.
fn version_folder(entry: &GuestEntry) -> bool {
    entry.kind == 4
        && entry
            .name
            .strip_prefix('v')
            .is_some_and(|v| v.parse::<u32>().is_ok_and(|code| code.to_string() == v))
}

fn targets(entries: Vec<GuestEntry>) -> Vec<String> {
    let mut out = Vec::new();
    for entry in entries {
        if entry.kind == 8
            && let Some(target) = entry
                .name
                .strip_prefix("canopus_supervisor-")
                .and_then(|n| n.strip_suffix(".bin"))
            && !target.is_empty()
            && target
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            out.push(target.to_owned());
        }
    }
    out.sort();
    out.dedup();
    out
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct CanopusStatus {
    pub environment: Option<CanopusEnvironment>,
    pub supervisor: Option<CanopusInfo>,
    pub modules: Option<Vec<Module>>,
    pub issues: BTreeMap<String, crate::OperationError>,
}

impl Session {
    pub async fn canopus_status(&self) -> Result<CanopusStatus> {
        let mut issues = BTreeMap::new();
        let environment = observe(&mut issues, "environment", self.canopus_environment().await);
        let supervisor = observe(&mut issues, "supervisor", self.canopus_info().await);
        let modules = observe(&mut issues, "modules", self.canopus_modules().await);
        self.active()?;
        Ok(CanopusStatus {
            environment,
            supervisor,
            modules,
            issues,
        })
    }

    pub async fn canopus_environment(&self) -> Result<CanopusEnvironment> {
        let market = super::WATCHFACE_MARKET;
        let mut installers = BTreeMap::new();
        for face in optional(self.files().list(market).await)?.unwrap_or_default() {
            if face.kind == 4 && face.name.bytes().all(|b| b.is_ascii_digit()) {
                let dir = format!("{market}/{}", face.name);
                let mut resources = self.files().list(&dir).await?;
                let versions: Vec<_> = resources
                    .iter()
                    .filter(|entry| version_folder(entry))
                    .map(|entry| format!("{dir}/{}", entry.name))
                    .collect();
                for path in versions {
                    resources.extend(self.files().list(&path).await?);
                }
                let images = targets(resources);
                if !images.is_empty() {
                    installers.insert(face.name, images);
                }
            }
        }
        let data = optional(self.files().list(DATA).await)?;
        let mut registry_bytes = None;
        let mut inbox = Vec::new();
        let mut module_data = Vec::new();
        let mut resources = Vec::new();
        for entry in data.iter().flatten() {
            match (entry.kind, entry.name.as_str()) {
                (8, "registry.bin") => {
                    registry_bytes = Some(
                        self.files()
                            .stat(&format!("{DATA}/registry.bin"))
                            .await?
                            .size,
                    )
                }
                (4, "inbox") => {
                    inbox = self
                        .files()
                        .list(&format!("{DATA}/inbox"))
                        .await?
                        .into_iter()
                        .map(|e| e.name)
                        .collect();
                    inbox.sort();
                }
                (4, name) if name.starts_with("m.") => module_data.push(format!("{DATA}/{name}")),
                (4, name)
                    if name
                        .strip_prefix('r')
                        .and_then(|v| v.split_once('.'))
                        .is_some_and(|(slot, id)| {
                            slot.parse::<u32>().is_ok() && !id.is_empty()
                        }) =>
                {
                    resources.push(format!("{DATA}/{name}"));
                }
                _ => (),
            }
        }
        module_data.sort();
        resources.sort();
        let device_node = optional(self.files().stat("/dev/canopus").await)?.is_some();
        self.active()?;
        Ok(CanopusEnvironment {
            installers,
            device_node,
            data_directory: data.is_some(),
            registry_bytes,
            inbox,
            module_data,
            resources,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn observation_is_not_activation() {
        let entry = |kind, name: &str| GuestEntry {
            kind,
            name: name.to_owned(),
        };
        assert!(version_folder(&entry(4, "v65537")));
        assert!(!version_folder(&entry(8, "v65537")));
        for name in ["v", "v+1", "v01", "v4294967296", "v1.next", "v1/other"] {
            assert!(!version_folder(&entry(4, name)));
        }
        assert_eq!(
            targets(vec![
                entry(4, "canopus_supervisor-fake.bin"),
                entry(8, "canopus_supervisor-.bin"),
                entry(8, "canopus_supervisor-xiaomi-band-10-3.1.33.bin"),
                entry(8, "canopus_supervisor-other.bin.tmp"),
                entry(8, "canopus_supervisor-xiaomi-band-10-3.1.33.bin"),
                entry(8, "canopus_supervisor-xiaomi-band-10-3.1.28.bin"),
            ]),
            ["xiaomi-band-10-3.1.28", "xiaomi-band-10-3.1.33"]
        );
        assert!(
            optional::<()>(Err(GuestError(-2).into()))
                .unwrap()
                .is_none()
        );
        assert!(optional::<()>(Err(GuestError(-13).into())).is_err());
    }

    #[test]
    fn inbox_scan_is_a_mutation_with_its_own_ack() -> Result<()> {
        use companion::{ModuleAck, ModuleError, Operation, Outcome};
        assert!(Operation::ScanCanopus.needs_boot());
        for result in [
            Ok(ModuleAck::Completed),
            Ok(ModuleAck::Queued),
            Ok(ModuleAck::RebootRequired),
            Err(ModuleError::Rejected),
            Err(ModuleError::Disallowed),
            Err(ModuleError::Failed),
        ] {
            let wire = serde_json::to_vec(&Outcome::CanopusScan { result })?;
            let Outcome::CanopusScan { result: actual } = serde_json::from_slice(&wire)? else {
                anyhow::bail!("扫描回执类型不符")
            };
            assert_eq!(actual, result);
        }
        Ok(())
    }

    /// Explicitly opt into a single scan on a dedicated developer fixture.
    /// A command reply is printed before any optional readback. Never put
    /// files into an inbox or substitute a list operation for an actual scan.
    #[tokio::test]
    #[ignore = "requires a paired canopus_scan development fixture, Band 11 4.100.179"]
    async fn live_inbox_scan() -> Result<()> {
        use anyhow::ensure;
        use companion::{ModuleAck, Operation, Outcome};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let session = crate::Host::at_root(&root)?
            .device("canopus_scan")?
            .session()?;
        let before = session.canopus_info().await?;
        ensure!(
            !before.safe_mode && before.target_id.as_deref() == Some("xiaomi-band-11-4.100.179"),
            "请使用配套的开发版测试实例"
        );
        let faces = session.watchfaces().await?;
        ensure!(
            faces.iter().any(|f| f.id == "000000000031")
                && faces.iter().all(|f| f.id != "000000000000"),
            "扫描夹具只使用独立的开发版 Manager"
        );
        let inbox = session.canopus_environment().await?.inbox;
        ensure!(
            inbox.is_empty()
                || inbox == ["lab_meter.cmi", "lab_meter.ko"]
                || inbox
                    == [
                        "lab_meter.cmi",
                        "lab_meter.ko",
                        "lab_water.cmi",
                        "lab_water.ko"
                    ],
            "测试仅接受空收件箱或专用 Meter、Hydration 样例"
        );
        let Outcome::CanopusScan { result } = session.radio(Operation::ScanCanopus).await? else {
            anyhow::bail!("扫描回执类型不符")
        };
        println!(
            "{}",
            serde_json::json!({"session": session.id(), "inbox": inbox, "scan": result})
        );
        if result == Ok(ModuleAck::Completed) {
            let rows = session.canopus_modules().await?;
            println!("{}", serde_json::json!({"observed": rows}));
            if !inbox.is_empty() {
                ensure!(
                    rows.iter()
                        .any(|row| row.id == "lab_meter" && row.version == 1),
                    "扫描后无法确认 Meter 版本"
                );
            }
        }
        Ok(())
    }
}
