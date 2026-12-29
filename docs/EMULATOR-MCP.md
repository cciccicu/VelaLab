# VelaLab 模拟器 MCP

模拟器 MCP 与本机的 [VelaLab CLI](CLI.md) 共用实例。AI 可用 **19 个工具**管理实例、操作一台设备和验证结果。工程构建和工具链管理使用 CLI。

通过 stdio 启动 `libexec/velalab-emulator-mcp`，Windows 上使用 `velalab-emulator-mcp.exe`。也可运行 `velalab-emulator-mcp --http 17867`，连接 `http://127.0.0.1:17867/mcp`。两种方式的 `serverInfo.name` 均为 `velalab-emulator-mcp`，工具及参数相同。接入方法见[接入 AI](../README.md#接入-ai)。

除查机型和列实例外，每次调用传一个实例名 `instance`。同一资源有多个操作时用 `action` 选择，只传该动作需要的参数。下面每行都是一条独立的 `tools/call` 请求的 `params`。

## 在模拟器上验证快应用

先查本地实例。如果已有合适的设备，就沿用它的 `instance`。需要新建时先查机型，取 `model` 作为创建参数。以小米手环 9 Pro 为例。

```jsonl
{"name":"emulator_instances","arguments":{"action":"list"}}
{"name":"emulator_models","arguments":{"query":"手环 9 Pro"}}
{"name":"emulator_instances","arguments":{"action":"create","model":"n67","instance":"lab9"}}
{"name":"device_lifecycle","arguments":{"instance":"lab9","action":"start"}}
{"name":"device_status","arguments":{"instance":"lab9"}}
```

首次配对可能需要手动确认。用 `device_screenshot` 查看按钮位置，再用 `device_interact` 点击，检查 `device_status` 中的 `bluetooth`。需要开发初始化时，在新实例启动前先[保存配置](#实例与配置)。

已有 RPK 时可直接安装。使用模板工程时先运行 `velalab build C:/work/demo`，把实际输出路径传给 `install`。检查安装回执后，用回执的 `package` 或 `list` 查到的包名启动应用。

```jsonl
{"name":"device_quickapp","arguments":{"instance":"lab9","action":"install","path":"C:/work/demo/dist/com.example.demo.debug.1.0.rpk"}}
{"name":"device_quickapp","arguments":{"instance":"lab9","action":"launch","package":"com.example.demo"}}
{"name":"device_widget_tree","arguments":{"instance":"lab9","text":"Hello Vela","timeout_ms":5000}}
{"name":"device_screenshot","arguments":{"instance":"lab9"}}
```

`launch` 的 `queued:true` 表示启动请求已入队。用控件树等待模板首页文字出现，或查看实际截图。

## 实例与配置

| 工具 | 参数与效果 |
|---|---|
| `emulator_models` | 可选 `query`。`models` 包含机型代号 `model`、显示名称 `model_name`、默认与可选固件、屏幕、按键、表冠、模拟硬件 `hardware` 和表盘目标 `watchface_target` |
| `emulator_instances` | `list` 可按 `query` 查找，返回 `instances`，无法读取的实例列在 `issues`。`create` 传 `instance` 和 `model`，可指定 `version`、本地原厂全量固件 `ota`、初始 `config`，创建后保持关机。`delete` 永久删除已停机实例及全部存档 |
| `emulator_config` | 关机时直接传需要更改的 `debug_service`、`development_setup`，未传项保持原值，返回保存后的 `config` |

`query` 忽略空白和英文大小写。完整机型代号或表盘目标精确匹配，机型名称按子串查找。实例列表也按实例名查找，无法读取的实例只按名称筛选。`screen` 是像素宽高，`shape` 为 `pill`、`rounded_rect` 或 `round`，`corner_radius` 是以像素为单位的[圆角半径](DEVICES.md#屏幕形状与遮罩)。

下面的例子在创建时授权首次虚拟配对确认、初始语言和新手引导设置，并启用[设备调试服务](GUEST_TOOLS.md)。已配对设备保留用户选择的语言。等待式开发启动的 `preferences` 记录固件实际保存的语言、时区和引导状态。

```jsonl
{"name":"emulator_instances","arguments":{"action":"create","instance":"tools9","model":"n66","version":"3.1.32","config":{"debug_service":"enabled","development_setup":{"language":"zh_CN"}}}}
{"name":"device_lifecycle","arguments":{"instance":"tools9","action":"start","debug":true}}
```

`debug_service` 为 `enabled` 时启用调试服务，`disabled` 停用并保留设置，`removed` 移除服务并清除其配置。单独设置 `development_setup` 不会自动启用服务，显式传 `null` 取消授权。下面仅取消开发初始化，保留调试服务。

```jsonl
{"name":"device_lifecycle","arguments":{"instance":"tools9","action":"stop"}}
{"name":"emulator_config","arguments":{"instance":"tools9","development_setup":null}}
```

## 启动、状态和日志

| 工具 | 参数与效果 |
|---|---|
| `device_lifecycle` | `start`、`restart` 默认等待固件就绪，自动连接并校时一次。`wait:false` 提前返回。仅等待时可选正数 `timeout_seconds`，超时后后台继续启动。`debug:true` 仅本次开放本机调试端口。`stop`、`restart` 可选 `force:true` 处理失联实例 |
| `device_status` | 只传实例名即可查看运行、屏幕、蓝牙、校时、配置、进程资源、设备诊断和故障摘要。`include` 数组可选 `tasks`、`registers`、`debug_connection`。`storage` 另查一个挂载点，如 `/data` |
| `device_logs` | 默认取串口、模拟器和蓝牙日志。`source` 可选 `quickapp`（Console、JS 异常及栈）、`navigation`（页面和路由事件）、`system`（系统日志）。`lines` 默认 40，范围 1 至 500。指定分类后可选 `errors_only:true` 或用 `cursor` 续读 |
| `device_enable_app_events` | 显式请求本次开机的系统 INFO 日志，需授权开发初始化。每次开机首次请求生效，部分固件会覆盖 DEBUG。`requested:false` 表示该固件未配置日志级别控制 |

`running` 表示 QEMU 进程仍在运行。`screen_state` 为 `off`（熄灭）、`always_on`（息屏表盘）、`awake`（已唤醒）或 `null`（未取得状态）。`boot.state` 为 `starting`、`ready` 或 `failed`，失败原因见 `boot.error`。同名重建会更换 `instance_id`，重新启动会更换 `session`。同一次运行中固件每次复位，`boot_generation` 加 1，旧的 `time_sent` 随之清空。`clock_error` 单独记录开机校时错误。

`config` 表示保存的设置，`debug` 表示本次启动是否开放了调试端口。`resources` 包含宿主进程占用、累计 CPU 毫秒数。`diagnostics` 包含设备内核、内存、语言等，需调试服务可用。`faults` 给出复位和固件异常记录，请求 `registers` 后还会尝试读取当前 CPU。当前寄存器与异常发生时的寄存器分开记录。

```jsonl
{"name":"device_status","arguments":{"instance":"lab9","include":["tasks","registers","debug_connection"],"storage":"/data"}}
{"name":"device_logs","arguments":{"instance":"lab9","source":"quickapp","lines":80}}
```

分类日志的 `entries` 按日志写入顺序排列。`time` 为固件时间，`task` 为任务号，`level` 和 `tag` 在固件未提供时为空。多行异常栈保存在同一条 `message` 中。`live:true` 时传回相同 `source` 与上次的 `cursor` 可继续读取。`gap` 表示重启、轮转等造成记录缺口，`truncated` 表示本批记录有截断。`live:false` 表示来自已保存的日志，落盘可能有延迟。读取失败时查看错误。

## 观察与操作

| 工具 | 参数与效果 |
|---|---|
| `device_screenshot` | 返回 PNG、采集时间、尺寸和保存路径。默认屏幕轮廓外透明，`raw:true` 返回完整画布。下次截图会覆盖同一实例的 `screenshot.png` |
| `device_widget_tree` | 按 `text` 子串筛选，或用 `at:[x,y]` 查该点上的控件。`offset` 默认 0，`limit` 默认 100，`next_offset` 为下一页起点。`bounds` 按左、上、右、下排列，节点 ID 仅当次有效 |
| `device_interact` | 顺序执行非空 `actions` 数组。`type` 支持 `wake`、`tap`、`swipe`、`button`、`crown` 和 `delay`。参数见[连续操作](MCP-DESIGN.md#连续操作) |
| `device_hardware` | `get` 返回 `hardware` 数组，每项含 `type`、可写格式 `input`、当前读数 `value` 和采样数 `samples`。`set` 必须传 `type` 和 `value`。`accepted:true` 表示硬件已接受，采样和应用处理要分别观察 |
| `device_set_time` | `time` 支持 `09:30`、`2026-12-31 23:58:00` 和带偏移的 RFC 3339。使用宿主时区，省略小时制。`time_sent` 表示请求已入队，下次开机重新同步宿主时间 |

`device_widget_tree` 的 `timeout_ms` 默认 0，只读一次，无匹配时 `total` 为 0。设置正数时需提供非空 `text` 或将上次完整树的 `revision` 作为 `after`，同时提供时需两者都满足。`at` 在整页条件满足后过滤，不会点击。单次读取遇到转场可能返回 `widget_pending`，显式等待会继续观察，超时返回 `widget_timeout`。

```jsonl
{"name":"device_interact","arguments":{"instance":"lab9","actions":[{"type":"wake"},{"type":"delay","duration_ms":500},{"type":"tap","x":120,"y":210}]}}
{"name":"device_hardware","arguments":{"instance":"lab9","action":"get"}}
{"name":"device_hardware","arguments":{"instance":"lab9","action":"set","type":"acceleration","value":[0,0,1000]}}
```

坐标使用截图像素，左上角为 `(0,0)`。点按和按键默认按住 100 ms，滑动默认 300 ms，可传 `duration_ms` 调整，范围 1 至 10000 ms。滑动另传 `to_x`、`to_y`，实体键传 `button`，表冠传带方向的 `steps`。`raw:true` 允许操作轮廓外的画布，仍须在矩形范围内。`delay` 仅等待宿主机经过指定毫秒数，需判断页面变化时请分次操作并读取控件树。

`results` 按顺序列出完成的动作。`sent` 只统计确认已发出的输入步骤，等待和已亮屏时无需发送的唤醒均不计入。失败即停止，`failed_index` 是原数组中从零开始的位置。`failed_delivery:not_sent` 表示失败步骤未发送，`unknown` 表示该步骤可能已生效，即使 `sent` 为 0 也应先观察再决定是否重发。等待期间设备重启或复位会中止序列。

开机前可查 `emulator_models` 的 `hardware` 数组，按 `type` 获取与运行时相同的 `input`。例如加速度的 `input` 为 `{"kind":"integer","min":-16000,"max":16000,"unit":"mg","count":3}`，写入三轴整数，每轴独立检查范围。复合输入按 `fields` 提供所有字段，详见[传感器](SENSORS.md#rust-与模拟器-mcp)。

GNSS 只读回 `{"signal":true}` 或 `{"signal":false}`。写入定位信息时给出经纬度、高度、速度和航向。显式传 `"type":"gnss","value":null` 撤去信号，遗漏 `value` 会被拒绝。

## 文件、终端与通信

| 工具 | 参数与效果 |
|---|---|
| `device_files` | `path` 为设备绝对路径。`list` 用 `offset`、`limit` 分页，默认从 0 起读 100 项，最多 500 项。`stat` 查属性。`upload`、`download` 传服务端绝对路径 `local`，只有上传可用 `replace:true` 允许覆盖。`mkdir` 新建目录，`move` 指定 `to` 且禁止覆盖，`remove` 只删除单个文件或空目录 |
| `device_shell` | 向已启用调试服务并用 `debug:true` 启动的设备发送单行 NSH 命令 `command`。检查 `output` 中的命令结果，不从文本推断退出码 |
| `device_switch_companion` | `target:"astrobox"` 打开本机 AstroBox，返回 `bluetooth:"astrobox"` 表示已交出虚拟蓝牙，需在外部客户端确认连接。外部断开后用 `target:"builtin"` 切回 |
| `device_interconnect` | 通过当前内置伴侣 `send` 发送消息、`messages` 读取双向记录、`set_peer` 模拟指定包在手机端的状态 |

`send` 传 `package` 和 `text` 或 `base64` 其中一个，`queued` 是本机入队序号。`set_peer` 传 `package` 与 `state`，默认 `connected`，可选 `disconnected` 或 `uninstalled`，只影响本次连接的手机侧状态。`queued_state` 表示通知已入队。`messages` 可按 `package` 筛选，首次省略 `cursor`，续读时原样传回上批的 `cursor` 对象。它包含 `session` 和全局序号 `after`。实例重启后旧游标返回 `session_changed`，超出本次运行的序号返回 `invalid_argument`。`missed` 表示筛选前缺失的条数。消息方向为 `from_device` 或 `to_device`，内容在 `data.text` 或 `data.base64`。

## 应用与资源

| 工具 | 参数与效果 |
|---|---|
| `device_quickapp` | `list` 可按 `package` 筛选。`install` 安装 RPK。其余动作均传 `package`。`launch`、`restart` 可选 `page`。`stop` 正常退出，`uninstall` 卸载。`data_info` 查数据目录，`export_data`、`import_data` 传 ZIP 绝对路径 `archive`，`clear_data` 清除数据并保留程序，`removed_entries` 为删除的条目数。导出、导入和清空前先退出应用 |
| `device_watchface` | `list` 查看已装表盘，`current:null` 表示当前选择未知。`install` 安装表盘。`select`、`uninstall` 使用含前导零的完整 `id` |
| `device_canopus` | `status` 查询 `environment`、`supervisor` 和 `modules`。构建目标见 `supervisor.target_id`。`install` 安装模块。其余操作传 `id`，支持 `enable`、`disable`、`activate`、`rollback`、`cancel_pending` 和 `uninstall` |

快应用 `list` 的 `apps` 按包名关联登记状态 `registered`、登记版本 `registered_version`、程序文件 `program_present`、程序版本 `program_version`、运行状态 `running`、任务号 `pid` 和近期页面。指定包名时，缺少登记和程序清单也能查到同名任务。`last_state` 和 `page_shown` 来自最近一次观察到的应用状态与页面事件。要确认当前画面，请查看截图或控件树。

`stop` 返回 `outcome`，取值为 `stopped` 或 `already_stopped`。`restart` 需要内置伴侣，成功时返回新任务的 `pid`。两者均需要设备调试服务，可能先唤醒屏幕，确认应用处于前台才发返回手势。中途失败时，`completed` 按顺序列出已完成的步骤，包括 `wake`、`back`、`already_stopped`（原本未运行）、`stopped`（原任务已退出）和 `launch_queued`（启动请求已入队）。启动后未等到新任务会返回 `timeout`。

三个 `install` 均传服务器能读取的 `path`，类型与工具不符会拒绝安装。安装成功后单独启动应用、切换表盘或激活模块。快应用和二进制表盘可选 `if_changed:true` 在线比对文件，`verification` 包含 `files` 和 `bytes`。内容相同时返回 `status:"skipped"`，没有发送安装请求。快应用的 `package` 和 `version` 始终来自目标 RPK。`observed` 为实际读到的登记，可能仍是旧版本，设备未列出时为 `null`。

## 读取结果

- `tools/list` 的 `outputSchema` 描述成功时的 `structuredContent`。结果同时提供文本，截图另有 PNG 图片块。
- `device_status`、快应用列表和 Canopus 状态的 `issues` 按项目返回 `{code, message}`。例如内置伴侣断开后，`issues.registration.code` 为 `companion_disconnected`。未知字段保留 `null`，例如 `modules:null` 表示无法取得模块列表，空数组表示确认没有模块。
- 参数解析失败会在 `content` 中指出缺少或不适用的字段。工具执行失败时 `isError` 为 `true`，用 `error` 判断类型，`message` 用于展示。路径格式错误、日志条数越界、硬件输入超出范围等会返回 `invalid_argument`，机型缺少该输入返回 `unsupported`。`instance_replaced` 表示同名实例已经重建，`session_changed` 表示运行会话或固件代次已改变，需重新观察。需要伴侣的操作在断连时报告 `companion_disconnected`。重新连接时调用 `device_switch_companion`，传 `target:"builtin"`。
- 安装和模块操作用 `status:"accepted"` 表示已接受但尚未确认目标状态，`status:"confirmed"` 表示已确认。模块的 `reboot_required` 单独报告。收到接受回执后读回失败会返回 `readback_failed`，并保留 `accepted:true`、`confirmed:false` 等已知结果。
