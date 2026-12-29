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
                let images = targets(
                    self.files()
                        .list(&format!("{market}/{}", face.name))
                        .await?,
                );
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
        assert_eq!(
            targets(vec![
                entry(4, "canopus_supervisor-fake.bin"),
                entry(8, "canopus_supervisor-.bin"),
                entry(8, "canopus_supervisor-xiaomi-band-10-3.1.33.bin"),
                entry(8, "canopus_supervisor-other.bin.tmp"),
            ]),
            ["xiaomi-band-10-3.1.33"]
        );
        assert!(
            optional::<()>(Err(GuestError(-2).into()))
                .unwrap()
                .is_none()
        );
        assert!(optional::<()>(Err(GuestError(-13).into())).is_err());
    }
}
