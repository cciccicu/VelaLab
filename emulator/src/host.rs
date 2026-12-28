//! Resolve the installed emulator worker and runtime files for local clients.
use crate::Host;
use anyhow::{Context, Result};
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
