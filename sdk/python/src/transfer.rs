//! Adapters for the public path-only Rust APIs. No guest name is ever
//! used to form a temporary path. Each transfer owns its staging lifetime.
use pyo3::{prelude::*, types::PyBytes};
use std::{io::Write, path::PathBuf};
use tempfile::{TempDir, TempPath};

pub(crate) enum Source {
    File(PathBuf),
    Memory(Vec<u8>),
}

impl Source {
    pub(crate) fn extract(source: &Bound<'_, PyAny>) -> PyResult<Self> {
        if let Ok(data) = source.cast::<PyBytes>() {
            Ok(Self::Memory(data.as_bytes().to_vec()))
        } else {
            Ok(Self::File(source.extract()?))
        }
    }

    // Keep the TempPath alive until the operation completes or is cancelled.
    pub(crate) async fn stage(
        self,
        suffix: &'static str,
    ) -> anyhow::Result<(PathBuf, Option<TempPath>)> {
        match self {
            Self::File(path) => Ok((path, None)),
            Self::Memory(bytes) => {
                let tmp = tokio::task::spawn_blocking(move || -> std::io::Result<_> {
                    let mut f = tempfile::Builder::new().suffix(suffix).tempfile()?;
                    f.write_all(&bytes)?;
                    Ok(f.into_temp_path())
                })
                .await??;
                Ok((tmp.to_path_buf(), Some(tmp)))
            }
        }
    }
}

pub(crate) async fn collect(dir: TempDir, file: PathBuf) -> anyhow::Result<Vec<u8>> {
    Ok(tokio::task::spawn_blocking(move || {
        let _dir = dir;
        std::fs::read(file)
    })
    .await??)
}
