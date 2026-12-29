// SPDX-License-Identifier: AGPL-3.0-only
//! Requesting exclusive virtual HCI access releases the built-in companion.
use anyhow::{Context, Result};
use companion::{Operation, Radio};
use std::{env, path::PathBuf};
use velalab_emulator::{Host, Session};

pub struct Client {
    pub session: Session,
    companion: PathBuf,
}

impl Client {
    pub fn open(name: &str) -> Result<Self> {
        let root = env::var_os("VELALAB_INSTANCES")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("instances"));
        let host = Host::new(env::current_exe()?, "qemu-system-arm", &root);
        Ok(Self {
            session: host.device(name)?.session()?,
            companion: root.join(name).join("companion"),
        })
    }

    pub async fn connect(&self) -> Result<Radio> {
        let port = self.session.xring_hci_port().await?;
        let radio = Radio::new(
            self.session.device().identity().mac.clone(),
            self.companion.clone(),
            port,
        )?;
        radio
            .run(Operation::Connect)
            .await
            .context("连接 XRING 虚拟伴侣")?;
        Ok(radio)
    }
}

pub async fn disconnect(radio: Radio) -> Result<()> {
    radio
        .run(Operation::Disconnect)
        .await
        .context("断开 XRING 虚拟伴侣")?;
    Ok(())
}
