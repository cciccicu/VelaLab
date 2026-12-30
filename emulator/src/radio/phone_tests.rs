//! Optional probes for an isolated local test instance.
use super::*;
use crate::phone::{
    Air, City, Forecast, Notice, Query, Queued, Reading, Reply, Report, Service, Weather, Wind,
};
use crate::{BluetoothState, ErrorCode, Host, OperationError};
use anyhow::ensure;

fn test_session() -> Result<Session> {
    let host = Host::new("", "", velalab_paths::instances()?);
    host.device(&std::env::var("VELALAB_TEST_DEVICE")?)?
        .session()
}

#[tokio::test]
#[ignore = "disconnects and resumes the specified test instance, posts a local notice and withdraws it"]
async fn phone_link_and_notice() -> Result<()> {
    let s = test_session()?;
    ensure!(
        s.status().await?.bluetooth == Some(BluetoothState::Connected),
        "内置伴侣未连接"
    );
    let notice = Notice {
        source: "org.velalab.test".into(),
        id: getrandom::u32()?,
        time: chrono::Local::now().fixed_offset(),
        app_name: "VelaLab".into(),
        title: "Local notice".into(),
        subtitle: String::new(),
        text: "腕上测试 Orion".into(),
    };
    let companion = s.companion();
    companion.disconnect().await?;
    let offline = companion.post_notice(notice.clone()).await;
    let disconnected = s.status().await?.bluetooth;
    companion.connect().await?;
    assert_eq!(disconnected, Some(BluetoothState::Disconnected));
    assert_eq!(
        OperationError::classify(&offline.unwrap_err()).code,
        ErrorCode::CompanionDisconnected
    );
    assert_eq!(s.status().await?.bluetooth, Some(BluetoothState::Connected));

    let Queued { before, link } = companion.post_notice(notice.clone()).await?;
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    let result = companion.withdraw_notice(&notice.source, notice.id).await?;
    assert_eq!(result.link, link);
    let batch = companion.events(Some(&before)).await?;
    assert!(
        batch
            .events
            .iter()
            .all(|e| e.link == link && e.cursor.sequence > before.sequence)
    );
    println!("{batch:?}");
    Ok(())
}

// This probe requires an idle test link. No other phone client sends
// commands during the test, so it can check the next matching response.
async fn observe_command(
    s: &Session,
    queued: Queued,
    service: Service,
    command: u32,
) -> Result<Reply> {
    let Queued { before, link } = queued;
    timeout(std::time::Duration::from_secs(12), async {
        let mut after = before;
        loop {
            let batch = s.companion().events(Some(&after)).await?;
            ensure!(batch.missed == 0, "收包记录丢失");
            for event in batch.events {
                ensure!(event.link == link, "伴侣连接已更换");
                if event.service == service && event.command == command {
                    return Ok(event.reply);
                }
            }
            after = batch.cursor;
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        }
    })
    .await
    .with_context(|| format!("未观察到 {service:?} 命令 {command} 的响应"))?
}

#[tokio::test]
#[ignore = "queries the current system settings and battery over a local virtual companion"]
async fn phone_queries() -> Result<()> {
    let s = test_session()?;
    for (query, command) in [
        (Query::Battery, 1),
        (Query::Storage, 62),
        (Query::AppLayout, 31),
        (Query::Preferences, 14),
    ] {
        let reply = observe_command(
            &s,
            s.companion().request(query).await?,
            Service::System,
            command,
        )
        .await?;
        println!("{query:?} {reply:?}");
        let Reply::System(reading) = reply else {
            anyhow::bail!("未获得 {query:?} 数据")
        };
        ensure!(
            matches!(
                (query, reading),
                (
                    Query::Battery,
                    Reading::Battery {
                        percent: 0..=100,
                        ..
                    }
                ) | (Query::Storage, Reading::Storage { .. })
                    | (Query::AppLayout, Reading::AppLayout { .. })
                    | (Query::Preferences, Reading::Preferences { .. })
            ),
            "响应类型或字段值不匹配"
        );
    }
    Ok(())
}

#[tokio::test]
#[ignore = "adds, populates and removes a synthetic weather location on a fresh test instance"]
async fn weather_on_empty_device() -> Result<()> {
    let s = test_session()?;
    let count = observe_command(
        &s,
        s.companion().request_weather_locations().await?,
        Service::Weather,
        5,
    )
    .await?;
    ensure!(
        count == Reply::Cities(vec![]),
        "请使用天气地点为空的测试实例"
    );
    let city = City {
        name: "哈尔滨".into(),
        location_key: "101050101".into(),
    };
    let config = observe_command(
        &s,
        s.companion().request_weather_config().await?,
        Service::Weather,
        9,
    )
    .await?;
    ensure!(
        matches!(config, Reply::WeatherConfig { .. }),
        "未取得温标和预警配置"
    );
    let added = observe_command(
        &s,
        s.companion().add_weather_location(city.clone()).await?,
        Service::Weather,
        7,
    )
    .await?;
    ensure!(added == Reply::ErrorCode(0), "添加地点回复 {added:?}");
    let posted = async {
        let count = observe_command(
            &s,
            s.companion().request_weather_locations().await?,
            Service::Weather,
            5,
        )
        .await?;
        ensure!(
            count == Reply::Cities(vec![city.clone()]),
            "添加后设备地点不符"
        );
        let wind = Wind {
            degrees: 125,
            beaufort: 4,
        };
        let air = Air {
            index: 42,
            label: "优".into(),
        };
        let current = Report::Current {
            condition: 14,
            celsius: -7,
            relative_humidity: 63,
            wind,
            uv_index: 3,
            air: air.clone(),
            pressure_pa: Some(98_700),
        };
        let row = Forecast {
            low_c: -10,
            high_c: -2,
            condition_from: 14,
            condition_to: 15,
            air,
            wind: Some(wind),
            sunlight: None,
        };
        let published = chrono::Local::now().fixed_offset();
        for report in [
            current,
            Report::Daily(vec![row.clone(); 7]),
            Report::Hourly(vec![row; 24]),
        ] {
            let data = Weather {
                published,
                city: city.name.clone(),
                name: city.name.clone(),
                location_key: city.location_key.clone(),
                current_location: true,
                report,
            };
            s.companion().send_weather(data).await?;
        }
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        Ok::<_, anyhow::Error>(())
    }
    .await;
    let removed = observe_command(
        &s,
        s.companion().remove_weather_location(city).await?,
        Service::Weather,
        8,
    )
    .await;
    posted?;
    assert_eq!(removed?, Reply::ErrorCode(0));
    assert_eq!(
        observe_command(
            &s,
            s.companion().request_weather_locations().await?,
            Service::Weather,
            5
        )
        .await?,
        Reply::Cities(vec![])
    );
    Ok(())
}

#[tokio::test]
#[ignore = "sets time and hour cycle on a disposable local test instance"]
async fn phone_clock_format() -> Result<()> {
    let s = test_session()?;
    let wanted = match std::env::var("VELALAB_TEST_HOUR_CYCLE")?.as_str() {
        "12" => HourCycle::H12,
        "24" => HourCycle::H24,
        _ => anyhow::bail!("VELALAB_TEST_HOUR_CYCLE 应为 12 或 24"),
    };
    ensure!(s.hour_cycle().await?.is_some(), "实例没有可读取的时制");
    s.set_time(chrono::Local::now().fixed_offset(), Some(wanted))
        .await?;
    timeout(std::time::Duration::from_secs(35), async {
        loop {
            if s.hour_cycle().await? == Some(wanted) {
                return Ok::<_, anyhow::Error>(());
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    })
    .await
    .context("时制未发布")??;
    println!("时制已发布，下一次手动校时或冷启动后可复查");
    Ok(())
}

/// Poll only the device's battery report. Each physical edge is applied once.
async fn wait_charge_state(s: &Session, expected: i32) -> Result<()> {
    use std::time::Duration;
    timeout(Duration::from_secs(30), async {
        loop {
            let report = observe_command(
                s,
                s.companion().request(Query::Battery).await?,
                Service::System,
                1,
            )
            .await?;
            let Reply::System(Reading::Battery {
                percent,
                charging: Some(state),
            }) = report
            else {
                anyhow::bail!("缺少充电状态，收到 {report:?}")
            };
            println!("系统电量 {percent}%，状态 {state}");
            if state == expected {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(750)).await;
        }
    })
    .await
    .with_context(|| format!("设备未报告充电状态 {expected}"))?
}

#[tokio::test]
#[ignore = "plugs and unplugs the charger of an idle, partly charged BES test instance"]
async fn phone_charge_edges() -> Result<()> {
    use crate::{HardwareInput, RawHardware};
    let s = test_session()?;
    let generation = s.status().await?.boot_generation;
    ensure!(
        matches!(
            s.raw_hardware().await?,
            RawHardware::Bes {
                battery_percent: 10..=90,
                power_connected: false,
                ..
            }
        ),
        "需要未插电且电量输入为 10% 到 90% 的 BES 实例"
    );
    wait_charge_state(&s, 2).await?;
    s.set_hardware(HardwareInput::Power(true)).await?;
    let charging = wait_charge_state(&s, 1).await;
    s.set_hardware(HardwareInput::Power(false)).await?;
    charging?;
    wait_charge_state(&s, 2).await?;
    ensure!(s.status().await?.boot_generation == generation, "发生复位");
    Ok(())
}
