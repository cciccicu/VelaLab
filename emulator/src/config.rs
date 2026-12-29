use crate::{Device, guest::GuestSettings};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DebugService {
    Enabled,
    Disabled,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DevelopmentSetup {
    pub language: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct DeviceConfig {
    pub debug_service: DebugService,
    pub development_setup: Option<DevelopmentSetup>,
}

impl From<Option<GuestSettings>> for DeviceConfig {
    fn from(settings: Option<GuestSettings>) -> Self {
        let debug_service = match &settings {
            None => DebugService::Removed,
            Some(s) if s.enabled => DebugService::Enabled,
            Some(_) => DebugService::Disabled,
        };
        Self {
            debug_service,
            development_setup: settings
                .and_then(|s| s.setup)
                .map(|language| DevelopmentSetup { language }),
        }
    }
}

/// An omitted setup change keeps the saved authorization, even when disabled.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum SetupChange {
    #[default]
    Keep,
    Clear,
    Set(DevelopmentSetup),
}

#[derive(Debug, Default, Clone)]
pub struct ConfigUpdate {
    pub debug_service: Option<DebugService>,
    pub development_setup: SetupChange,
}

impl ConfigUpdate {
    pub(crate) fn apply(self, current: Option<GuestSettings>) -> Result<Option<GuestSettings>> {
        if self.debug_service == Some(DebugService::Removed) {
            ensure!(
                !matches!(self.development_setup, SetupChange::Set(_)),
                "移除调试服务时不能同时设置开发初始化"
            );
            return Ok(None);
        }
        let mut settings = current;
        if let Some(state) = self.debug_service {
            settings.get_or_insert_default().enabled = state == DebugService::Enabled;
        }
        match self.development_setup {
            SetupChange::Keep => {}
            SetupChange::Clear => {
                if let Some(s) = &mut settings {
                    s.setup = None;
                }
            }
            SetupChange::Set(setup) => {
                settings.get_or_insert_default().setup = Some(setup.language)
            }
        }
        Ok(settings)
    }
}

impl Device {
    pub fn config(&self) -> Result<DeviceConfig> {
        Ok(self.guest_settings()?.into())
    }

    pub fn update_config(&self, update: ConfigUpdate) -> Result<DeviceConfig> {
        let _lifecycle = self.lifecycle_lock()?;
        let _startup = self.startup_lock()?;
        let current = self.guest_settings()?;
        let settings = update.apply(current.clone())?;
        if settings != current {
            if let Some(s) = &settings {
                s.validate(&self.config.board, &self.config.version)?;
            }
            self.stage_guest(settings.clone())?;
        }
        Ok(settings.into())
    }
}
