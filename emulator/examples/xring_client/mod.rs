// SPDX-License-Identifier: AGPL-3.0-only
//! Requesting exclusive virtual HCI access releases the built-in companion.
use anyhow::{Context, Result};
use companion::{Operation, Radio};
use std::{env, path::PathBuf};
use velalab_emulator::{Host, Session};

pub struct Client {
    pub session: Session,
    pub radio: Radio,
}

impl Client {
    pub async fn open(name: &str) -> Result<Self> {
        let root = env::var_os("VELALAB_INSTANCES")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("instances"));
        let host = Host::new(env::current_exe()?, "qemu-system-arm", &root);
        let device = host.device(name)?;
        let session = device.session()?;
        let port = session.xring_hci_port().await?;
        let radio = Radio::new(
            device.identity().mac.clone(),
            root.join(name).join("companion"),
            port,
        )?;
        Ok(Self { session, radio })
    }

    pub async fn connect(&self) -> Result<()> {
        self.session.status().await?;
        self.radio
            .run(Operation::Connect)
            .await
            .context("连接 XRING 虚拟伴侣")?;
        Ok(())
    }

    pub async fn disconnect(&self) -> Result<()> {
        self.radio
            .run(Operation::Disconnect)
            .await
            .context("断开 XRING 虚拟伴侣")?;
        Ok(())
    }
}
