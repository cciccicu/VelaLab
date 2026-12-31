use super::Switch;
use anyhow::{Context, Result};
use clap::Subcommand;
use emulator::{
    Session,
    phone::{City, Companion, Cursor, Queued, Setting},
};
use std::{path::PathBuf, time::Duration};
use velalab_device_io::phone::{Layout, Notice, Query, Unit};

mod events;

#[derive(Subcommand)]
pub enum Command {
    /// 连接内置伴侣，外部客户端须先断开
    Builtin,
    /// 断开内置伴侣
    Disconnect,
    /// 释放内置连接并打开本机 AstroBox
    Astrobox,
    /// 向设备发送系统查询，稍后通过 events 获取设备上报
    Request { query: Query },
    /// 读取收包历史，包括主动上报。断开后仍可读
    Events {
        /// 从上次事件或请求给出的“会话:序号”之后开始读取
        #[arg(long,value_parser=cursor)]
        cursor: Option<Cursor>,
        /// 持续显示新上报，按 Ctrl+C 停止
        #[arg(long)]
        follow: bool,
    },
    /// 推送通知，至少提供标题或正文
    Notify(Notice),
    /// 按来源和编号撤回通知
    Withdraw { source: String, id: u32 },
    /// 模拟手机修改手表设置或报告勿扰状态
    #[command(subcommand)]
    Configure(Configure),
    /// 根据当前连接最新应用顺序事件的游标和完整下标排列重排应用
    ReorderApps {
        /// 查询 app-order 后，从对应事件行复制“会话:序号”
        #[arg(value_parser=cursor)]
        snapshot: Cursor,
        /// 从 0 开始，包含隐藏应用，每个下标恰好一次
        #[arg(required=true,num_args=1..)]
        indices: Vec<usize>,
    },
    /// 推送天气、管理地点和温标
    #[command(subcommand)]
    Weather(Weather),
}

#[derive(Subcommand)]
pub enum Configure {
    /// 将应用列表设为列表、网格或带文字网格
    AppLayout { layout: Layout },
    /// 是否跟随手机的勿扰模式
    SyncDnd { state: Switch },
    /// 报告手机当前勿扰状态
    PhoneDnd { state: Switch },
    /// 设置通知亮屏、手机锁屏和佩戴条件
    Notifications {
        /// 收到通知时自动亮屏
        #[arg(long)]
        auto_screen: Switch,
        /// 只在手机锁屏时提醒
        #[arg(long)]
        only_lockscreen: Switch,
        /// 只在佩戴设备时提醒
        #[arg(long)]
        only_wear: Option<Switch>,
    },
}

impl From<Configure> for Setting {
    fn from(c: Configure) -> Self {
        match c {
            Configure::AppLayout { layout } => Self::AppLayout(layout.into()),
            Configure::SyncDnd { state } => Self::SyncDnd(state.enabled()),
            Configure::PhoneDnd { state } => Self::PhoneDnd(state.enabled()),
            Configure::Notifications {
                auto_screen,
                only_lockscreen,
                only_wear,
            } => Self::Notifications {
                auto_screen: auto_screen.enabled(),
                only_lockscreen: only_lockscreen.enabled(),
                only_wear: only_wear.map(Switch::enabled),
            },
        }
    }
}

#[derive(Subcommand)]
pub enum Weather {
    /// 从 JSON 文件推送实况、逐日或逐时预报
    Send { file: PathBuf },
    /// 请求地点列表
    Locations,
    /// 通过地点编号和名称添加天气地点
    Add { location_key: String, name: String },
    /// 移除指定天气地点，编号和名称可从地点列表上报中取得
    Remove { location_key: String, name: String },
    /// 请求温标和预警设置
    Config,
    /// 设置温标和天气预警开关
    SetConfig {
        unit: Unit,
        /// 是否接收天气预警
        #[arg(long)]
        alerts: Switch,
    },
}

impl Weather {
    async fn send(self, phone: &Companion<'_>) -> Result<Queued> {
        match self {
            Self::Send { file } => {
                let report: velalab_device_io::phone::Weather =
                    serde_json::from_slice(&std::fs::read(&file)?)
                        .with_context(|| format!("解析天气文件 {}", file.display()))?;
                phone.send_weather(report.into()).await
            }
            Self::Locations => phone.request_weather_locations().await,
            Self::Add { location_key, name } => {
                phone
                    .add_weather_location(City { location_key, name })
                    .await
            }
            Self::Remove { location_key, name } => {
                phone
                    .remove_weather_location(City { location_key, name })
                    .await
            }
            Self::Config => phone.request_weather_config().await,
            Self::SetConfig { unit, alerts } => {
                phone
                    .set_weather_config(unit.into(), alerts.enabled())
                    .await
            }
        }
    }
}

fn cursor(s: &str) -> Result<Cursor> {
    let (session, n) = s
        .rsplit_once(':')
        .filter(|(s, _)| !s.is_empty())
        .context("游标格式为 会话:序号")?;
    Ok(Cursor {
        session: session.to_owned(),
        sequence: n.parse().context("伴侣事件序号无效")?,
    })
}

async fn events(
    phone: &Companion<'_>,
    mut after: Option<Cursor>,
    follow: bool,
    json: bool,
) -> Result<()> {
    let mut first = true;
    loop {
        let batch = phone.events(after.as_ref()).await?;
        let show = first || !batch.events.is_empty() || batch.missed != 0;
        if json {
            if !follow {
                return crate::json(&batch);
            }
            if show {
                crate::json_line(&batch)?;
            }
        } else {
            if batch.missed != 0 {
                eprintln!("已有 {} 条伴侣事件移出历史窗口", batch.missed);
            }

            if first && batch.events.is_empty() {
                println!("没有新的设备上报");
            }
            for event in batch.events {
                events::print(event)?;
            }
            if show {
                println!(
                    "下次续读  --cursor {}:{}",
                    batch.cursor.session, batch.cursor.sequence
                );
            }
        }
        if !follow || crate::OUTPUT_ERROR.get().is_some() {
            return Ok(());
        }
        after = Some(batch.cursor);
        first = false;
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

impl Command {
    pub async fn run(self, session: &Session, json: bool) -> Result<()> {
        let phone = session.companion();
        let ack = match self {
            Self::Astrobox => {
                phone.open_astrobox().await?;
                if json {
                    return crate::json(&serde_json::json!({"astrobox_requested":true}));
                }
                println!("已请求 AstroBox 接管，请在 Mirage Connect 查看连接结果");
                return Ok(());
            }
            Self::Builtin => {
                phone.connect().await?;
                if json {
                    return crate::json(&serde_json::json!({"connected":true}));
                }
                println!("内置伴侣已连接");
                return Ok(());
            }
            Self::Disconnect => {
                phone.disconnect().await?;
                if json {
                    return crate::json(&serde_json::json!({"connected":false}));
                }
                println!("内置伴侣已断开");
                return Ok(());
            }
            Self::Events { cursor, follow } => return events(&phone, cursor, follow, json).await,
            Self::Request { query } => phone.request(query.into()).await?,
            Self::Notify(notice) => phone.post_notice(notice.into()).await?,
            Self::Withdraw { source, id } => phone.withdraw_notice(&source, id).await?,
            Self::Configure(c) => phone.configure(c.into()).await?,
            Self::ReorderApps { snapshot, indices } => {
                phone.reorder_apps(&snapshot, &indices).await?
            }
            Self::Weather(w) => w.send(&phone).await?,
        };
        if json {
            return crate::json(&ack);
        }
        println!(
            "请求已入队  连接 {}  查看上报  companion events --cursor {}:{}",
            ack.link, ack.before.session, ack.before.sequence
        );
        Ok(())
    }
}
