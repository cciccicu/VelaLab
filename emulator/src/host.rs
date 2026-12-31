//! Resolve the installed emulator worker and runtime files for local clients.
use crate::{Device, DeviceInfo, Host, InstanceError, StoredInstance, read_json, worker};
use anyhow::{Context, Result, ensure};
use clap::Parser;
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

fn local_executable() -> Result<PathBuf> {
    #[cfg(windows)]
    isolate_pipes()?;
    Ok(env::current_exe()?)
}

/// Resolve the installation from bin/, and the user's data independently.
pub fn local_host() -> Result<Host> {
    let exe = local_executable()?;
    let bin = exe.parent().context("无法确定程序目录")?;
    let root = bin.parent().context("无法确定 VelaLab 根目录")?;
    Host::at_root(root)
}

impl Host {
    /// Explicit root for embedding applications outside the VelaLab installation.
    pub fn at_root(root: &Path) -> Result<Self> {
        let libexec = root.join("libexec");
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
            velalab_paths::instances()?,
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
        let config: StoredInstance = read_json(&path.join("device.json")).map_err(|e| {
            if e.downcast_ref::<std::io::Error>()
                .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound)
            {
                anyhow::Error::new(InstanceError::NotFound)
                    .context(format!("{name}（实例目录 {}）", self.instances.display()))
            } else {
                e
            }
        })?;
        let selected = crate::model::Selection::from_identity(&config.identity)?;
        Ok(Device {
            host: self.clone(),
            name: name.to_owned(),
            path,
            config,
            model: selected.model,
            firmware: selected.firmware,
        })
    }

    /// Effective storage location, including a VELALAB_HOME override.
    pub fn instances_dir(&self) -> &Path {
        &self.instances
    }

    /// A broken instance never hides the other devices in the directory.
    pub fn devices(&self) -> Result<Vec<Result<DeviceInfo, DeviceIssue>>> {
        let mut list = Vec::new();
        let entries = match fs::read_dir(&self.instances) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(list),
            Err(e) => {
                return Err(e)
                    .with_context(|| format!("无法读取实例目录 {}", self.instances.display()));
            }
        };
        for entry in entries {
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
    pub async fn run_worker() -> Result<()> {
        #[derive(Parser)]
        #[command(version, about = "VelaLab 实例管理进程，由启动设备的操作自动创建")]
        struct Worker {
            instance: String,
            #[arg(hide = true)]
            instance_id: uuid::Uuid,
            #[arg(long)]
            instances: PathBuf,
            #[arg(long)]
            qemu: PathBuf,
            #[arg(long)]
            debug: bool,
            #[arg(long)]
            restart: bool,
            #[arg(long, requires = "restart")]
            force: bool,
        }

        // Only the startup response travels over stdout. A launcher may leave
        // before publication without interrupting the running emulator.
        fn report(result: Result<&crate::lifecycle::Run, &crate::OperationError>) -> Result<()> {
            use std::io::Write;
            let line = serde_json::to_string(&result)?;
            let _ = writeln!(std::io::stdout().lock(), "{line}");
            Ok(())
        }

        let args = Worker::parse();
        let started = async {
            let host = Self::new(local_executable()?, args.qemu, args.instances);
            let d = host.device(&args.instance)?;
            ensure!(
                d.config.instance_id == args.instance_id,
                InstanceError::Replaced
            );
            worker::start(d, args.debug, args.restart.then_some(args.force)).await
        }
        .await;
        match started {
            Ok((run, serve)) => {
                report(Ok(&run))?;
                serve
                    .await
                    .inspect_err(|e| log::error!("管理进程退出，{e:#}"))
            }
            Err(e) => {
                let error = crate::OperationError::new(e, crate::ErrorCode::BootFailed);
                log::error!("启动失败，{error}");
                report(Err(&error))?;
                Err(error.into())
            }
        }
    }
}
