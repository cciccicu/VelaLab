// SPDX-License-Identifier: AGPL-3.0-only
//! Requesting exclusive virtual HCI access releases the built-in companion.
use anyhow::{Context, Result, ensure};
use companion::{Operation, Radio};
use std::{env, path::PathBuf};
use velalab_emulator::{Device, Host};

pub struct Client {
    pub device: Device,
    pub session: String,
    pub radio: Radio,
}

impl Client {
    pub async fn open(name: &str) -> Result<Self> {
        let root = env::var_os("VELALAB_INSTANCES")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("instances"));
        let host = Host::new(env::current_exe()?, "qemu-system-arm", &root);
        let device = host.device(name)?;
        ensure!(device.paired(), "{name} 需要已配对的开发实例");
        let session = device.status().await?.session.context("请先启动实例")?;
        let port = device.xring_hci_port().await?;
        let radio = Radio::new(
            device.config().mac.clone(),
            root.join(name).join("companion"),
            port,
        )?;
        Ok(Self {
            device,
            session,
            radio,
        })
    }

    pub async fn connect(&self) -> Result<()> {
        ensure!(
            self.device.status().await?.session.as_ref() == Some(&self.session),
            "开发实例会话已改变"
        );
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
