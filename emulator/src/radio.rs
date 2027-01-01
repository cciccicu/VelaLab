//! Operations sent to the companion bound to a running instance.
use crate::{App, InstanceError, QuickAppNote, Session, protocol};
use anyhow::{Context, Result};
use chrono::{DateTime, FixedOffset};
use companion::{Operation, Outcome};
use tokio::time::timeout;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum HourCycle {
    H12,
    H24,
}

impl TryFrom<u8> for HourCycle {
    type Error = crate::OperationError;

    fn try_from(hours: u8) -> Result<Self, Self::Error> {
        match hours {
            12 => Ok(Self::H12),
            24 => Ok(Self::H24),
            _ => Err(crate::ErrorCode::InvalidArgument.with_message("时制只能是 12 或 24")),
        }
    }
}

impl From<HourCycle> for u8 {
    fn from(cycle: HourCycle) -> Self {
        match cycle {
            HourCycle::H12 => 12,
            HourCycle::H24 => 24,
        }
    }
}

impl Session {
    pub(crate) fn check_app_support(&self, launching: bool) -> Result<()> {
        let firmware = self.device.firmware();
        match firmware.quick_app_note {
            None | Some(QuickAppNote::LimitedLauncher) => Ok(()),
            Some(QuickAppNote::LaunchCrash) if !launching => Ok(()),
            Some(note) => {
                Err(
                    InstanceError::QuickAppUnavailable(self.model().board, firmware.version, note)
                        .into(),
                )
            }
        }
    }

    pub(crate) async fn radio(&self, op: Operation) -> Result<Outcome> {
        let run = self.active()?;
        if op.requires_app_service() {
            self.check_app_support(matches!(op, Operation::Launch { .. }))?;
        }
        let mut limit = op.timeout() + protocol::REQUEST_TIMEOUT;
        if op.needs_boot() {
            limit += self.device.boot_wait_limit(true);
        }
        timeout(limit, protocol::radio(&run, op, self.sequence_generation))
            .await
            .context("等待蓝牙请求完成超时，请检查固件启动和蓝牙连接状态")?
    }

    pub async fn registered_apps(&self) -> Result<Vec<App>> {
        let Outcome::Apps { apps } = self.radio(Operation::Apps).await? else {
            anyhow::bail!("应用列表响应无效")
        };
        Ok(apps)
    }
    /// Queue a launch request. None selects the default page. Use quickapps to check for a task.
    pub async fn launch_app(&self, package: &str, page: Option<&str>) -> Result<()> {
        let _guard = self.lock_app(package).await?;
        self.launch_in(package, page).await
    }
    pub(crate) async fn launch_in(&self, package: &str, page: Option<&str>) -> Result<()> {
        let Outcome::LaunchQueued = self
            .radio(Operation::Launch {
                package: package.to_owned(),
                page: page.unwrap_or_default().to_owned(),
            })
            .await?
        else {
            anyhow::bail!("快应用启动响应无效");
        };
        Ok(())
    }
    /// Read the published clock preference. None means that it is not set.
    pub async fn hour_cycle(&self) -> Result<Option<HourCycle>> {
        anyhow::ensure!(
            self.active()?.endpoints.guest_tools,
            crate::ErrorCode::GuestDisabled.with_message("读取时制需要 Guest Tools")
        );
        Ok(self
            .clock_format()
            .await?
            .map(|v| if v { HourCycle::H12 } else { HourCycle::H24 }))
    }

    /// Queue the instant in the host time zone. None uses the device's
    /// preference when readable, otherwise the firmware decides.
    pub async fn set_time(
        &self,
        time: DateTime<FixedOffset>,
        cycle: Option<HourCycle>,
    ) -> Result<String> {
        let Outcome::Time { time_sent } = self
            .radio(Operation::SetTime {
                time,
                twelve_hour: cycle.map(|v| v == HourCycle::H12),
            })
            .await?
        else {
            anyhow::bail!("校时响应无效")
        };
        Ok(time_sent)
    }
}

#[cfg(test)]
mod phone_tests;
