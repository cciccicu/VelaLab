use anyhow::{Context, Result};
use emulator::{
    Session,
    interconnect::{Batch, Cursor, PeerState},
};
use serde::Deserialize;
use serde_json::{Value, to_value};
use std::{path::PathBuf, sync::Mutex};
use tauri::ipc::Channel;
use tokio::sync::oneshot;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PhoneRequest {
    Apps,
    History { cursor: Option<Cursor> },
    Peer { package: String, state: PeerState },
    Text { package: String, text: String },
    File { package: String, path: PathBuf },
    Astrobox,
    Builtin,
    H4,
}

#[tauri::command]
pub async fn phone_action(token: String, request: PhoneRequest) -> Result<Value, String> {
    let session = crate::session(&token)?;
    request.run(&session).await.map_err(|e| format!("{e:#}"))
}

impl PhoneRequest {
    async fn run(self, session: &Session) -> Result<Value> {
        Ok(match self {
            Self::Apps => {
                let apps = session.registered_apps().await?;
                to_value(apps.into_iter().map(|a| a.package).collect::<Vec<_>>())?
            }
            Self::History { cursor } => {
                to_value(session.interconnect_messages(None, cursor.as_ref()).await?)?
            }
            Self::Peer { package, state } => {
                to_value(session.set_interconnect_peer(&package, state).await?)?
            }
            Self::Text { package, text } => to_value(
                session
                    .send_interconnect(&package, text.into_bytes())
                    .await?,
            )?,
            Self::File { package, path } => {
                let data = tokio::task::spawn_blocking(move || {
                    std::fs::read(&path).with_context(|| format!("无法读取 {}", path.display()))
                })
                .await??;
                to_value(session.send_interconnect(&package, data).await?)?
            }
            Self::Astrobox => to_value(session.companion().open_astrobox().await?)?,
            Self::Builtin => to_value(session.companion().connect().await?)?,
            Self::H4 => to_value(session.xring_hci_port().await?)?,
        })
    }
}

// One stream for the session. Select the visible package locally so switching
// conversations never restarts the connection or loses in-flight messages.
static LISTENER: Mutex<Option<(u32, oneshot::Sender<()>)>> = Mutex::new(None);

#[tauri::command]
pub fn phone_stop(id: u32) {
    let mut current = LISTENER.lock().unwrap();
    if current.as_ref().is_some_and(|(key, _)| *key == id) {
        current.take();
    }
}

#[tauri::command]
pub async fn phone_messages(
    token: String,
    stream: Channel<Batch>,
    cursor: Option<Cursor>,
) -> Result<(), String> {
    let session = crate::session(&token)?;
    let id = stream.id();
    let (stop, cancelled) = oneshot::channel();
    *LISTENER.lock().unwrap() = Some((id, stop));
    let listen = async {
        let mut events = session
            .subscribe_interconnect(None, cursor.as_ref())
            .await?;
        loop {
            stream.send(events.recv().await?)?;
        }
    };
    let result: Result<()> = tokio::select! {
        _ = cancelled => Ok(()),
        result = listen => result,
    };
    phone_stop(id);
    result.map_err(|error| format!("{error:#}"))
}
