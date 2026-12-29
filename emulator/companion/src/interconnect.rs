//! Per-worker history. A cursor belongs to one emulator session.
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{SecondsFormat, Utc};
use corelib::{
    device::thirdparty_app::{self, PhoneAppStatus},
    events::{self, CoreEvent},
};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use tokio::sync::{broadcast::error::RecvError, watch};

/// Phone-side application state on the current virtual link.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum PeerState {
    Connected,
    Disconnected,
    Uninstalled,
}

pub(super) async fn set_peer(
    addr: String,
    package: String,
    state: PeerState,
) -> anyhow::Result<()> {
    super::apps::require_app(&addr, &package).await?;
    let status = match state {
        PeerState::Connected => PhoneAppStatus::Connected,
        PeerState::Disconnected => PhoneAppStatus::Disconnected,
        PeerState::Uninstalled => PhoneAppStatus::Uninstalled,
    };
    thirdparty_app::set_xiaomi_phone_status(addr, package, status).await
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub enum Direction {
    ToDevice,
    FromDevice,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub enum Payload {
    Text(String),
    Base64(String),
}

impl From<Vec<u8>> for Payload {
    fn from(bytes: Vec<u8>) -> Self {
        match String::from_utf8(bytes) {
            Ok(text) => Self::Text(text),
            Err(e) => Self::Base64(STANDARD.encode(e.as_bytes())),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Message {
    pub id: u64,
    pub at: String,
    pub package: String,
    pub direction: Direction,
    pub data: Payload,
}

/// High-water mark before package filtering, scoped to one running emulator.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Cursor {
    pub session: String,
    pub after: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Batch {
    pub cursor: Cursor,
    pub missed: u64,
    pub messages: Vec<Message>,
}

#[derive(Default)]
pub struct History {
    last: u64,
    messages: VecDeque<Message>,
}

impl History {
    fn push(&mut self, direction: Direction, package: String, data: Vec<u8>) -> u64 {
        self.last += 1;
        if self.messages.len() == 128 {
            self.messages.pop_front();
        }
        self.messages.push_back(Message {
            id: self.last,
            at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
            package,
            direction,
            data: data.into(),
        });
        self.last
    }

    pub fn read(&self, session: &str, package: Option<&str>, after: u64) -> Batch {
        let mut missed = self.last.saturating_sub(after);
        let mut messages = Vec::new();
        for msg in self.messages.iter().filter(|m| m.id > after) {
            missed -= 1;
            if package.is_none_or(|p| msg.package == p) {
                messages.push(msg.clone());
            }
        }
        Batch {
            cursor: Cursor {
                session: session.to_owned(),
                after: self.last,
            },
            missed,
            messages,
        }
    }
}

pub(super) fn listen(addr: String) -> watch::Sender<History> {
    let mut events = events::subscribe();
    let (tx, _) = watch::channel(History::default());
    let writer = tx.clone();
    tokio::spawn(async move {
        loop {
            match events.recv().await {
                Ok(CoreEvent::InterconnectMessage(m)) if m.device_addr == addr => {
                    writer.send_modify(|history| {
                        history.push(Direction::FromDevice, m.pkg_name, m.payload);
                    });
                }
                Ok(_) => {}
                // The shared bus also carries device state and Canopus events.
                Err(RecvError::Lagged(n)) => {
                    log::warn!(target: "emubt", "蓝牙事件队列溢出，跳过 {n} 个事件，Interconnect 记录可能不完整");
                }
                Err(RecvError::Closed) => break,
            }
        }
    });
    tx
}

pub(super) async fn send(
    addr: String,
    package: String,
    bytes: Vec<u8>,
    log: &watch::Sender<History>,
) -> anyhow::Result<u64> {
    super::apps::require_app(&addr, &package).await?;
    thirdparty_app::send_message(addr, package.clone(), bytes.clone()).await?;
    let mut id = 0;
    log.send_modify(|history| id = history.push(Direction::ToDevice, package, bytes));
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursors_count_evictions_but_not_filtered_packages() {
        let mut log = History::default();
        for _ in 0..129 {
            log.push(Direction::ToDevice, "a".into(), vec![]);
        }
        log.push(Direction::FromDevice, "b".into(), vec![255]);
        let page = log.read("run", Some("b"), 1);
        assert_eq!(page.cursor.session, "run");
        assert_eq!(
            (page.cursor.after, page.missed, page.messages.len()),
            (130, 1, 1)
        );
        assert!(matches!(&page.messages[0].data, Payload::Base64(s) if s == "/w=="));
        assert!(log.read("run", None, page.cursor.after).messages.is_empty());
    }
}
