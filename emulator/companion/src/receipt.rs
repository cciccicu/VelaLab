// SPDX-License-Identifier: AGPL-3.0-only
//! Keep confirmed progress if a readback is cancelled by the radio timeout
//! or a link event. Local queueing and device acknowledgement are distinct.
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Serialize, Deserialize)]
pub struct ReadbackFailure {
    pub id: String,
    pub reboot_required: Option<bool>,
    pub reason: String,
}

impl fmt::Display for ReadbackFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reboot = match self.reboot_required {
            Some(true) => "（需要重启）",
            Some(false) => "（无需重启）",
            None => "",
        };
        write!(
            f,
            "{} 已获回执{reboot}，未能确认设备状态，{}",
            self.id, self.reason
        )
    }
}

impl std::error::Error for ReadbackFailure {}

#[derive(Default)]
pub(crate) enum Progress {
    #[default]
    Pending,
    UninstallQueued(String),
    Accepted {
        id: String,
        reboot_required: Option<bool>,
    },
}

impl Progress {
    pub(crate) fn uninstall_queued(&mut self, package: &str) {
        *self = Self::UninstallQueued(package.to_owned());
    }

    pub(crate) fn accepted(&mut self, id: &str, reboot_required: Option<bool>) {
        *self = Self::Accepted {
            id: id.to_owned(),
            reboot_required,
        };
    }

    pub(crate) fn failure(self, error: anyhow::Error) -> Result<ReadbackFailure> {
        match self {
            Self::Pending => Err(error),
            Self::UninstallQueued(package) => {
                Err(error.context(format!("快应用 {package} 的卸载请求已入队，未确认移除")))
            }
            Self::Accepted {
                id,
                reboot_required,
            } => Ok(ReadbackFailure {
                id,
                reboot_required,
                reason: format!("{error:#}"),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queued_removal_preserves_disconnect_without_claiming_ack() {
        let mut progress = Progress::default();
        progress.uninstall_queued("org.velalab.pulsepad");
        let lost = crate::CompanionDisconnected("连接已断开");
        let error = progress.failure(lost.into()).unwrap_err();
        assert!(error.is::<crate::CompanionDisconnected>());
        let message = format!("{error:#}");
        assert!(message.contains("org.velalab.pulsepad"));
        assert!(message.contains("已入队，未确认移除"));
        assert!(message.contains("连接已断开"));
        assert!(!message.contains("已获回执"));
    }

    #[test]
    fn lost_link_does_not_erase_an_ack_or_invent_one() {
        let lost = || anyhow::anyhow!("连接已断开");
        assert_eq!(
            Progress::default().failure(lost()).unwrap_err().to_string(),
            "连接已断开"
        );
        for (reboot, note) in [
            (None, ""),
            (Some(false), "（无需重启）"),
            (Some(true), "（需要重启）"),
        ] {
            let mut progress = Progress::default();
            progress.accepted("00123", reboot);
            let failure = progress.failure(lost()).unwrap();
            assert_eq!(failure.id, "00123");
            assert_eq!(failure.reboot_required, reboot);
            assert_eq!(failure.reason, "连接已断开");
            assert_eq!(
                failure.to_string(),
                format!("00123 已获回执{note}，未能确认设备状态，连接已断开")
            );
        }
    }
}
