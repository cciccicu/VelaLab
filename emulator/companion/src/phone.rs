//! Phone-originated traffic on the worker's authenticated virtual link.
//! A send receipt describes the local queue. Inbound packets form an independent
//! stream because a protocol command number is not a transaction identifier.
pub mod system;
pub mod weather;

use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Datelike, FixedOffset, Utc};
use corelib::device::{
    notification::{self, NotificationContent},
    xiaomi::{
        XiaomiDevice,
        components::auth::AuthComponent,
        packet::{cipher, dispatcher},
    },
};
use pb::xiaomi::protocol::{
    WearPacket,
    wear_packet::{Payload, Type},
};
use prost::Message;
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Command {
    Post(Notice),
    Withdraw { source: String, id: u32 },
    Weather(weather::Weather),
    WeatherControl(weather::Control),
    Query(system::Query),
    Configure(system::Setting),
    ReorderApps(system::ReorderApps),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Notice {
    pub source: String,
    pub id: u32,
    pub app_name: String,
    pub title: String,
    pub subtitle: String,
    pub text: String,
    pub time: DateTime<FixedOffset>,
}

fn check_text(field: &str, text: &str, required: bool) -> Result<()> {
    ensure!(!required || !text.trim().is_empty(), "{field} 不能为空");
    ensure!(!text.contains('\0'), "{field} 含 NUL 字符");
    Ok(())
}

fn notice_content(notice: Notice) -> Result<(String, NotificationContent)> {
    check_text("通知来源", &notice.source, true)?;
    check_text("应用名", &notice.app_name, true)?;
    check_text("标题", &notice.title, false)?;
    check_text("副标题", &notice.subtitle, false)?;
    check_text("正文", &notice.text, false)?;
    ensure!(
        !notice.title.is_empty() || !notice.text.is_empty(),
        "通知缺少标题和正文"
    );
    let timestamp_ms = notice
        .time
        .timestamp_millis()
        .try_into()
        .context("通知时间早于 Unix 纪元")?;
    ensure!(
        notice.time.with_timezone(&chrono::Local).year() <= 9999,
        "通知年份超出四位数"
    );
    Ok((
        notice.source,
        NotificationContent {
            id: notice.id,
            app_name: notice.app_name,
            title: notice.title,
            sub_title: notice.subtitle,
            text: notice.text,
            timestamp_ms,
            live_activity: None,
        },
    ))
}

/// Keep lookup, authentication check and insertion in the same ECS turn.
#[derive(Debug)]
pub struct InvalidInput;

impl std::fmt::Display for InvalidInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("伴侣参数无效")
    }
}

async fn enqueue_packet(addr: String, packet: WearPacket) -> Result<()> {
    if packet.encoded_len() > 16 * 1024 {
        return Err(anyhow::anyhow!("伴侣报文超过 16 KiB")).context(InvalidInput);
    }
    corelib::ecs::with_rt_mut(move |rt| {
        let entity = rt.device_entity(&addr).context("虚拟设备已断开")?;
        let world = rt.world_mut();
        ensure!(
            world
                .get::<AuthComponent>(entity)
                .is_some_and(|a| a.is_authed),
            "内置伴侣尚未完成认证"
        );
        let mut device = world
            .get_mut::<XiaomiDevice>(entity)
            .context("当前设备不支持小米协议")?;
        cipher::enqueue_pb_packet(&mut device, packet, "VelaLab::phone");
        Ok(())
    })
    .await
}

impl Command {
    pub(super) async fn enqueue(self, addr: String, inbox: &Inbox) -> Result<()> {
        match self {
            Self::Configure(setting) => enqueue_packet(addr, setting.packet()).await,
            Self::ReorderApps(order) => enqueue_packet(addr, order.packet(inbox)?).await,
            Self::Query(query) => enqueue_packet(addr, query.packet()).await,
            Self::WeatherControl(control) => {
                enqueue_packet(addr, control.packet().context(InvalidInput)?).await
            }
            Self::Weather(weather) => {
                enqueue_packet(addr, weather.packet().context(InvalidInput)?).await
            }
            Self::Post(notice) => {
                let (source, content) = notice_content(notice).context(InvalidInput)?;
                notification::send(addr, source, content).await
            }
            Self::Withdraw { source, id } => {
                check_text("通知来源", &source, true).context(InvalidInput)?;
                notification::remove(addr, source, id).await
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub enum Service {
    Notification,
    Weather,
    System,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub enum Reply {
    System(system::Reading),
    ErrorCode(i32),
    WeatherConfig {
        unit: Option<i32>,
        alerts: Option<i32>,
    },
    Cities(Vec<weather::City>),
    Data,
    Empty,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    pub sequence: u64,
    pub link: u64,
    pub time: DateTime<Utc>,
    pub service: Service,
    pub command: u32,
    pub reply: Reply,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Batch {
    pub events: Vec<Event>,
    pub lost: u64,
    pub next: u64,
}

const CAPACITY: usize = 128;

#[derive(Default)]
struct History {
    sequence: u64,
    link: u64,
    connected: bool,
    consumed_order: u64,
    events: VecDeque<Event>,
}

impl History {
    fn record(&mut self, service: Service, command: u32, reply: Reply) {
        if !self.connected {
            return;
        }
        if self.events.len() == CAPACITY {
            self.events.pop_front();
        }
        self.sequence += 1;
        self.events.push_back(Event {
            sequence: self.sequence,
            link: self.link,
            time: Utc::now(),
            service,
            command,
            reply,
        });
    }
}

#[derive(Clone, Default)]
pub(super) struct Inbox(Arc<Mutex<History>>);

impl Inbox {
    pub(super) fn listen(addr: String) -> Self {
        let inbox = Self::default();
        // The upstream registry lives for the process lifetime. Each worker
        // owns one radio and one observer, even across disconnects and resets.
        let history = Arc::downgrade(&inbox.0);
        dispatcher::register_observer(Arc::new(move |event| {
            if event.device_id != addr {
                return;
            }
            let service = match event.protobuf_type_id {
                Some(t) if t == Type::Notification as u32 => Service::Notification,
                Some(t)
                    if t == Type::System as u32
                        && event.protobuf_packet_id.is_some_and(system::observed) =>
                {
                    Service::System
                }
                Some(t) if t == Type::Weather as u32 => Service::Weather,
                _ => return,
            };
            let Some(inbox) = history.upgrade() else {
                return;
            };
            if let Ok(packet) = WearPacket::decode(event.payload.as_slice()) {
                let reply = match packet.payload {
                    Some(Payload::System(data)) if service == Service::System => {
                        system::response(data)
                    }
                    Some(Payload::Weather(data)) => weather::response(data),
                    Some(Payload::ErrorCode(code)) => Reply::ErrorCode(code),
                    Some(_) => Reply::Data,
                    None => Reply::Empty,
                };
                Self(inbox).lock().record(service, packet.id, reply);
            }
        }));
        inbox
    }

    fn lock(&self) -> MutexGuard<'_, History> {
        self.0.lock().unwrap()
    }

    pub(super) fn connected(&self) {
        let mut h = self.lock();
        h.link += 1;
        h.connected = true;
    }

    pub(super) fn disconnected(&self) {
        self.lock().connected = false;
    }

    pub(super) fn cursor(&self) -> (u64, u64) {
        let h = self.lock();
        (h.sequence, h.link)
    }

    pub(super) fn read(&self, after: u64) -> Result<Batch> {
        let h = self.lock();
        ensure!(after <= h.sequence, "收包游标超过当前运行记录");
        Ok(Batch {
            events: h
                .events
                .iter()
                .filter(|e| e.sequence > after)
                .cloned()
                .collect(),
            lost: (h.sequence - after).saturating_sub(h.events.len() as u64),
            next: h.sequence,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_invalid_notifications_before_enqueue() -> Result<()> {
        let mut n = Notice {
            source: "test.local".into(),
            id: 13,
            app_name: "本地测试".into(),
            title: String::new(),
            subtitle: String::new(),
            text: "Line one\n下一行".into(),
            time: "2026-07-10T12:08:09.123+08:00".parse()?,
        };
        let (source, data) = notice_content(n.clone())?;
        assert_eq!(source, n.source);
        assert_eq!(data.timestamp_ms, n.time.timestamp_millis() as u64);
        assert_eq!(data.text, n.text);
        n.text.push('\0');
        assert!(notice_content(n.clone()).is_err());
        n.text.clear();
        assert!(notice_content(n.clone()).is_err());
        n.title = "Hello".into();
        n.source = " ".into();
        assert!(notice_content(n.clone()).is_err());
        n.source = "test.local".into();
        n.time = "1969-12-31T23:59:59Z".parse()?;
        assert!(notice_content(n).is_err());
        Ok(())
    }

    #[test]
    fn observe_overrun_and_link_boundaries_without_inferring_delivery() -> Result<()> {
        let inbox = Inbox::default();
        let add = || inbox.lock().record(Service::Notification, 0, Reply::Empty);
        add();
        assert_eq!(inbox.cursor(), (0, 0));
        inbox.connected();
        for _ in 0..=CAPACITY {
            add();
        }
        let first = inbox.read(0)?;
        assert_eq!(first.lost, 1);
        assert_eq!(first.events.len(), CAPACITY);
        assert_eq!(first.events[0].sequence, 2);
        assert_eq!(first.events[0].link, 1);
        inbox.disconnected();
        add();
        assert!(inbox.read(first.next)?.events.is_empty());
        inbox.connected();
        inbox
            .lock()
            .record(Service::Weather, 0, Reply::ErrorCode(3));
        let second = inbox.read(first.next)?;
        assert_eq!(second.events.len(), 1);
        assert_eq!(second.events[0].link, 2);
        assert_eq!(second.events[0].reply, Reply::ErrorCode(3));
        assert_eq!(second.lost, 0);
        assert!(inbox.read(second.next + 1).is_err());
        Ok(())
    }
}
