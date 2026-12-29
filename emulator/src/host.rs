//! Resolve the installed emulator worker and runtime files for local clients.
use crate::{Device, DeviceInfo, Host, InstanceError, InstanceIdentity, Model, read_json, worker};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::fs;
use std::{
    env,
    path::{Path, PathBuf},
};

// A parent such as Node may pass inheritable pipes. Even with redirected
// worker stdio, a second inherited copy would delay EOF until the band exits.
#[cfg(windows)]
fn isolate_pipes() -> std::io::Result<()> {
    use std::{io, os::windows::io::AsRawHandle};
    use windows_sys::Win32::{
        Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation},
        Storage::FileSystem::{FILE_TYPE_PIPE, GetFileType},
    };
    for handle in [
        io::stdin().as_raw_handle(),
        io::stdout().as_raw_handle(),
        io::stderr().as_raw_handle(),
    ] {
        // SAFETY: the process owns these standard handles. Only their
        // inheritance flag changes. Stream ownership stays with std.
        unsafe {
            if GetFileType(handle) == FILE_TYPE_PIPE
                && SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) == 0
            {
                return Err(io::Error::last_os_error());
            }
        }
    }
    Ok(())
}

/// Programs in bin/ and libexec/ use the same installation root.
pub fn local_host() -> Result<Host> {
    #[cfg(windows)]
    isolate_pipes()?;
    let exe = env::current_exe()?;
    let bin = exe.parent().context("无法确定程序目录")?;
    let root = bin.parent().context("无法确定 VelaLab 根目录")?;
    Host::at_root(root)
}

impl Host {
    /// Explicit root for embedding applications outside the VelaLab installation.
    pub fn at_root(root: &Path) -> Result<Self> {
        let libexec = root.join("libexec");
        let instances = env::var_os("VELALAB_INSTANCES")
            .map(PathBuf::from)
            .unwrap_or_else(|| root.join("instances"));
        let qemu = env::var_os("VELALAB_QEMU")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                libexec
                    .join("qemu")
                    .join(format!("qemu-system-arm{}", env::consts::EXE_SUFFIX))
            });
        Ok(Host::new(
            libexec.join(format!("velalab-emulator{}", env::consts::EXE_SUFFIX)),
            std::path::absolute(qemu)?,
            std::path::absolute(instances)?,
        ))
    }
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct DeviceIssue {
    pub instance: String,
    #[serde(flatten)]
    pub error: crate::OperationError,
}

impl Host {
    pub fn new(
        executable: impl Into<PathBuf>,
        qemu: impl Into<PathBuf>,
        instances: impl Into<PathBuf>,
    ) -> Self {
        Self {
            executable: executable.into(),
            qemu: qemu.into(),
            instances: instances.into(),
            status_streams: Default::default(),
        }
    }

    pub(crate) fn path(&self, name: &str) -> Result<PathBuf> {
        ensure!(
            (1..=48).contains(&name.len())
                && name.as_bytes()[0].is_ascii_alphanumeric()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
            InstanceError::InvalidName
        );
        Ok(self.instances.join(name))
    }

    pub fn device(&self, name: &str) -> Result<Device> {
        let path = self.path(name)?;
        let config: InstanceIdentity = read_json(&path.join("device.json")).map_err(|e| {
            if e.downcast_ref::<std::io::Error>()
                .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound)
            {
                anyhow::Error::new(InstanceError::NotFound).context(name.to_owned())
            } else {
                e
            }
        })?;
        let model = Model::from_identity(&config)?;
        Ok(Device {
            host: self.clone(),
            name: name.to_owned(),
            path,
            config,
            model,
        })
    }

    /// A broken instance never hides the other devices in the directory.
    pub fn devices(&self) -> Result<Vec<Result<DeviceInfo, DeviceIssue>>> {
        let mut list = Vec::new();
        if !self.instances.try_exists()? {
            return Ok(list);
        }
        for entry in fs::read_dir(&self.instances)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let info = self.device(&name).and_then(|d| Ok(d.info(d.running()?)));
            list.push(info.map_err(|error| DeviceIssue {
                instance: name,
                error: crate::OperationError::classify(&error),
            }));
        }
        fn name(row: &Result<DeviceInfo, DeviceIssue>) -> &str {
            match row {
                Ok(info) => &info.instance,
                Err(issue) => &issue.instance,
            }
        }
        list.sort_by(|a, b| name(a).cmp(name(b)));
        Ok(list)
    }

    #[doc(hidden)]
    pub async fn run_worker(
        &self,
        name: &str,
        instance_id: uuid::Uuid,
        session: &str,
        debug: bool,
    ) -> Result<()> {
        ensure!(
            !session.is_empty() && session.bytes().all(|b| b.is_ascii_digit() || b == b'-'),
            "运行编号无效"
        );
        let d = self.device(name)?;
        ensure!(d.config.instance_id == instance_id, InstanceError::Replaced);
        worker::run(d, session, debug).await
    }
}
