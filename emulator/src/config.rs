use crate::{Device, guest::GuestSettings};
use anyhow::{Context, Result, ensure};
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
    pub display_name: String,
    pub debug_service: DebugService,
    pub development_setup: Option<DevelopmentSetup>,
}

impl DeviceConfig {
    fn new(display_name: &str, settings: Option<GuestSettings>) -> Self {
        let debug_service = match &settings {
            None => DebugService::Removed,
            Some(s) if s.enabled => DebugService::Enabled,
            Some(_) => DebugService::Disabled,
        };
        Self {
            display_name: display_name.to_owned(),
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
    /// Omit to keep the current name. The instance key stays unchanged.
    pub display_name: Option<String>,
    pub debug_service: Option<DebugService>,
    pub development_setup: SetupChange,
}

impl ConfigUpdate {
    pub(crate) fn apply(
        self,
        current: Option<GuestSettings>,
    ) -> Result<(Option<String>, Option<GuestSettings>)> {
        let name = self.display_name.map(|s| s.trim().to_owned());
        if let Some(name) = &name {
            ensure!(
                !name.is_empty() && !name.contains(char::is_control),
                crate::ErrorCode::InvalidArgument.with_message("设备名称不能为空或包含控制字符")
            );
        }
        if self.debug_service == Some(DebugService::Removed) {
            ensure!(
                !matches!(self.development_setup, SetupChange::Set(_)),
                "移除调试服务时不能同时设置开发初始化"
            );
            return Ok((name, None));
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
        Ok((name, settings))
    }
}

impl Device {
    pub fn config(&self) -> Result<DeviceConfig> {
        let device = self.check_identity()?;
        Ok(DeviceConfig::new(
            device.display_name(),
            device.read_guest_settings()?,
        ))
    }

    pub fn update_config(&self, update: ConfigUpdate) -> Result<DeviceConfig> {
        let _lifecycle = self.lifecycle_lock()?;
        let _startup = self.startup_lock()?;
        let mut device = self.check_identity()?;
        let current = device.read_guest_settings()?;
        let (name, settings) = update.apply(current.clone())?;
        let changed = settings != current;
        if changed && let Some(s) = &settings {
            s.validate(&self.identity().board, &self.identity().version)?;
        }
        let target = self.path.join("device.json");
        let staged = if let Some(name) = name
            && name != device.display_name()
        {
            device.config.identity.display_name = Some(name);
            Some(crate::staged(
                &target,
                &serde_json::to_vec_pretty(&device.config)?,
            )?)
        } else {
            None
        };
        if changed {
            self.stage_guest(settings.clone())?;
        }
        if let Some(file) = staged {
            file.persist(&target).context(if changed {
                "调试服务和初始化设置已保存，实例名写入失败，请核对当前配置"
            } else {
                "实例名写入失败"
            })?;
        }
        Ok(DeviceConfig::new(device.display_name(), settings))
    }
}
