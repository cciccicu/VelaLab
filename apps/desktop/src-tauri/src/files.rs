use emulator::Session;
use serde::Deserialize;
use serde_json::{Value, to_value};
use std::path::PathBuf;

// Downloads and archive writers require a new file. In Desktop the user has
// already approved replacement in the save dialog. Publish only a complete file.
pub struct SaveTarget {
    output: PathBuf,
    staging: Option<tempfile::TempDir>,
}

impl SaveTarget {
    pub fn new(output: PathBuf) -> anyhow::Result<Self> {
        let staging = if output.try_exists()? {
            Some(tempfile::tempdir_in(
                output
                    .parent()
                    .ok_or_else(|| anyhow::anyhow!("请选择文件"))?,
            )?)
        } else {
            None
        };
        Ok(Self { output, staging })
    }

    pub fn path(&self) -> PathBuf {
        match &self.staging {
            Some(dir) => dir.path().join(self.output.file_name().unwrap_or_default()),
            None => self.output.clone(),
        }
    }

    pub fn finish(self) -> anyhow::Result<()> {
        if self.staging.is_some() {
            std::fs::rename(self.path(), self.output)?;
        }
        Ok(())
    }
}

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
