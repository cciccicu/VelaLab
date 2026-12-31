use emulator::Session;
use serde::Deserialize;
use serde_json::{Value, to_value};
use std::path::PathBuf;

// Downloads and archive writers require a new file. The user has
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
    AppDirectories { package: String },
    Export { package: String, local: PathBuf },
    Import { package: String, local: PathBuf },
    Clear { package: String },
    Mkdir,
    Remove,
    Rename { target: String },
    Put { local: PathBuf, replace: bool },
    Get { local: PathBuf },
}

impl FileRequest {
    pub async fn run(self, session: &Session, path: &str) -> anyhow::Result<Value> {
        let files = session.files();
        Ok(match self {
            Self::List => {
                let mut entries = files.list(path).await?;
                entries.sort_by(|a, b| (a.kind != 4, &a.name).cmp(&(b.kind != 4, &b.name)));
                to_value(entries)?
            }
            Self::AppDirectories { package } => to_value(session.app_data(&package).await?)?,
            Self::Export { package, local } => {
                let file = SaveTarget::new(local)?;
                let transfer = session.export_app_data(&package, &file.path()).await?;
                file.finish()?;
                to_value(transfer)?
            }
            Self::Import { package, local } => {
                to_value(session.import_app_data(&package, &local).await?)?
            }
            Self::Clear { package } => to_value(session.clear_app_data(&package).await?)?,
            Self::Stat => to_value(files.stat(path).await?)?,
            Self::Mkdir => to_value(files.mkdir(path).await?)?,
            Self::Remove => to_value(files.remove(path).await?)?,
            Self::Rename { target } => to_value(files.rename(path, &target).await?)?,
            Self::Put { local, replace } => to_value(files.put(&local, path, replace).await?)?,
            Self::Get { local } => to_value(files.get(path, &local).await?)?,
        })
    }
}
