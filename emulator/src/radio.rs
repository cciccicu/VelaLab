//! Operations sent to the companion bound to a running instance.
use crate::{App, InstanceError, QuickAppNote, Session, protocol};
use anyhow::{Context, Result};
use chrono::{DateTime, FixedOffset};
use companion::{Operation, Outcome};
use tokio::time::timeout;

impl Session {
    pub(crate) fn check_launch_support(&self) -> Result<()> {
        if let Some(note @ QuickAppNote::LaunchCrash(version)) = self.model().quick_app_note
            && self.device.config.version == version
        {
            return Err(InstanceError::QuickAppUnavailable(self.model().board, note).into());
        }
        Ok(())
    }

    pub(crate) async fn radio(&self, op: Operation) -> Result<Outcome> {
        let run = self.active()?;
        let limit = op.timeout() + self.device.boot_wait_limit(true);
        match (self.model().quick_app_note, &op) {
            (
                Some(note @ QuickAppNote::NoService(v)),
                Operation::Apps
                | Operation::SetPeer { .. }
                | Operation::SendMessage { .. }
                | Operation::Uninstall { .. }
                | Operation::DeployApp { .. }
                | Operation::Launch { .. },
            ) if self.device.config.version == v => {
                return Err(InstanceError::QuickAppUnavailable(self.model().board, note).into());
            }
            _ => {}
        }
        timeout(limit, protocol::request(&run, protocol::Request::Radio(op)))
            .await
            .context("等待蓝牙管理进程超时")?
    }

    pub async fn registered_apps(&self) -> Result<Vec<App>> {
        let Outcome::Apps { apps } = self.radio(Operation::Apps).await? else {
            anyhow::bail!("应用列表响应无效")
        };
        Ok(apps)
    }
    /// Queue a launch request. None selects the default page. Use quickapps to check for a task.
    pub async fn launch_app(&self, package: &str, page: Option<&str>) -> Result<()> {
        let _guard = self.lock_app(package)?;
        self.check_launch_support()?;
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
    /// Set an instant while keeping the same host time zone as boot synchronization.
    pub async fn set_time(&self, time: DateTime<FixedOffset>) -> Result<String> {
        let Outcome::Time { time_sent } = self.radio(Operation::SetTime(time)).await? else {
            anyhow::bail!("校时响应无效")
        };
        Ok(time_sent)
    }
}
