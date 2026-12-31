//! File tree operations on the stopped device's user data volume.
//! Paths are relative to the volume root. Only expose metadata actually on disk.
use anyhow::{Context, Result};
use emulator::{
    Device,
    offline::{Edit, Kind},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{io::Write, path::PathBuf};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum DataRequest {
    List,
    Stat,
    Get { local: PathBuf },
    Put { local: PathBuf, replace: bool },
    Mkdir,
    Rename { target: String },
    Remove,
}

impl DataRequest {
    pub fn run(self, device: &Device, path: &str) -> Result<Value> {
        let mut disk = device.offline()?;
        let volume = disk.data_partition();
        let data;
        let mut result = Value::Null;
        let edit = match self {
            Self::List => {
                let mut rows = disk.files(volume)?.list(path)?;
                rows.sort_by(|a, b| {
                    (a.kind != Kind::Directory, &a.name).cmp(&(b.kind != Kind::Directory, &b.name))
                });
                return Ok(Value::Array(
                    rows.into_iter()
                        .map(|entry| {
                            let kind = match entry.kind {
                                Kind::Directory => 4,
                                Kind::File => 8,
                                Kind::Link => 10,
                                Kind::Special => 0,
                            };
                            json!({"name":entry.name,"kind":kind})
                        })
                        .collect(),
                ));
            }
            Self::Stat => {
                let (parent, name) = path.rsplit_once('/').context("请选择文件或目录")?;
                let row = disk
                    .files(volume)?
                    .list(if parent.is_empty() { "/" } else { parent })?
                    .into_iter()
                    .find(|entry| entry.name == name)
                    .context("文件或目录不存在")?;
                return Ok(json!({"size":row.size}));
            }
            Self::Get { local } => {
                let bytes = disk.files(volume)?.read(path, usize::MAX)?;
                let mut tmp =
                    tempfile::NamedTempFile::new_in(local.parent().context("请选择保存位置")?)?;
                tmp.write_all(&bytes)?;
                tmp.persist(local)?;
                return Ok(json!(bytes.len()));
            }
            Self::Put { local, replace } => {
                data = std::fs::read(local)?;
                result = json!(data.len());
                Edit::Put {
                    path,
                    data: &data,
                    replace,
                }
            }
            Self::Mkdir => Edit::Mkdir(path),
            Self::Rename { target } => {
                return disk
                    .edit_files(
                        volume,
                        &[Edit::Rename {
                            from: path,
                            to: &target,
                        }],
                    )
                    .map(|_| Value::Null);
            }
            Self::Remove => Edit::Remove(path),
        };
        disk.edit_files(volume, &[edit])?;
        Ok(result)
    }
}
