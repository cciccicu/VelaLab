use super::super::yes_no;
use anyhow::Result;
use emulator::phone::{Event, HourMinute, Reading, Reply, Service};
use std::fmt::Display;

fn optional<T: Display>(value: Option<T>) -> String {
    value.map_or_else(|| "未上报".into(), |v| v.to_string())
}

// Raw values on newer firmware must remain distinguishable from missing data.
fn code(value: Option<i32>, labels: &[&str]) -> String {
    let Some(n) = value else {
        return "未上报".into();
    };
    match labels.get(n as usize) {
        Some(label) => format!("{label}（{n}）"),
        None => n.to_string(),
    }
}

fn switch(value: Option<i32>) -> String {
    code(value, &["不支持", "开", "关"])
}

fn clock(time: Option<HourMinute>) -> String {
    optional(time.map(|v| format!("{:02}:{:02}", v.hour, v.minute)))
}

pub(super) fn print(event: Event) -> Result<()> {
    let service = match event.service {
        Service::Notification => "通知",
        Service::Weather => "天气",
        Service::System => "系统",
    };
    print!(
        "{}  {}:{}  连接 {}  {service} #{}  ",
        event
            .time
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M:%S%.3f %:z"),
        event.cursor.session,
        event.cursor.sequence,
        event.link,
        event.command
    );
    match event.reply {
        Reply::System(reading) => system(reading)?,
        Reply::ErrorCode(n) => println!("设备返回码 {n}"),
        Reply::WeatherConfig { unit, alerts } => println!(
            "温标 {}  预警 {}",
            code(unit, &["未指定", "摄氏", "华氏"]),
            switch(alerts)
        ),
        Reply::Cities(cities) => {
            println!("天气地点 {} 个", cities.len());
            for city in cities {
                println!("  {}  {}", city.location_key, city.name);
            }
        }
        Reply::Data => println!("已收到数据，未解析内容"),
        Reply::Empty => println!("无附带数据"),
    }
    Ok(())
}

fn system(reading: Reading) -> Result<()> {
    match reading {
        Reading::Battery { percent, charging } => println!(
            "电量 {percent}%  充电状态 {}",
            code(charging, &["未知", "充电中", "未充电", "已充满"])
        ),
        Reading::Status {
            battery,
            charging,
            wearing,
            sleeping,
        } => println!(
            "电量 {}  充电 {}  佩戴 {}  睡眠 {}",
            optional(battery.map(|v| format!("{v}%"))),
            yes_no(Some(charging)),
            yes_no(Some(wearing)),
            yes_no(Some(sleeping))
        ),
        Reading::Changed {
            charging,
            wearing,
            sleeping,
        } => {
            print!("状态变化");
            if charging.is_some() {
                print!(
                    "  充电 {}",
                    code(charging, &["未知", "开始", "停止", "完成"])
                );
            }
            if wearing.is_some() {
                print!("  佩戴 {}", code(wearing, &["未知", "戴上", "取下"]));
            }
            if sleeping.is_some() {
                print!("  睡眠 {}", code(sleeping, &["未知", "入睡", "醒来"]));
            }
            println!();
        }
        Reading::Wearing(state) => println!(
            "佩戴状态 {}",
            code(Some(state), &["未知", "已佩戴", "未佩戴"])
        ),
        Reading::Storage { used, total } => {
            println!("存储已用 / 总量  {used} / {total}（固件原值）")
        }
        Reading::Preferences {
            notification,
            sync_dnd,
            wear_mode,
            disconnect_alert,
        } => {
            println!(
                "勿扰同步 {}  佩戴模式 {}  断连提醒 {}",
                yes_no(sync_dnd),
                optional(wear_mode),
                yes_no(disconnect_alert)
            );
            if let Some(n) = notification {
                println!(
                    "  通知亮屏 {}  仅手机锁屏时 {}  仅佩戴时 {}",
                    switch(Some(n.auto_screen)),
                    switch(Some(n.only_lockscreen)),
                    switch(n.only_wear)
                );
            }
        }
        Reading::Timing {
            mode,
            start,
            end,
            repeat_days,
        } => println!(
            "勿扰模式 {mode}  开始 {}  结束 {}  重复日掩码 {}",
            clock(start),
            clock(end),
            optional(repeat_days)
        ),
        Reading::AppLayout { layout, supported } => {
            let label = match layout {
                1 => "列表",
                2 => "网格",
                4 => "带文字网格",
                _ => "未知布局",
            };
            println!(
                "应用布局 {label}（{layout}）  支持位 {}",
                optional(supported)
            );
        }
        Reading::Vibration(items) => {
            println!("振动设置 {} 项", items.len());
            for item in items {
                println!(
                    "  类型 {}  波形 {}  内置波形支持位 {}",
                    item.kind,
                    item.id,
                    optional(item.builtins)
                );
            }
        }
        Reading::AppOrder(apps) => {
            println!("应用顺序 {} 项", apps.len());
            crate::table(
                &[
                    "下标",
                    "应用",
                    "标识",
                    "隐藏",
                    "固定",
                    "可移入更多",
                    "在更多中",
                ],
                apps.into_iter()
                    .enumerate()
                    .map(|(index, app)| {
                        vec![
                            index.to_string(),
                            app.name,
                            app.id,
                            yes_no(app.hidden),
                            yes_no(app.persist),
                            yes_no(app.can_more),
                            yes_no(app.in_more),
                        ]
                    })
                    .collect(),
            )?;
        }
        Reading::Sports { items, shortcut } => {
            println!(
                "运动项目 {} 项  快捷方式 {}",
                items.len(),
                optional(shortcut)
            );
            for shown in [true, false] {
                let kinds = items
                    .iter()
                    .filter(|i| i.show == shown)
                    .map(|i| i.kind.to_string())
                    .collect::<Vec<_>>();
                if !kinds.is_empty() {
                    println!(
                        "  {}  {}",
                        if shown { "显示" } else { "隐藏" },
                        kinds.join(", ")
                    );
                }
            }
        }
        Reading::ListTooLong { count } => {
            println!("设备上报 {count} 项，超出可读取范围，未返回明细")
        }
    }
    Ok(())
}
