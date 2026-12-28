// SPDX-License-Identifier: AGPL-3.0-only
//! Test a local S4 JS application over the ordinary virtual companion.
//! Disconnect the regular VelaLab client before running this example.
mod xring_client;
use anyhow::{Context, Result, ensure};
use companion::{Operation, Outcome, Radio};
use corelib::events::{self, CoreEvent};
use serde_json::{Value, json};
use std::{env, fs, path::Path, time::Duration};
use tokio::{
    sync::broadcast::Receiver,
    time::{sleep, timeout},
};
use velalab_emulator::SensorInput;
use velalab_emulator::{Device, XringDiagnostics};
use xring_client::Client;

const APP: &str = "org.velalab.relay";

async fn receive(rx: &mut Receiver<CoreEvent>, addr: &str, kind: &str) -> Result<Value> {
    timeout(Duration::from_secs(10), async {
        loop {
            let CoreEvent::InterconnectMessage(msg) = rx.recv().await? else {
                continue;
            };
            if msg.device_addr != addr || msg.pkg_name != APP {
                continue;
            }
            ensure!(msg.payload.len() < 512, "Pressure Lab 响应过长");
            let response: Value =
                serde_json::from_slice(&msg.payload).context("Pressure Lab 响应不是 JSON")?;
            ensure!(response["kind"] == kind, "期望 {kind}，收到 {response}");
            return Ok(response);
        }
    })
    .await
    .with_context(|| format!("等待 Pressure Lab 的 {kind} 消息超时"))?
}

async fn snapshot(device: &Device, session: &str) -> Result<XringDiagnostics> {
    let state = device.status().await?;
    ensure!(state.session.as_deref() == Some(session), "实例已重启");
    state
        .probe
        .and_then(|p| p.xring)
        .context("无法读气压计状态")
}

fn check_reply(reply: &Value, ticket: &str, pa: u32, previous: u64) -> Result<u64> {
    ensure!(reply["ticket"] == ticket, "收到不对应的回复 {reply}");
    let count = reply["count"].as_u64().context("缺少样本计数")?;
    ensure!(count > previous, "没有新的应用采样 {reply}");
    let pressure = reply["hpa"].as_f64().context("缺少应用气压读数")?;
    ensure!(
        (pressure * 100.0 - f64::from(pa)).abs() <= 1.0,
        "应用气压偏离输入 {pa} Pa 超过 1 Pa，收到 {reply}"
    );
    Ok(count)
}

async fn measure(device: &Device, radio: &Radio, session: &str, path: &Path) -> Result<Value> {
    let addr = &device.config().mac;
    let Outcome::Apps { apps } = radio.run(Operation::Apps).await? else {
        anyhow::bail!("应用列表响应类型异常");
    };
    ensure!(apps.iter().any(|app| app.package == APP), "请先安装 {APP}");
    let mut rx = events::subscribe();
    device.wake().await?;
    radio
        .run(Operation::Launch {
            package: APP.into(),
            page: String::new(),
        })
        .await?;
    let hello = receive(&mut rx, addr, "ready").await?;
    let mut rows = Vec::new();
    let mut previous = 0;
    for pa in [101325, 95500, 101325] {
        let start = snapshot(device, session).await?;
        device
            .set_sensor(SensorInput::Barometer { pa, centi_c: 2500 })
            .await?;
        // The S4 applies an eight-sample moving average. Wait for a full
        // window plus an in-flight transfer and one publication interval.
        // Avoid relying on a particular TCG speed or host load.
        let baseline = snapshot(device, session).await?.baro_samples;
        timeout(Duration::from_secs(8), async {
            loop {
                sleep(Duration::from_millis(100)).await;
                let d = snapshot(device, session).await?;
                ensure!(d.baro_pa == Some(pa), "采样期间输入已改变");
                if d.baro_samples.saturating_sub(baseline) >= 10 {
                    return Ok::<_, anyhow::Error>(());
                }
            }
        })
        .await
        .context("等待 SP 气压采样超时")??;
        // The radio carries the ticket only. The value must come through
        // the simulated I2C device, sensor processor and JS callback.
        let ticket = format!("{:08x}", getrandom::u32()?);
        let request = json!({"kind":"read","ticket":ticket});
        timeout(
            Duration::from_secs(5),
            corelib::device::thirdparty_app::send_message(
                addr.clone(),
                APP.into(),
                serde_json::to_vec(&request)?,
            ),
        )
        .await
        .context("下发请求超时")?
        .context("下发读数请求")?;
        let response = receive(&mut rx, addr, "sample").await?;
        let end = snapshot(device, session).await?;
        ensure!(
            end.baro_samples > start.baro_samples
                && end.acl_tx > start.acl_tx
                && end.acl_rx > start.acl_rx
                && end.virtual_ms > start.virtual_ms,
            "本次采样缺少气压或双向蓝牙传输计数"
        );
        let row = json!({"pressure_pa":pa, "request":request, "response":response,
            "start_ms":start.virtual_ms, "end_ms":end.virtual_ms,
            "samples":end.baro_samples-start.baro_samples, "acl_tx":end.acl_tx-start.acl_tx,
            "acl_rx":end.acl_rx-start.acl_rx});
        let index = rows.len() + 1;
        fs::write(
            path.join(format!("sample-{index}.json")),
            serde_json::to_vec_pretty(&row)?,
        )?;
        previous = check_reply(&response, &ticket, pa, previous)?;
        // The UI commit may follow the interconnect callback.
        sleep(Duration::from_millis(120)).await;
        fs::write(
            path.join(format!("sample-{index}.png")),
            device.frame().await?.png()?,
        )?;
        rows.push(row);
    }
    Ok(json!({"app":APP,"session":session,"hello":hello,"readings":rows}))
}

#[tokio::main]
async fn main() -> Result<()> {
    let [name, folder]: [String; 2] = env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| anyhow::anyhow!("用法 xring_relay <S4 开发实例> <新输出目录>"))?;
    let client = Client::open(&name).await?;
    let device = &client.device;
    let session = client.session.as_str();
    ensure!(
        device.model().board == "o62m",
        "{name} 需要 S4 周年版开发实例"
    );
    let original = snapshot(device, session).await?;
    let pressure = original.baro_pa.context("缺少气压输入")?;
    let temperature = original.baro_centi_c.context("缺少温度输入")?;
    let path = Path::new(&folder);
    fs::create_dir(path).with_context(|| format!("需要新目录 {}", path.display()))?;
    client.connect().await?;
    let result = measure(device, &client.radio, session, path).await;
    let end = client.disconnect().await;
    let restore = async {
        let d = snapshot(device, session).await?;
        if d.baro_pa != Some(pressure) || d.baro_centi_c != Some(temperature) {
            device
                .set_sensor(SensorInput::Barometer {
                    pa: pressure,
                    centi_c: temperature,
                })
                .await?;
        }
        Ok::<_, anyhow::Error>(())
    }
    .await;
    let result = result?;
    end?;
    restore.context("还原原始气压与温度输入")?;
    println!("{result}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_and_matching_reply() {
        let reply = json!({"ticket":"abc12345","count":8,"hpa":1013.25});
        assert_eq!(check_reply(&reply, "abc12345", 101325, 7).unwrap(), 8);
        assert!(check_reply(&reply, "abc12345", 101325, 8).is_err());
        assert!(check_reply(&reply, "de012345", 101325, 7).is_err());
        assert!(check_reply(&reply, "abc12345", 95500, 7).is_err());
        let stale = json!({"ticket":"abc12345","count":9,"hpa":962.28125});
        assert!(check_reply(&stale, "abc12345", 95500, 8).is_err());
    }
}
