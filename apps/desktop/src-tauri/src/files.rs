use emulator::Session;
use serde::Deserialize;
use serde_json::{Value, to_value};
use std::path::PathBuf;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum FileRequest {
    List,
    Stat,
    Mkdir,
    Remove,
    Rename { target: String },
    Put { local: PathBuf, replace: bool },
    Get { local: PathBuf },
}

#[tauri::command]
pub async fn file_action(
    token: String,
    path: String,
    request: FileRequest,
) -> Result<Value, String> {
    let session = crate::session(&token)?;
    request
        .run(&session, &path)
        .await
        .map_err(|e| format!("{e:#}"))
}

impl FileRequest {
    async fn run(self, session: &Session, path: &str) -> anyhow::Result<Value> {
        let files = session.files();
        Ok(match self {
            Self::List => {
                let mut entries = files.list(path).await?;
                entries.sort_by(|a, b| (a.kind != 4, &a.name).cmp(&(b.kind != 4, &b.name)));
                to_value(entries)?
            }
            Self::Stat => to_value(files.stat(path).await?)?,
            Self::Mkdir => to_value(files.mkdir(path).await?)?,
            Self::Remove => to_value(files.remove(path).await?)?,
            Self::Rename { target } => to_value(files.rename(path, &target).await?)?,
            Self::Put { local, replace } => to_value(files.put(&local, path, replace).await?)?,
            Self::Get { local } => to_value(files.get(path, &local).await?)?,
        })
    }
}
