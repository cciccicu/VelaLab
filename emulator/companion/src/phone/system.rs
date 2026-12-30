//! Selected system messages of the stock Xiaomi companion protocol.
//! Numeric codes from the device are retained, including unsupported values.
use super::Reply;
use anyhow::{Context, Result, bail, ensure};
use pb::xiaomi::protocol::{
    self,
    system::{Payload, SystemId as Command},
    system_setting, wear_packet,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Query {
    Battery,
    BasicStatus,
    Wear,
    Storage,
    Preferences,
    Quiet,
    AppLayout,
    Vibration,
    AppOrder,
    Sports,
    DndSync,
    Notifications,
}

fn packet(command: Command, payload: Option<Payload>) -> protocol::WearPacket {
    protocol::WearPacket {
        r#type: wear_packet::Type::System as i32,
        id: command as u32,
        payload: Some(wear_packet::Payload::System(protocol::System { payload })),
    }
}

impl Query {
    fn command(self) -> Command {
        match self {
            Self::Battery => Command::GetDeviceStatus,
            Self::BasicStatus => Command::GetBasicStatus,
            Self::Wear => Command::GetWearStatus,
            Self::Storage => Command::GetStorageInfo,
            Self::Preferences => Command::GetSystemSetting,
            Self::Quiet => Command::GetQuietMode,
            Self::AppLayout => Command::GetAppLayout,
            Self::AppOrder => Command::GetOrderedAppList,
            Self::Sports => Command::GetSportOption,
            Self::DndSync | Self::Notifications => Command::GetSystemSetting,
            Self::Vibration => Command::GetVibratorSetting,
        }
    }

    pub(super) fn packet(self) -> protocol::WearPacket {
        let payload = match self {
            // Some firmware treats this field as a selector, some as a
            // bit mask, some returns all preferences regardless of it.
            Self::Notifications | Self::DndSync | Self::Preferences => {
                Some(Payload::SystemSettingRequest(system_setting::Request {
                    items: match self {
                        Self::Notifications => 1,
                        Self::DndSync => 2,
                        _ => 15,
                    },
                }))
            }
            _ => None,
        };
        packet(self.command(), payload)
    }
}

// Only explicit, complete commands. A layout mask is a capability hint
// from the device and is never echoed as a request.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Layout {
    List,
    Grid,
    GridWithText,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Setting {
    AppLayout(Layout),
    SyncDnd(bool),
    Notifications {
        auto_screen: bool,
        only_lockscreen: bool,
        only_wear: Option<bool>,
    },
    // Transient signal from the phone, distinct from the watch's own
    // schedule or its consent to synchronize quiet mode.
    PhoneDnd(bool),
}

fn switch(value: bool) -> i32 {
    use protocol::OptionalSwitcher::{Off, On};
    if value { On as i32 } else { Off as i32 }
}

impl Setting {
    pub(super) fn packet(self) -> protocol::WearPacket {
        let mut preferences = protocol::SystemSetting::default();
        match self {
            Self::AppLayout(layout) => {
                use protocol::app_layout::Layout as Value;
                let layout = match layout {
                    Layout::List => Value::List,
                    Layout::Grid => Value::Grid,
                    Layout::GridWithText => Value::GridText,
                };
                return packet(
                    Command::SetAppLayout,
                    Some(Payload::AppLayout(protocol::AppLayout {
                        layout: layout as i32,
                        support_layouts: None,
                    })),
                );
            }
            Self::SyncDnd(sync_with_phone) => {
                preferences.dnd_mode = Some(system_setting::DndMode { sync_with_phone })
            }
            Self::Notifications {
                auto_screen,
                only_lockscreen,
                only_wear,
            } => {
                preferences.notificaton_setting = Some(system_setting::NotificationSetting {
                    auto_screen: switch(auto_screen),
                    only_lockscreen: switch(only_lockscreen),
                    only_wear: only_wear.map(switch),
                })
            }
            Self::PhoneDnd(on) => {
                use protocol::TimingMode::{AllDayOff, AllDayOn};
                let mode = if on { AllDayOn } else { AllDayOff };
                return packet(
                    Command::SetQuietMode,
                    Some(Payload::TimingSetting(protocol::TimingSetting {
                        timing_mode: mode as i32,
                        ..Default::default()
                    })),
                );
            }
        }
        packet(
            Command::SetSystemSetting,
            Some(Payload::SystemSetting(preferences)),
        )
    }
}

pub(super) fn observed(id: u32) -> bool {
    use Command::*;
    matches!(
        Command::try_from(id as i32),
        Ok(GetDeviceStatus
            | GetBasicStatus
            | GetWearStatus
            | GetStorageInfo
            | GetSystemSetting
            | GetQuietMode
            | GetAppLayout
            | GetOrderedAppList
            | GetSportOption
            | GetVibratorSetting
            | SetOrderedAppList
            | SetAppLayout
            | SetSystemSetting
            | SetQuietMode
            | ReportBasicStatus
            | ReportSystemSetting
            | ReportBatteryStatus)
    )
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct App {
    pub id: String,
    pub name: String,
    pub hidden: Option<bool>,
    pub persist: Option<bool>,
    pub can_more: Option<bool>,
    pub in_more: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Sport {
    pub kind: i32,
    pub show: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Vibration {
    pub kind: i32,
    pub id: u32,
    pub builtins: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Copy)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct HourMinute {
    pub hour: u32,
    pub minute: u32,
}

impl From<protocol::Time> for HourMinute {
    fn from(t: protocol::Time) -> Self {
        Self {
            hour: t.hour,
            minute: t.minuter,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Notification {
    pub auto_screen: i32,
    pub only_lockscreen: i32,
    pub only_wear: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub enum Reading {
    Battery {
        percent: u32,
        charging: Option<i32>,
    },
    Status {
        battery: Option<u32>,
        charging: bool,
        wearing: bool,
        sleeping: bool,
    },
    Changed {
        charging: Option<i32>,
        wearing: Option<i32>,
        sleeping: Option<i32>,
    },
    Wearing(i32),
    Storage {
        used: u64,
        total: u64,
    },
    Preferences {
        notification: Option<Notification>,
        sync_dnd: Option<bool>,
        wear_mode: Option<i32>,
        disconnect_alert: Option<bool>,
    },
    Timing {
        mode: i32,
        start: Option<HourMinute>,
        end: Option<HourMinute>,
        repeat_days: Option<u32>,
    },
    AppLayout {
        layout: i32,
        supported: Option<u32>,
    },
    Vibration(Vec<Vibration>),
    AppOrder(Vec<App>),
    Sports {
        items: Vec<Sport>,
        shortcut: Option<i32>,
    },
    ListTooLong {
        count: usize,
    },
}

fn battery(b: protocol::device_status::Battery) -> Reading {
    Reading::Battery {
        percent: b.capacity,
        charging: b.charge_status,
    }
}

pub(super) fn response(message: protocol::System) -> Reply {
    use Payload::*;
    const MAX_ITEMS: usize = 128;
    let Some(payload) = message.payload else {
        return Reply::Empty;
    };
    let reading = match payload {
        DeviceStatus(s) => battery(s.battery),
        BatteryStatus(s) => battery(s),
        PresentBasicStatus(s) => Reading::Status {
            battery: s.battery,
            charging: s.is_charging,
            wearing: s.is_wearing,
            sleeping: s.is_sleeping,
        },
        ReportBasicStatus(s) => Reading::Changed {
            charging: s.charging,
            wearing: s.wearing,
            sleeping: s.sleeping,
        },
        WearStatus(wearing) => Reading::Wearing(wearing),
        StorageInfo(s) => Reading::Storage {
            used: s.used,
            total: s.total,
        },
        SystemSetting(s) => Reading::Preferences {
            notification: s.notificaton_setting.map(|n| Notification {
                auto_screen: n.auto_screen,
                only_lockscreen: n.only_lockscreen,
                only_wear: n.only_wear,
            }),
            sync_dnd: s.dnd_mode.map(|m| m.sync_with_phone),
            wear_mode: s.wear_setting.map(|w| w.wear_mode),
            disconnect_alert: s.disconnect_reminder.map(|d| d.alert),
        },
        TimingSetting(t) => Reading::Timing {
            mode: t.timing_mode,
            start: t.start_time.map(Into::into),
            end: t.end_time.map(Into::into),
            repeat_days: t.repeat_days,
        },
        AppList(a)
            if a.list.len() > MAX_ITEMS
                || a.list
                    .iter()
                    .map(|i| i.id.len() + i.name.len())
                    .sum::<usize>()
                    > 8192 =>
        {
            Reading::ListTooLong {
                count: a.list.len(),
            }
        }
        AppList(a) => Reading::AppOrder(
            a.list
                .into_iter()
                .map(|i| App {
                    id: i.id,
                    name: i.name,
                    hidden: i.hidden,
                    persist: i.persist,
                    can_more: i.can_more,
                    in_more: i.in_more,
                })
                .collect(),
        ),
        SportOptionList(ws) if ws.list.len() > 256 => Reading::ListTooLong {
            count: ws.list.len(),
        },
        SportOptionList(ws) => Reading::Sports {
            items: ws
                .list
                .into_iter()
                .map(|w| Sport {
                    kind: w.sport_type,
                    show: w.show,
                })
                .collect(),
            shortcut: ws.shortcut_sport_type,
        },
        AppLayout(a) => Reading::AppLayout {
            layout: a.layout,
            supported: a.support_layouts,
        },
        VibratorSetting(v) if v.items.len() > MAX_ITEMS => Reading::ListTooLong {
            count: v.items.len(),
        },
        VibratorSetting(v) => Reading::Vibration(
            v.items
                .into_iter()
                .map(|i| Vibration {
                    kind: i.r#type,
                    id: i.id,
                    builtins: i.supported_builtin_ids,
                })
                .collect(),
        ),
        _ => return Reply::Data,
    };
    Reply::System(reading)
}

/// Reorder a complete, recently received list. Indices refer to the
/// unfiltered list including hidden entries, starting at zero.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReorderApps {
    pub snapshot: u64,
    pub indices: Vec<usize>,
}

impl ReorderApps {
    fn permute<'a, T>(&self, input: &'a [T]) -> Result<Vec<&'a T>> {
        ensure!(
            !input.is_empty() && self.indices.len() == input.len(),
            "排序必须包含原列表的全部项目"
        );
        let mut seen = vec![false; input.len()];
        let mut output = Vec::with_capacity(input.len());
        for &i in &self.indices {
            ensure!(i < input.len() && !seen[i], "排序索引 {i} 越界或重复");
            seen[i] = true;
            output.push(&input[i]);
        }
        Ok(output)
    }

    fn encode(&self, reading: &Reading) -> Result<protocol::WearPacket> {
        let Reading::AppOrder(apps) = reading else {
            bail!("未获得完整的应用列表")
        };
        let mut list = Vec::with_capacity(apps.len());
        for (target, item) in self.permute(apps)?.into_iter().enumerate() {
            if self.indices[target] != target {
                ensure!(
                    item.persist != Some(true) && item.hidden != Some(true),
                    "不能移动固定或隐藏的应用"
                );
                ensure!(
                    item.in_more == apps[target].in_more,
                    "不能跨越更多应用分组排序"
                );
            }
            list.push(protocol::App {
                id: item.id.clone(),
                name: item.name.clone(),
                hidden: item.hidden,
                persist: item.persist,
                can_more: item.can_more,
                in_more: item.in_more,
            });
        }
        Ok(packet(
            Command::SetOrderedAppList,
            Some(Payload::AppList(protocol::app::List { list })),
        ))
    }
    pub(super) fn packet(&self, inbox: &super::Inbox) -> Result<protocol::WearPacket> {
        let query = Command::GetOrderedAppList;
        let mut h = inbox.lock();
        let latest = h.events.iter().rev().find(|e| {
            e.service == super::Service::System && e.command == query as u32 && e.link == h.link
        });
        let event = latest
            .filter(|e| h.connected && e.sequence == self.snapshot && e.sequence > h.consumed_order)
            .context("列表已过期，请在当前连接重新查询")?;
        let Reply::System(reading) = &event.reply else {
            bail!("需要原厂返回的完整列表")
        };
        let result = self.encode(reading)?;
        // Require a new read even if the subsequent send fails or times out.
        h.consumed_order = self.snapshot;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phone::{Inbox, Service};

    fn system(packet: protocol::WearPacket) -> Payload {
        assert!(observed(packet.id));
        let Some(wear_packet::Payload::System(s)) = packet.payload else {
            panic!("expected System")
        };
        s.payload.unwrap()
    }

    #[test]
    fn selectors_and_partial_preferences() {
        for (query, bits) in [
            (Query::Notifications, 1),
            (Query::DndSync, 2),
            (Query::Preferences, 15),
        ] {
            let Payload::SystemSettingRequest(r) = system(query.packet()) else {
                panic!()
            };
            assert_eq!(r.items, bits);
        }
        let payload = system(
            Setting::Notifications {
                auto_screen: true,
                only_lockscreen: false,
                only_wear: None,
            }
            .packet(),
        );
        assert_eq!(
            response(protocol::System {
                payload: Some(payload)
            }),
            Reply::System(Reading::Preferences {
                notification: Some(Notification {
                    auto_screen: 1,
                    only_lockscreen: 2,
                    only_wear: None
                }),
                sync_dnd: None,
                wear_mode: None,
                disconnect_alert: None
            })
        );
        let Payload::SystemSetting(p) = system(Setting::SyncDnd(false).packet()) else {
            panic!()
        };
        assert!(!p.dnd_mode.unwrap().sync_with_phone);
        assert!(p.notificaton_setting.is_none());
        assert!(!observed(Command::GetDeviceInfo as u32));
    }

    fn app(name: &str) -> App {
        App {
            id: format!("org.example.{name}"),
            name: name.to_owned(),
            hidden: Some(false),
            persist: None,
            can_more: Some(true),
            in_more: Some(false),
        }
    }
    #[test]
    fn full_order_preserves_entries_and_partitions() {
        let a = app("A");
        let b = app("B");
        let mut c = app("C");
        let mut reorder = ReorderApps {
            snapshot: 1,
            indices: vec![1, 0, 2],
        };
        let reading = |c: App| Reading::AppOrder(vec![a.clone(), b.clone(), c]);
        let Payload::AppList(r) = system(reorder.encode(&reading(c.clone())).unwrap()) else {
            panic!()
        };
        assert_eq!(r.list[0].id, b.id);
        assert_eq!(r.list[1].can_more, a.can_more);
        for indices in [vec![], vec![0, 1], vec![1, 1, 2], vec![3, 2, 0]] {
            reorder.indices = indices;
            assert!(reorder.encode(&reading(c.clone())).is_err());
        }
        reorder.indices = vec![0, 2, 1];
        c.persist = Some(true);
        assert!(reorder.encode(&reading(c.clone())).is_err());
        c.persist = None;
        c.hidden = Some(true);
        assert!(reorder.encode(&reading(c.clone())).is_err());
        c.hidden = Some(false);
        c.in_more = Some(true);
        assert!(reorder.encode(&reading(c)).is_err());
    }

    #[test]
    fn order_requires_fresh_snapshot_on_this_connection() {
        let inbox = Inbox::default();
        inbox.connected();
        let send = || {
            inbox.lock().record(
                Service::System,
                Command::GetOrderedAppList as u32,
                Reply::System(Reading::AppOrder(vec![app("A"), app("B")])),
            )
        };
        let mut reorder = ReorderApps {
            snapshot: 1,
            indices: vec![1, 0],
        };
        send();
        send();
        assert!(reorder.packet(&inbox).is_err());
        reorder.snapshot = 2;
        let Payload::AppList(s) = system(reorder.packet(&inbox).unwrap()) else {
            panic!()
        };
        assert_eq!(s.list[0].name, "B");
        assert!(reorder.packet(&inbox).is_err());
        send();
        reorder.snapshot = 3;
        inbox.disconnected();
        inbox.connected();
        assert!(reorder.packet(&inbox).is_err());
    }
}
