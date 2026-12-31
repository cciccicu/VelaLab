use anyhow::{Context, Result, ensure};
use clap::{Subcommand, ValueEnum};
use emulator::{
    Device, OperationError,
    settings::{Commit, Setting, SettingReading, TimeWindow, Values},
};
use velalab_device_io::settings::{Auto, Key, Value};

#[derive(Subcommand)]
pub enum Command {
    /// 列出固件支持的设置、写入权限和取值范围，关机时也可查询
    List(crate::Output),
    /// 读取运行值和已发布的属性，两者不同时分别显示
    Get {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
        /// 用 settings list 查看当前固件提供的设置
        #[arg(value_parser = parse_key)]
        key: Key,
    },
    /// 等待写入生效并发布，固件支持时提交设置库中全部待保存项
    Set {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
        /// 用 settings list 查看可写项和取值范围
        #[arg(value_parser = parse_key)]
        key: Key,
        /// 开关 on/off，档位用整数，时长如 20s、20000ms 或 automatic，时段如 22:00-07:00
        value: String,
    },
}

fn parse_key(text: &str) -> Result<Key, String> {
    Key::from_str(text, false)
        .map_err(|_| "未知设置，请用 settings list 查看当前固件支持的设置".into())
}

fn minute(text: &str) -> Result<u16> {
    let (hours, minutes) = text.split_once(':').context("时段格式为 HH:MM-HH:MM")?;
    let (h, m) = (
        hours.parse::<u16>().context("小时须为整数")?,
        minutes.parse::<u16>().context("分钟须为整数")?,
    );
    ensure!(h < 24 && m < 60, "时间超出 00:00 到 23:59");
    Ok(h * 60 + m)
}

fn parse(key: Key, text: &str) -> Result<Value> {
    Ok(match text {
        "on" => Value::Switch(true),
        "off" => Value::Switch(false),
        "automatic" => Value::Automatic(Auto::Automatic),
        _ if text.contains(':') => {
            let (start, end) = text.split_once('-').context("时段格式为 HH:MM-HH:MM")?;
            Value::Window(TimeWindow {
                start_minute: minute(start)?,
                end_minute: minute(end)?,
            })
        }
        _ if matches!(key, Key::ScreenTimeout | Key::ReturnHome) => {
            let ms = if let Some(n) = text.strip_suffix("ms") {
                n.parse().context("毫秒数须为非负整数，例如 20000ms")?
            } else if let Some(n) = text.strip_suffix('s') {
                n.parse::<u32>()
                    .context("秒数须为非负整数，例如 20s")?
                    .checked_mul(1000)
                    .context("时长超出范围")?
            } else {
                text.parse().context("时长可用 20s、20000ms 或整数毫秒")?
            };
            Value::Number(ms)
        }
        _ => Value::Number(text.parse().context("请用 settings list 查看取值")?),
    })
}

fn duration(ms: u32) -> String {
    if ms.is_multiple_of(1000) {
        format!("{}s", ms / 1000)
    } else {
        format!("{ms}ms")
    }
}

fn describe(values: Values) -> String {
    match values {
        Values::Switch => "on / off".into(),
        Values::Brightness { min, max } => format!("亮度值 {min}..{max}"),
        Values::Mode { max } => format!("模式编号 0..{max}"),
        Values::Milliseconds { choices, automatic } => {
            let mut options = choices.iter().copied().map(duration).collect::<Vec<_>>();
            if automatic {
                options.push("automatic".into());
            }
            options.join(" / ")
        }
        Values::LocalTimeWindow => "HH:MM-HH:MM".into(),
    }
}

fn display(result: Result<Option<Setting>, OperationError>) -> String {
    let value = match result {
        Ok(Some(
            Setting::ScreenTimeout(emulator::settings::ScreenTimeout::Milliseconds(ms))
            | Setting::ReturnHomeMs(ms),
        )) => return duration(ms),
        Ok(Some(value)) => Value::from(value),
        Ok(None) => return "未设置".into(),
        Err(e) => return format!("读取失败  {e}"),
    };
    match value {
        Value::Switch(on) => if on { "on" } else { "off" }.into(),
        Value::Automatic(_) => "automatic".into(),
        Value::Number(n) => n.to_string(),
        Value::Window(TimeWindow {
            start_minute: a,
            end_minute: b,
        }) => format!("{:02}:{:02}-{:02}:{:02}", a / 60, a % 60, b / 60, b % 60),
    }
}

fn name(key: Key) -> String {
    key.to_possible_value().unwrap().get_name().to_owned()
}

fn show(r: SettingReading) {
    let key = name(r.key.into());
    if r.live.is_ok() && r.live == r.published {
        println!("{key}  {}  （运行值与属性一致）", display(r.live));
    } else {
        println!(
            "{key}  运行值  {}    属性值  {}",
            display(r.live),
            display(r.published)
        );
    }
}

impl Command {
    pub async fn run(self, device: &Device) -> Result<()> {
        match self {
            Self::List(output) => {
                let list = device.settings_catalog()?;
                if output.json {
                    return crate::json(&list);
                }
                crate::table(
                    &["设置", "权限", "可选值"],
                    list.entries
                        .into_iter()
                        .map(|d| {
                            vec![
                                name(d.key.into()),
                                if d.writable { "读写" } else { "只读" }.into(),
                                describe(d.values),
                            ]
                        })
                        .collect(),
                )?;
                println!(
                    "保存方式  {}",
                    if list.can_commit {
                        "发布后提交设置库"
                    } else {
                        "固件自行保存"
                    }
                );
            }
            Self::Get { key, json } => {
                let reading = device.session()?.settings().read(key.into()).await?;
                if let (Err(live), Err(published)) = (&reading.live, &reading.published) {
                    anyhow::bail!("{}  运行值与属性均读取失败，{live}，{published}", name(key));
                }
                if json {
                    return crate::json(&reading);
                }
                show(reading);
            }
            Self::Set { key, value, json } => {
                let result = device
                    .session()?
                    .settings()
                    .write_and_save(key.setting(parse(key, &value)?)?)
                    .await;
                if let Err(error) = &result
                    && let Some(e) = error.downcast_ref::<emulator::settings::PublicationError>()
                {
                    if json {
                        crate::json(&serde_json::json!({"observed":e.last}))?;
                    } else {
                        show(e.last.clone());
                    }
                }
                let (reading, saved) = result?;
                if json {
                    let commit = match saved {
                        Some(Commit::Confirmed) => "confirmed",
                        Some(Commit::Submitted) => "submitted",
                        None => "firmware",
                    };
                    return crate::json(&serde_json::json!({"observed":reading,"commit":commit}));
                }
                show(reading);
                println!(
                    "{}",
                    match saved {
                        Some(Commit::Confirmed) => "设备已确认保存",
                        Some(Commit::Submitted) => "已请求保存，固件未提供确认",
                        None => "已发布，由固件自行保存",
                    }
                );
            }
        }
        Ok(())
    }
}
