// SPDX-License-Identifier: AGPL-3.0-only
//! Keep an ACK even if the following query is cancelled by the radio timeout
//! or a link event. A transport error before any ACK conveys no such evidence.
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
pub(crate) struct Progress {
    accepted: Option<(String, Option<bool>)>,
}

impl Progress {
    pub(crate) fn accepted(&mut self, id: &str, reboot_required: Option<bool>) {
        self.accepted = Some((id.to_owned(), reboot_required));
    }

    pub(crate) fn failure(self, error: anyhow::Error) -> Result<ReadbackFailure> {
        let Some((id, reboot_required)) = self.accepted else {
            return Err(error);
        };
        Ok(ReadbackFailure {
            id,
            reboot_required,
            reason: format!("{error:#}"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
