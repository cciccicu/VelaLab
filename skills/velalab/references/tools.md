# 模拟器 MCP 速查

工具名用当前服务公布的名字。下表中的动作传 `action`。无动作的查询直接传对应参数。真机固件的设备工具都传 `instance`，官方镜像单独按 `name` 选择。表中列出常用参数，嵌套字段查看当前工具的 `inputSchema`，尤其是 `oneOf` 所选动作及 `$defs`。客户端将工具包装成函数时不再额外嵌套 `arguments`。

| 工具 | 何时调用 | 动作或重点参数 |
|---|---|---|
| `emulator_models` | 查机型、变体和能力 | `model`、`details`、`include_hardware` |
| `emulator_firmware` | 管理本地固件缓存 | `list / remove`，移除按 model 和 version |
| `emulator_instances` | 查或建原厂实例 | `list / create / clone / reset / delete`，有存档的实例不要用重置代替开机 |
| `emulator_config` | 关机配置 | 直接传 `display_name / debug_service / development_setup`，只给要改的字段 |
| `device_lifecycle` | 控制运行 | `start / pause / resume / stop / restart` |
| `device_status` | 诊断、屏幕和资源 | `include` 可选 tasks、registers、debug_connection、hour_cycle，`storage` 为挂载路径 |
| `device_logs` | 读取固件或宿主日志 | `source / lines / contains / tag / cursor / errors_only / details` |
| `device_enable_app_events` | 请求本次启动的页面事件 | 仅传实例，检查 `requested` |
| `device_widget_tree` | 查找、等待当前元素 | `text / at / after / timeout_ms / offset / limit / details` |
| `device_screenshot` | 检查实际像素 | `raw` 可选，返回图像块 |
| `device_interact` | 输入序列 | `actions[].type` 取 wake、screen_off、keep_awake、tap、swipe、button、crown、delay |
| `device_set_time` | 发送本地时刻 | `time / hour_cycle` |
| `device_settings` | 查看可写项或改设备设置 | `list / get / set` |
| `device_hardware` | 信号与外设 | `get / set / peripherals / display / haptic / optical / optical_signal / optical_enqueue / optical_clear` |
| `device_audio` | 麦克风和播放捕获 | `status / feed / clear / capture / export` |
| `device_files` | 文件及离线分区 | `list / stat / upload / download / mkdir / move / remove` |
| `device_shell` | NSH 命令与能力 | 可选 `command` |
| `device_companion` | 虚拟手机、系统状态、通知和天气 | `builtin / disconnect / astrobox / request / events / notify / withdraw / configure / reorder_apps / send_weather / weather_locations / add_weather_location / remove_weather_location / weather_config / set_weather_config` |
| `device_interconnect` | 快应用双向消息 | `messages / send / set_peer`，按包名 |
| `device_quickapp` | RPK 和应用数据 | `list / install / launch / restart / stop / uninstall / data_info / export_data / import_data / clear_data` |
| `device_watchface` | 表盘 | `list / install / select / uninstall`，完整 ID 是字符串 |
| `device_canopus` | 原生模块 | `development / status / install / enable / disable / activate / switch_generation / cancel_pending / uninstall`，开发动作放入 request |
| `official_emulator` | 官方模拟器（不建议使用，通用镜像与真机固件有差异） | `presets / list / create / delete / start / status / stop / kill / pause / resume / screenshot / logs / shell / tap / swipe / press / install / launch / stop_app / inspect / tree / heap / detach` |

回到[工程](projects.md)、[原厂设备](devices.md)、[外设与伴侣](peripherals.md)或[官方镜像](official.md)查看最短例子。跨客户端传递时保留 JSON 的数值、布尔值和对象类型。游标不要改成自己拼接的字符串。
