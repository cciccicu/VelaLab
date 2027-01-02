# 按原厂固件查找系统设置

[读写语义与实测](SYSTEM_SETTINGS.md) · [首启与配对](DEVELOPMENT_SETUP.md) · [伴侣配置](COMPANION_DEBUG.md) · [Rust 接口](RUST.md#设备系统设置)

## 如何查表

每个板号只涵盖下列版本。相同 AP 在多个预设共用一份适配，不能把预设数当作独立的实测次数。可以在仓库根目录运行 `cargo test --locked -p velalab-emulator --lib firmware_settings_catalog -- --ignored --nocapture`，获得逐预设的制表符分隔记录。没有列出的机型、固件或键均不推断支持。

| 板号 | 原厂 AP 版本 |
|---|---|
| n67gl | 2.1.59 |
| n62w | 2.6.0 |
| o62m | 3.1.115 |
| n67 | 3.1.190 |
| n66、n66nfc | 3.1.32、3.1.35 |
| o66、o66nfc | 3.1.33 |
| o63 | 3.100.032 |
| p65 | 3.100.043 |
| o65 | 3.100.105 |
| p67 | 3.101.043 |
| o65m | 3.110.029、3.110.075、3.110.078 |
| n62s | 3.111.032 |
| p65gl | 3.200.085 |
| o62 | 3.201.79 |
| o62lte | 3.202.79 |
| q66、q66nfc | 4.100.179、4.100.211 |
| q63 | 4.101.020 |
| p62 | 4.103.055 |
| p62lte | 4.113.071 |
| n62lte | 4.7.0 |
| n62 | 4.8.0 |
| n62car | 5.3.0 |
| n62cg | 5.4.0 |
| o62gl | 5.4.2 |
| r66、r66nfc、r66tc | 5.100.002、5.100.005、5.100.007、5.100.013 |

## 已接入原厂设置路径

下表显示 [Guest Tools 的编译期能力](../emulator/src/guest/controls/catalog.rs)。`读写` 表示内部已核对固件入口并开放受限写入，`只读` 表示只读到属性或运行缓存。何时能观察到持久化、硬件或界面变化，分别见[实测记录](SYSTEM_SETTINGS.md)。同一开关在另一机型上可能使用不同的存储类型或需要通知。属性列省略共同的 `persist.` 前缀，供追踪已发布值使用。

- 布尔输入取 0 或 1，属性发布为 `false` 或 `true`。标为 0、1 的值按数字发布。
- 表内的秒数方便对照设置页。调用时单位为毫秒，自动息屏的自动档用 0。`ReturnHome` 使用独立的计时器。带 `back_dial_id` 的固件使用档位，服务负责转换。
- 时段由两个不同的本地分钟数构成，各为 0–1439，可跨午夜。修改时间与改模式分开操作。时制、系统语言、时区和伴侣应用排序使用另外的原厂通路。

| 键 | 取值 | 权限 | 属性 | 板号 |
|---|---|---|---|---|
| `AlwaysOn` | 0、1、2 | 读写 | `screen.aod_mode` | 全部 |
| `AlwaysOnHours` | 时段 | 只读 | `screen.aod_duration` | n62、n62car、n62cg、n62lte、n62s、n66、n66nfc、n67、n67gl、o62、o62lte、o62m、o63、o65、o66、o66nfc、p62、p62lte |
| `AlwaysOnHours` | 时段 | 读写 | `screen.aod_duration` | n62w、o62gl、o65m、p65、p65gl、p67、q63、q66、q66nfc、r66、r66nfc、r66tc |
| `AutoBrightness` | 0、1 | 读写 | `screen.auto_brightness` | 全部 |
| `Brightness` | 31–255 | 读写 | `screen.brightness_value` | 全部 |
| `ControlLabels` | 布尔 | 读写 | `ctrl_center_show_text` | p62、p62lte、q63 |
| `CrownSide` | 布尔 | 读写 | `crown.switch` | p62、p62lte |
| `ScreenTimeout` | 4.8、10、20、30、60 秒 | 读写 | `screen.dimmer_timeout` | o65、o65m、p65、p65gl |
| `ScreenTimeout` | 5、10、20、30 秒 | 读写 | `screen.dimmer_timeout` | n62、n62car、n62cg、n62lte、n62s、n62w、n66、n66nfc、n67、n67gl、o62、o62gl、o62lte、o62m、o63、o66、o66nfc、p67 |
| `ScreenTimeout` | 自动或 5、10、20、30 秒 | 读写 | `screen.dimmer_timeout` | p62、p62lte、q63、q66、q66nfc、r66、r66nfc、r66tc |
| `DoubleTap` | 0、1 | 读写 | `screen.touch_double_click` | 全部 |
| `GnssMode` | 0、1、2 | 读写 | `gnss_mode` | n62、n62car、n62cg、n62lte、n62s、o62、o62gl、o62lte、o62m、o63、p62、p62lte、p67、q63 |
| `ManualDnd` | 0、1 | 读写 | `dnd_rule.manual.active` | n62s、n66、n66nfc、o62、o62lte、o62m、o63、o65、o65m@3.110.075、o65m@3.110.078、o66、o66nfc、p62、p62lte、p65、p67、q63、q66、q66nfc、r66、r66nfc、r66tc |
| `NotifyCenter` | 布尔 | 读写 | `focus_notify` | r66、r66nfc、r66tc |
| `NotifyCenter` | 布尔 | 读写 | `notify_center_state` | q66、q66nfc |
| `NotifyHangWrist` | 布尔 | 读写 | `hang_wrist_notify_status` | q63 |
| `NotifyLockedPhone` | 布尔 | 读写 | `notifications_only_lock` | n62、n62car、n62cg、n62lte、n62s、n66、n66nfc、n67、n67gl、o62、o62lte、o63、o65、o65m@3.110.078、o66、o66nfc、p65、p65gl、q63 |
| `NotifyOnlyWorn` | 布尔 | 读写 | `notifications_only_on_wrist` | n67、n67gl、o65、o65m@3.110.078、p65、p65gl |
| `NotifyRaiseWrist` | 布尔 | 读写 | `wrist_tilt_notify_switch` | n67 |
| `NotifyScreen` | 布尔 | 读写 | `notifications_auto_screen` | n62、n62car、n62cg、n62lte、n62s、n66、n66nfc、n67、n67gl、o62、o62lte、o63、o65、o65m@3.110.078、o66、o66nfc、p65、p65gl、q63 |
| `NotifyWristDrop` | 布尔 | 读写 | `notifications_wrist_drop` | n66、n66nfc、o62、o62lte、o66、o66nfc |
| `OffBody` | 0、1 | 读写 | `reminder_manager.offbody_mode` | n62、n62car、n62cg、n62lte、n62s、n62w、n66、n66nfc、o62、o62gl、o62lte、o63、o66、o66nfc、q63 |
| `Palm` | 0、1 | 读写 | `screen.touch_palm` | 全部 |
| `QuickGesture` | 布尔 | 只读 | `switch_guestre_state` | o66、o66nfc、q66、q66nfc、r66、r66nfc、r66tc |
| `QuickGesture` | 布尔 | 读写 | `switch_guestre_state` | 除 o66、o66nfc、q66、q66nfc、r66、r66nfc、r66tc 外 |
| `QuietAllDay` | 布尔 | 只读 | `quiet_mode.all_day_on` | n62、n62car、n62cg、n62lte、n62w、n67、n67gl、o62gl、o65m@3.110.029、p65gl |
| `QuietEnabled` | 布尔 | 读写 | `quiet_mode.on` | n62、n62car、n62cg、n62lte、n62w、n67、n67gl、o62gl、o65m@3.110.029、p65gl |
| `QuietHours` | 时段 | 只读 | `quiet_mode.begin_end_time` | n62w、o62gl、o65m@3.110.029、p65gl |
| `QuietHours` | 时段 | 读写 | `quiet_mode.begin_end_time` | n62、n62car、n62cg、n62lte、n67、n67gl |
| `RedDot` | 布尔 | 读写 | `red_dot.switch` | p62、p62lte、q66、q66nfc、r66、r66nfc、r66tc |
| `ReturnHome` | 10、120、600 秒 | 只读 | `screen.back_home_time` | q66、q66nfc、r66、r66nfc、r66tc |
| `ReturnHome` | 10、120、600 秒 | 读写 | `back_dial_id` | p67、q63 |
| `ReturnHome` | 10、120、600 秒 | 读写 | `screen.back_home_time` | p62、p62lte |
| `Screenshot` | 0、1 | 读写 | `preferrence_screenshot` | p65、p65gl |
| `Screenshot` | 布尔 | 读写 | `screenshot.switch` | q63 |
| `SingleTap` | 0、1 | 只读 | `screen.touch_single_click` | p62、p62lte、q63、q66、q66nfc、r66、r66nfc、r66tc |
| `SlideUp` | 0、1 | 读写 | `screen.touch_slide_up` | n66、n66nfc、n67、n67gl、o66、o66nfc、p62、p62lte、p67、q66、q66nfc、r66、r66nfc、r66tc |
| `Sunlight` | 布尔 | 读写 | `brightness_sunshine_state` | n62s、o62、o62gl、o62lte、o62m、o63、q66、q66nfc、r66、r66nfc、r66tc |
| `Sunlight` | 布尔 | 读写 | `sunshine_mode` | p65、p65gl |
| `SyncDnd` | 布尔 | 读写 | `is_sync_dnd` | n67gl、o65、o65m@3.110.078、p65、p65gl |
| `VibrateBack` | 布尔 | 读写 | `vibrate_back_state` | q66、q66nfc、r66、r66nfc、r66tc |
| `VibrateLauncher` | 布尔 | 读写 | `vibrate_launcher_state` | q66、q66nfc、r66、r66nfc、r66tc |
| `VibrationDisabled` | 布尔 | 读写 | `vibration_disable` | n62、n62car、n62cg、n62lte、n62s、n62w、n66、n66nfc、o62、o62gl、o62lte、o63、o65m@3.110.078、o66、o66nfc、p65、p65gl |
| `VibrationMode` | 0、1 | 读写 | `vibration.mode` | n62、n62car、n62cg、n62lte、n62s、n62w、n66、n66nfc、o62、o62gl、o62lte、o63、o65、o65m@3.110.078、p65、p65gl |
| `VibrationMode` | 0、1、2 | 读写 | `vibration.mode` | n67、n67gl、o66、o66nfc |
| `WatchfaceEdit` | 0、1 | 只读 | `watchface_edit_enable` | n67gl |
| `WatchfaceEdit` | 布尔 | 读写 | `watchface_edit_enable` | 除 n67gl 外 |
| `WristHours` | 时段 | 只读 | `screen.wrist_tilt_duration` | n62、n62car、n62cg、n62lte、n62s、n66、n66nfc、n67、n67gl、o65、o66、o66nfc |
| `WristHours` | 时段 | 读写 | `screen.wrist_tilt_duration` | n62w、o62、o62gl、o62lte、o62m、o63、o65m、p62、p62lte、p65、p65gl、p67、q63、q66、q66nfc、r66、r66nfc、r66tc |
| `WristSide` | 布尔 | 读写 | `wrist.switch` | p62、p62lte |
| `WristTilt` | 0、1、2 | 读写 | `car_cover_screen_off` | p65、p65gl |
| `WristTilt` | 0、1、2 | 读写 | `screen.wrist_tilt_mode` | 除 p65、p65gl 外 |

## 只有静态线索的候选项

从已接入 AP 的完整属性名筛选，并按可能的用途归类。只证明固件含有该字面量。部分名称可能指运行状态、首次提示、历史策略或未启用的功能，取值、可否修改、设置页含义及需要发送的事件均待确认。即使同名设置已在其他板型接入，也不能套用另一份 AP 的写法。这里不枚举账号、配对凭据或受保护数据。动态构造的属性、应用私有文件、数据库和只在其他核出现的设置可能没有列出。

### 显示、手势与佩戴

| 属性名，省略 `persist.` | 见于下列 AP |
|---|---|
| `screen.touch_attr` | 全部 |
| `screen.wrist_tilt_enable` | p62、p62lte、q63、q66、q66nfc |
| `screen.aod_attr` | 全部 |
| `screen.wrist_tilt_attr` | 全部 |
| `display_always_state` | p62、p62lte、q63 |
| `onbody_always_on` | n66、n66nfc、n67、n67gl、o66、o66nfc |
| `aodmode.setting` | p62、p62lte、p67、q63、q66、q66nfc |
| `wrist.switch` | p67、q63、q66、q66nfc |
| `wrist_switch_state` | n66、n66nfc、o66、o66nfc、p62、p62lte、q66、q66nfc |
| `crown.switch` | p67、q63、q66、q66nfc |
| `preferrence_crown` | p65、p65gl |
| `preferrence_wrist` | p65、p65gl |
| `ctrl_fusion_center_status` | q63 |
| `fusion_center_state` | 除 n62w、n66、n66nfc、n67、n67gl 外 |
| `touchguard_mode` | n66、n66nfc、o66、o66nfc、q66、q66nfc |
| `fusion_gesture_state` | o62、o62gl、o62lte、o62m、p62、p62lte、q63、q66、q66nfc |
| `waiting_time_after_screen_off` | p65、p65gl |
| `type_roll_wrist` | 全部 |
| `type_shake_wrist` | 全部 |
| `brightness_sunshine_state` | n66、n66nfc、o66、o66nfc、p62、p62lte、p67、q63 |

### 通知、声音与触感

| 属性名，省略 `persist.` | 见于下列 AP |
|---|---|
| `vibrate_switch_state` | o66、o66nfc、p62、p62lte、q66、q66nfc |
| `notify_center_state` | n62s、n66、n66nfc、o62、o62lte、o62m、o66、o66nfc |
| `wrist_lowered_notify_status` | n62s、o63、o65、o65m@3.110.075、o65m@3.110.078 |
| `app_notify_reminder_model` | p67 |
| `settings_vibration` | o65、o65m@3.110.075、o65m@3.110.078、p65、p65gl |
| `alarmspk_state` | n66、n66nfc、n67、o65、o65m、o66、o66nfc、p65、p65gl、p67、q66、q66nfc |
| `media.MediaVolume` | q63 |
| `media.MuteMode` | p65、p65gl |
| `media.source` | o65、o65m、p65、p65gl |
| `watch_media_volume_value` | o65、o65m |
| `voice.recognition.mute` | p62、p62lte |
| `vibration.disabled` | p62、p62lte |
| `vibrator_mode` | o62m、o65m |
| `focus_notify` | n67、p62、p62lte、p67、q63 |
| `walkie_click_setting` | n62、n62car、n62cg、n62lte、n62s、o62、o62lte、o62m、o63、p62、p62lte |
| `walkie_vibration_setting` | n62、n62car、n62cg、n62lte、n62s、o62、o62lte、o62m、o63、p62、p62lte |

### 勿扰与睡眠

| 属性名，省略 `persist.` | 见于下列 AP |
|---|---|
| `smart_disturb` | n67、n67gl、o65、o65m、p65、p65gl |
| `disturb_mode` | n62s |
| `disturb_once` | n62、n62car、n62cg、n62lte、n62s、o62gl |
| `disturb_smart_in_enable` | p65、p65gl |
| `disturb_switch_state` | n62、n62car、n62cg、n62lte、n62s、n62w、n66、n66nfc、o62、o62gl、o62lte、o62m、o63、p62、p62lte、p67、q63 |
| `disturb_time_on_begin` | n62、n62car、n62cg、n62lte、n62s、n62w、n66、n66nfc、o62、o62gl、o62lte、o62m、o63、p62、p62lte、p67、q63 |
| `disturb_time_on_end` | n62、n62car、n62cg、n62lte、n62s、n62w、n66、n66nfc、o62、o62gl、o62lte、o62m、o63、p62、p62lte、p67、q63 |
| `disturb_repeate_rule` | n66、n66nfc |
| `dnd_manager_regular_repeat_rule` | o66、o66nfc |
| `dnd_manager_user_time_start` | o66、o66nfc |
| `dnd_manager_user_time_stop` | o66、o66nfc |
| `sleep_mode.begin_end_time` | n62、n62car、n62cg、n62lte、n62w、n67、n67gl、o62gl、o65m@3.110.029、p65gl |
| `sleep_mode.on` | n62、n62car、n62cg、n62lte、n62w、n67、n67gl、o62gl、o65m@3.110.029、p65gl |
| `sleep_nodistrub_state` | n66、n66nfc、q66、q66nfc |
| `sleep_reduce_screen` | p62、p62lte、p65 |
| `sleep_reminder_sleep_on_off` | n62s、o62、o62lte、o62m、o63、p62、p62lte、p67、q66、q66nfc |
| `switch_sleep_state` | n62、n62car、n62cg、n62lte、n62s、o62、o62gl、o62lte、o62m、o65、o65m@3.110.075、o65m@3.110.078、p62、p62lte、p67、q63 |
| `switch_sleep_disturb_state` | o63 |
| `switch_sleep_screen_state` | n62s、o62、o62lte、o62m、o63、o65、o65m@3.110.075、o65m@3.110.078 |

### 运动、定位与健康

| 属性名，省略 `persist.` | 见于下列 AP |
|---|---|
| `barometer_warning` | n62s |
| `sea_level_pressure` | 除 q66、q66nfc 外 |
| `ags_sea_level_pressure` | o62m、p62、p62lte、p67、q66、q66nfc |
| `temperature.unit` | n62s、o63、q63 |
| `sport_display_on` | p62、p62lte、p65、p65gl |
| `sport_is_screen_keep_on` | n62s、o62、o62gl、o62lte、o62m、o63、p62、p62lte、p67、q66、q66nfc |
| `sport_play_notice` | p62、p62lte、p67 |
| `sport_record_mode` | p62、p62lte、q63 |
| `sport_reminder` | n67、n67gl、o65、o65m、p62、p62lte、p65、p65gl |
| `motion_end_reminder` | n66、n66nfc、o66、o66nfc、p62、p62lte、p67、q63、q66、q66nfc |
| `gnss_sport_prepare_remind` | p62、p62lte |
| `hr_all_monitor` | o62、o62lte、o62m、o63、p62、p62lte |
| `vitality_seven_switch_state` | 除 q63 外 |
| `vitality_today_switch_state` | 除 q63 外 |

### 电源、通信与助手

| 属性名，省略 `persist.` | 见于下列 AP |
|---|---|
| `long_endurance_mode` | n67、n67gl、o65、o65m、p65、p65gl、p67 |
| `airplane_mode_enabled` | n62car、n62cg、n62lte、n62s、o62lte、o62m、o65m、p62lte |
| `communication_mode` | n62car、n62cg、n62lte、n62s、o62lte、o62m、o65m、p62、p62lte |
| `call_mode` | n62car、n62cg、n62lte、n62s、o62lte、o62m、o65m、p62lte |
| `smart_assistant.main_switch` | p62、p62lte、q63 |
| `smart_assistant.home_reminder_sw` | p62、p62lte、q63 |
| `xiaoai.switch` | p62、p62lte、p67、q63、q66、q66nfc |
