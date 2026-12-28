// SPDX-License-Identifier: AGPL-3.0-only
//! Exercise the pinned AstroBox virtual HCI host, without a Xiaomi account,
//! companion credentials, a physical adapter, or a vendor protocol payload.
//! First run "inquiry". "pair" requests a regular virtual Bluetooth bond and
//! SPP channel. Confirm on the virtual watch if it presents a pairing dialog.
#[path = "../../.local/AstroBox-NG/src-tauri/modules/bluetooth/src/emu/codec.rs"]
#[allow(dead_code)]
mod codec;
#[path = "../../.local/AstroBox-NG/src-tauri/modules/bluetooth/src/emu/session.rs"]
#[allow(dead_code)]
mod session;

use anyhow::{Context, Result, ensure};
use serde_json::json;
use std::{env, path::PathBuf, time::Duration};
use velalab_emulator::Host;

#[tokio::main]
async fn main() -> Result<()> {
    let [name, phase]: [String; 2] = env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| anyhow::anyhow!("用法 xring_link <实例> inquiry|pair|reconnect"))?;
    ensure!(
        matches!(phase.as_str(), "inquiry" | "pair" | "reconnect"),
        "未知操作 {phase}"
    );
    let root = env::var_os("VELALAB_INSTANCES")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("instances"));
    let host = Host::new(env::current_exe()?, "qemu-system-arm", &root);
    let device = host.device(&name)?;
    ensure!(!device.paired(), "请使用未配置开发伴侣的新建实例");
    let port = device.xring_hci_port().await?;
    let addr = codec::parse_bdaddr(&device.config().mac).context("虚拟设备地址无效")?;
    let store = (phase != "inquiry").then(|| root.join(&name).join("xring-hci").join("link-keys"));
    let peer = session::Session::open("127.0.0.1", port, store).map_err(anyhow::Error::msg)?;
    let result = if phase == "inquiry" {
        peer.inquiry(2, None).map_err(anyhow::Error::msg)?;
        tokio::time::sleep(Duration::from_secs(3)).await;
        let list = peer.stop_inquiry();
        let found = list
            .iter()
            .any(|d| codec::parse_bdaddr(&d.addr) == Some(addr));
        println!(
            "{}",
            json!({"board": device.model().board, "operation": phase, "responses": list.len(), "matched": found})
        );
        if found {
            Ok(())
        } else {
            Err("没有收到该虚拟手表的查询响应".into())
        }
    } else {
        peer.add_device(addr);
        let result = peer.connect_target(addr, &[5], false, None, phase == "reconnect");
        let status = peer.status();
        println!(
            "{}",
            json!({"board": device.model().board, "operation": phase, "bonded":peer.paired(addr), "link":status.link.is_some(), "encrypted": status.encrypted, "rfcomm":status.rfcomm_channel, "spp_open":status.spp_open})
        );
        if status.link.is_some() {
            peer.disconnect();
        }
        result
    };
    peer.close();
    result
        .map_err(anyhow::Error::msg)
        .with_context(|| format!("{name} 虚拟蓝牙 {phase}"))
}
