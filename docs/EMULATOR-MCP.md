# VelaLab 模拟器 MCP

让 AI 接手一台正在运行的模拟器，通常只需要先查实例，再安装应用、读取控件树和截图。这个服务提供 **23 个工具**，与[命令行](CLI.md)和图形界面共享设备。日常编译和工具链管理仍使用命令行。给模型的说明见 [VelaLab Skill](../skills/velalab/SKILL.md) 和[工具速查](../skills/velalab/references/tools.md)。

## 连接客户端

| 需要 | 配置 |
| --- | --- |
| 客户端自动启动服务 | 选择 stdio，命令填 `velalab-mcp`，参数留空。若客户端找不到命令，填可执行文件的绝对路径 |
| 在不同会话之间保留设备 | 在独立终端运行 `velalab-mcp --http 17867`，客户端选择 Streamable HTTP，地址填 `http://127.0.0.1:17867/mcp` |

如果客户端使用 `mcpServers` 配置 stdio 服务，可以直接使用下面的 JSON。已有其他服务时，只需把 `velalab` 这一项加到现有的 `mcpServers` 中。

```json
{
  "mcpServers": {
    "velalab": {
      "command": "velalab-mcp",
      "args": []
    }
  }
}
```

保存并重新加载客户端的 MCP 配置，试着让助手「用 VelaLab 列出本机的原厂固件模拟器实例」。确认助手调用了 `emulator_instances` 的 `list` 操作。还没创建设备时，返回空的 `instances` 列表也表示连接成功。

部分 Windows 客户端会在退出时结束由它启动的整个进程树。想继续使用同一台设备，可以选上面的 HTTP 方式，或者事先用 CLI 开机。两个入口提供相同的工具。自定义了 [VELALAB_HOME](BUILD.md#程序与数据目录) 时，给客户端和终端设置同一个目录。

[验证快应用](#在模拟器上验证快应用) · [实例与配置](#实例与配置) · [日志](#启动状态和日志) · [屏幕和外设](#观察与操作) · [文件与通信](#文件终端与通信) · [应用与资源](#应用与资源) · [官方模拟器](#官方模拟器)

以下每行 JSON 都是一次 `tools/call` 的 `params`。原厂固件设备按实例标识 `instance` 选择，`action` 指定要执行的操作。示例文件路径由运行服务的电脑解析。

## 在模拟器上验证快应用

先查本地实例。如果已有合适的设备，就沿用它的 `instance`。需要新建时先查机型，取 `model` 作为创建参数。以小米手环 9 Pro 为例。

```jsonl
{"name":"emulator_instances","arguments":{"action":"list"}}
{"name":"emulator_models","arguments":{"model":"n67"}}
{"name":"emulator_instances","arguments":{"action":"create","model":"n67","instance":"lab9","config":{"debug_service":"enabled","development_setup":{"language":"zh_CN"}}}}
{"name":"device_lifecycle","arguments":{"instance":"lab9","action":"start"}}
{"name":"device_status","arguments":{"instance":"lab9"}}
```

示例为新设备开启了调试服务和中文初始化。若省略 `config`，首次配对可能需要手动确认。用 `device_screenshot` 查看按钮位置，再用 `device_interact` 点击，检查 `device_status` 中的 `bluetooth`。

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
| `emulator_models` | 默认列出主要设备的标准板型、默认固件、屏幕、`astrobox_id` 和板型数量。每个板型的 `canopus.supported` 表示至少一种固件支持模块开发，`default_supported` 表示默认固件是否支持，`versions` 列出支持的版本。传 `model`（板型代号或 AstroBox 资源 ID）查看可选固件、按键、表冠和同系列 `variants`。省略 `model` 并传 `details:true` 展开全部板型。`include_hardware:true` 附加硬件输入规格 |
| `emulator_firmware` | `list` 按包统计缓存，可指定 `model`。`remove` 需要 `model`、`version`，仅清理已核验的托管下载。 |
| `emulator_instances` | `clone` 传关机实例和 `destination`。`reset` 需要 `confirm:true`，清除关机实例数据，使用已记录的全量包或显式 `ota`。 `list` 可按 `model` 精确筛选，返回 `instances`，无法读取的实例列在 `issues`。`create` 传 `instance` 和 `model`（板型代号或 [AstroBox 资源 ID](DEVICES.md#astrobox-资源-id)），可指定 `version`、本地原厂全量固件 `ota`、初始 `config`，创建后保持关机。`delete` 永久删除已停机实例及全部存档 |
| `emulator_config` | 关机时直接传需要更改的 `display_name`、`debug_service`、`development_setup`，未传项保持原值，返回保存后的 `config` |

`instance` 是用于定位设备的 ASCII 标识，`display_name` 是可修改的显示名称。`query` 忽略空白和英文大小写。完整机型代号或表盘目标精确匹配，机型名称按子串查找。实例列表也可按标识和显示名称查找，无法读取的实例只按标识筛选。`screen` 是像素宽高，`shape` 为 `pill`、`rounded_rect` 或 `round`，`corner_radius` 是以像素为单位的[圆角半径](DEVICES.md#屏幕形状与遮罩)。

下面的例子在创建时授权首次虚拟配对确认、初始语言和新手引导设置，并启用[设备调试服务](GUEST_TOOLS.md)。已配对设备保留用户选择的语言。等待式开发启动的 `preferences` 记录固件实际保存的语言、时区和引导状态。

```jsonl
{"name":"emulator_instances","arguments":{"action":"create","instance":"tools9","model":"n66","version":"3.1.32","config":{"display_name":"小米手环 9","debug_service":"enabled","development_setup":{"language":"zh_CN"}}}}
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
| `device_lifecycle` | `pause`、`resume` 仅控制当前运行，返回 `paused` 和 `changed`。 `start`、`restart` 默认等待固件就绪，自动连接并校时一次。`wait:false` 提前返回。仅等待时可选正数 `timeout_seconds`，超时后后台继续启动。`debug:true` 仅本次开放本机调试端口。使用 `device_shell` 或通过 `device_settings` 读写设置须启用调试服务，并在启动或重启时传 `debug:true`。`stop`、`restart` 可选 `force:true` 处理失联实例 |
| `device_status` | 只传实例标识即可查看运行、屏幕、蓝牙、校时、配置、进程资源、设备诊断和故障摘要。`include` 数组可选 `tasks`、`registers`、`debug_connection`、`hour_cycle`。时制读数为 12、24 或 `null`，未能读取时查看 `issues.hour_cycle`。`storage` 另查一个挂载点，如 `/data` |
| `device_logs` | 默认取最近一次运行的串口、模拟器和蓝牙日志，`session` 标明所属运行，`running:false` 表示该次运行已结束。`source` 可选 `quickapp`（Console、JS 异常及栈）、`navigation`（页面和路由事件）、`system`（系统日志）。`lines` 默认 40，范围 1 至 500。指定 `source` 后可用 `contains` 匹配消息子串、`tag` 精确匹配固件标签，在最近 500 条记录中筛选。`details:true` 附带任务、处理器和日志路径。指定分类后可选 `errors_only:true` 或用 `cursor` 续读 |
| `device_enable_app_events` | 显式请求本次开机的系统 INFO 日志，需授权开发初始化。每次开机首次请求生效，部分固件会覆盖 DEBUG。`requested:false` 表示该固件未配置日志级别控制 |

`running` 表示 QEMU 进程是否仍在运行。停机后 `session`、`exit` 和 `faults` 对应上次运行。`screen_state` 为 `off`（熄灭）、`always_on`（息屏表盘）、`awake`（已唤醒）或 `null`（未取得状态）。`boot.state` 为 `starting`、`ready` 或 `failed`，失败原因见 `boot.error`。重新启动会更换 `session`。同一次运行中固件每次复位，`boot_generation` 加 1，旧的 `time_sent` 随之清空。`clock_error` 单独记录开机校时错误。

`config` 表示保存的设置，`debug` 表示本次启动是否开放了调试端口。`resources` 包含宿主进程占用、累计 CPU 毫秒数。`diagnostics` 包含设备内核、内存、语言等，需调试服务可用。`faults` 给出复位和固件异常记录，请求 `registers` 后还会尝试读取当前 CPU。当前寄存器与异常发生时的寄存器分开记录。

```jsonl
{"name":"device_status","arguments":{"instance":"lab9","include":["tasks","registers","debug_connection"],"storage":"/data"}}
{"name":"device_logs","arguments":{"instance":"lab9","source":"quickapp","lines":80}}
```

分类日志的 `entries` 按日志写入顺序排列。`time` 为固件时间，`task` 为任务号，`level` 和 `tag` 在固件未提供时为空。多行异常栈保存在同一条 `message` 中。`live:true` 时传回相同 `source` 与上次的 `cursor` 可继续读取。`gap` 表示无法确认续读位置，部分记录可能重复或缺失。`truncated` 表示本批记录有截断。`live:false` 表示来自已保存的日志，落盘可能有延迟。读取失败时查看错误。

## 观察与操作

| 工具 | 参数与效果 |
|---|---|
| `device_screenshot` | 直接返回 PNG、采集时间、尺寸和 `raw`，不写入磁盘。屏幕轮廓外默认透明，`raw:true` 返回完整画布。需要保存文件时可用 CLI 的 `screenshot` |
| `device_widget_tree` | 按 `text` 子串筛选，或用 `at:[x,y]` 查该点上的控件。`offset` 默认 0，`limit` 默认 40，`details:true` 附带属性、裁切前边界和可见性。`next_offset` 为下一页起点。`bounds` 按左、上、右、下排列，节点 ID 仅当次有效。`bounds` 和 `at` 均为页面逻辑坐标，若固件旋转了画面，先对照截图换算触点 |
| `device_interact` | 顺序执行非空 `actions` 数组。`type` 支持 `wake`、`screen_off`、`keep_awake`、`tap`、`swipe`、`button`、`crown` 和 `delay`。`wake` 通过调试服务调用固件亮屏接口，已亮屏时跳过。`screen_off` 请求固件灭屏，遵循 AOD 设置。启用调试服务后默认常亮，`{"type":"keep_awake","enabled":false}` 恢复本次开机的自动熄屏。测试按键和手势时单独发出相应动作。 |
| `device_hardware` | `get` 返回 `hardware` 数组，每项含 `type`、可写格式 `input`、当前读数 `value` 和采样数 `samples`。`set` 必须传 `type` 和 `value`。`accepted:true` 表示硬件已接受，采样和应用处理要分别观察 |
| `device_set_time` | `time` 支持 `09:30`、`2026-12-31 23:58:00` 和带偏移的 RFC 3339。使用宿主时区，可传 `hour_cycle` 指定 12 或 24，省略时沿用 Guest Tools 可读取的设备时制。`time_sent` 表示请求已入队，下次开机重新同步宿主时间 |

`device_widget_tree` 的 `timeout_ms` 默认 0，只读一次，无匹配时 `total` 为 0。设置正数时需提供非空 `text` 或将上次完整树的 `revision` 作为 `after`，同时提供时需两者都满足。`at` 在整页条件满足后过滤，不会点击。单次读取遇到转场可能返回 `widget_pending`，显式等待会继续观察，超时返回 `widget_timeout`。

stdio 收到取消通知时会停止等待和后续动作，已经发出的手势会完成释放。HTTP 使用无会话模式，独立的取消请求无法可靠关联原调用。需要随时中止时请分批提交并观察结果。

```jsonl
{"name":"device_interact","arguments":{"instance":"lab9","actions":[{"type":"wake"},{"type":"delay","duration_ms":500},{"type":"tap","x":120,"y":210}]}}
{"name":"device_hardware","arguments":{"instance":"lab9","action":"get"}}
{"name":"device_hardware","arguments":{"instance":"lab9","action":"set","type":"acceleration","value":[0,0,1000]}}
```

坐标使用截图像素，左上角为 `(0,0)`。点按和按键默认按住 100 ms，滑动默认 300 ms，可传 `duration_ms` 调整，范围 1 至 10000 ms。滑动另传 `to_x`、`to_y`，实体键传 `button`，表冠传带方向的 `steps`。`raw:true` 允许操作轮廓外的画布，仍须在矩形范围内。`delay` 仅等待宿主机经过指定毫秒数，需判断页面变化时请分次操作并读取控件树。

`results` 按顺序列出完成的动作。`sent` 只统计确认已发出的操作，等待和已亮屏时无需发送的唤醒均不计入。失败即停止，`failed_index` 是原数组中从零开始的位置。`failed_delivery:not_sent` 表示失败步骤未发送，`unknown` 表示该步骤可能已生效，即使 `sent` 为 0 也应先观察再决定是否重发。等待期间设备重启或复位会中止序列。

开机前向 `emulator_models` 传 `{"model":"n67","include_hardware":true}` 可查看该机型的 `hardware` 数组，按 `type` 获取与运行时相同的 `input`。例如加速度的 `input` 为 `{"kind":"integer","min":-16000,"max":16000,"unit":"mg","count":3}`，写入三轴整数，每轴独立检查范围。复合输入按 `fields` 提供所有字段，详见[传感器](SENSORS.md#rust-与模拟器-mcp)。

GNSS 只读回 `{"signal":true}` 或 `{"signal":false}`。写入定位信息时给出经纬度、高度、速度和航向。显式传 `"type":"gnss","value":null` 撤去信号，遗漏 `value` 会被拒绝。

### 设备设置和外设

`device_settings` 的 `list` 支持离线查询，关机或未安装 Guest Tools 时也会按固件版本返回可用设置、写权限、取值范围和 `save_mode`。`submit_all` 表示写入后会提交全部待保存项，`firmware_managed` 表示交给固件保存。`get` 和 `set` 需要启用 Guest Tools 并以 `debug:true` 启动。两者都返回运行值 `live` 与已发布的属性 `published`，未设置为 `null`。单项读取失败保留另一项并报告 `issues`，两项都读取失败时 `get` 返回 `readback_failed`。

```json
{"name":"device_settings","arguments":{"instance":"lab9","action":"set","key":"screen_timeout","value":20000}}
```

开关用布尔值，亮度与档位用整数，时长用毫秒。支持自动息屏时可传 `"automatic"`。本地时段从午夜计分钟，可跨日，例如 `{"start_minute":1320,"end_minute":420}`。

`set` 写入一次，等待运行值与已发布值均匹配，再按固件能力提交设备设置库中**全部**待写项。`save` 取 `confirmed`（设备确认保存）、`submitted`（已请求，固件未确认）或 `firmware_managed`（固件自行保存）。后两种情况立即停机可能丢失变更。发布或提交失败时返回 `last` 和错误原因，避免盲目重发。详见[固件设置](SYSTEM_SETTINGS.md)。

`device_hardware` 在 `get`、`set` 之外还支持以下操作。

| action | 参数与效果 |
|---|---|
| `peripherals` | 查询本次运行挂载的面板、马达、光学芯片、音频和独立扬声器 |
| `display`、`haptic`、`optical` | 分别读取显示传输与原始亮度、振动效果与错误、光学通道与队列。计数按会话和 `boot_generation` 区分 |
| `optical_signal` | 用 `rate_hz` 指定频率，循环输入 `samples` 数组中的 24 位 ADC 计数 |
| `optical_enqueue` | 用 `words` 提交当前时隙下带通道标记的 32 位转换字，与循环输入互斥 |
| `optical_clear` | 停止循环，保留已经入队的数据 |

### 音频

`device_audio` 使用服务端绝对路径。`.wav` 使用整数 PCM WAV，其他扩展名使用交错的小端原始 PCM。16 位样本占 2 字节，24、32 位占 4 字节。

| action | 参数与效果 |
|---|---|
| `status` | 查询 `audio.microphone` 及输入队列、`audio.internal_dac` 和 `audio.speaker_i2s`，无独立扬声器时后者为 `null`，格式不匹配见 `audio.microphone.queue.mismatch` |
| `feed` | `local` 指向音频文件。WAV 省略 `format`，原始 PCM 须提供 `format`，如 `{"rate":16000,"channels":1,"bits":16}`。`queued_bytes` 表示已入队的 PCM 字节数 |
| `clear` | 清空未消费的麦克风输入 |
| `capture` | `port` 取 `internal_dac` 或 `speaker_i2s`，每次 `enabled:true` 都会替换该端口上次捕获的数据，`false` 停止并保留数据 |
| `export` | 按 `port` 将当前窗口导出到 `local` 新文件。读取不消费数据，续读时将同一端口上次返回的 `next` 原样传给 `cursor`，留意 `lost_frames`。切换格式、重新捕获或复位后用新窗口 |

## 文件、终端与通信

| 工具 | 参数与效果 |
|---|---|
| `device_files` | 关机时传 `offline_partition` 和以卷根为起点的 `path`。`list` 返回 `offline_entries`，不支持在线属性 `stat`。 `path` 为设备绝对路径。`list` 用 `offset`、`limit` 分页，默认从 0 起读 100 项，最多 500 项。`stat` 查属性。`upload`、`download` 传服务端绝对路径 `local`，只有上传可用 `replace:true` 允许覆盖。`mkdir` 新建目录，`move` 指定 `to` 且禁止覆盖，`remove` 只删除单个文件或空目录 |
| `device_shell` | 省略 `command` 时返回本机命令 `commands` 和内置应用 `apps`。向已启用调试服务并用 `debug:true` 启动的设备发送单行 NSH 命令 `command`。检查 `output` 中的命令结果，不从文本推断退出码 |
| `device_companion` | `astrobox` 释放内置连接并请求打开本机 AstroBox，连接结果由外部客户端确认。外部断开后用 `builtin` 切回。`disconnect` 断开内置连接。其他动作见[手机侧操作](#手机侧操作) |
| `device_interconnect` | 通过当前内置伴侣 `send` 发送消息、`messages` 读取双向记录、`set_peer` 模拟指定包在手机端的状态 |

`send` 传 `package` 和 `text` 或 `base64` 其中一个，`queued` 是本机入队序号。`set_peer` 必须传 `package` 与 `state`。手机端初始状态为 `connected`，可设为 `connected`、`disconnected` 或 `uninstalled`，只影响本次连接的手机侧状态。`queued_state` 表示通知已入队。`messages` 可按 `package` 筛选，首次省略 `cursor`，续读时原样传回上批的 `cursor` 对象。它包含 `session` 和全局序号 `after`。实例重启后旧游标返回 `session_changed`，超出本次运行的序号返回 `invalid_argument`。`missed` 表示筛选前缺失的条数。消息方向为 `from_device` 或 `to_device`，内容在 `data.text` 或 `data.base64`。

### 手机侧操作

`device_companion` 的通知、天气、查询和设置操作返回 `queued.before`（入队前收包游标）和 `queued.link`（连接代次）。用 `events` 传 `cursor` 读取事件，之后按上批 `cursor` 续读。`missed` 表示已丢失的条数。设备也可能主动上报，需核对事件的 `link`、`service` 和 `reply.type`。断开后仍能查看本次运行的记录。

`service` 取 `system`、`weather` 或 `notification`。例如电量上报为 `{"type":"battery","percent":65,"charging":2}`，状态码保留固件原值。应用顺序和天气地点分别读 `app_order`、`cities` 的 `items` 数组。`error_code` 保留返回码，包括 0。`empty` 表示无载荷，`data` 表示收到未展开的数据。

```json
{"name":"device_companion","arguments":{"instance":"lab9","action":"notify","source":"com.example.chat","id":1,"title":"测试消息","text":"你好"}}
```

| action | 输入 |
|---|---|
| `request` | `query` 支持 `battery`、`basic_status`、`wear`、`storage`、`preferences`、`quiet`、`app_layout`、`vibration`、`app_order`、`sports`、`dnd_sync`、`notifications` |
| `notify`、`withdraw` | 通知按 `source` 和 `id` 标识，推送时默认 `velalab` 和 `1`。至少给出标题或正文，可传 `app_name`、`subtitle`、带偏移的 `time`。撤回时指定相同来源和编号 |
| `configure` | `setting:"app_layout"` 传 `layout`（`list`、`grid`、`grid_with_text`）。`sync_dnd`、`phone_dnd` 传 `enabled`，分别控制勿扰同步和报告手机状态。`notifications` 传 `auto_screen`、`only_lockscreen` 和可选 `only_wear` |
| `reorder_apps` | `snapshot` 为当前连接最新 `app_order` 事件的游标，`indices` 为从 0 开始的完整排列。操作后重新查询 |
| `weather_locations`、`add_weather_location`、`remove_weather_location` | 查询地点，或按 `location_key`、`name` 添加和移除 |
| `weather_config`、`set_weather_config` | 查询或设置 `unit`（`celsius`、`fahrenheit`）和 `alerts` |
| `send_weather` | `weather` 传天气实况或预报。`report.kind` 为 `current`、`daily`、`hourly`。后两种在 `report.items` 中提供预报数组 |

```json
{
  "name": "device_companion",
  "arguments": {
    "instance": "lab9", "action": "send_weather",
    "weather": {
      "published": "2026-12-30T09:00:00+08:00",
      "city": "上海", "name": "上海", "location_key": "shanghai", "current_location": true,
      "report": {
        "kind": "current", "condition": 0, "celsius": 16, "relative_humidity": 60,
        "wind": {"degrees": 90, "beaufort": 2}, "uv_index": 3,
        "air": {"index": 40, "label": "优"}
      }
    }
  }
}
```

预报项包含 `low_c`、`high_c`、`condition_from`、`condition_to`、`air`，可附 `wind` 和 `sunlight`（两个带偏移的时间）。详见[虚拟伴侣联调](COMPANION_DEBUG.md)。

## 应用与资源

| 工具 | 参数与效果 |
|---|---|
| `device_quickapp` | `list` 可按 `package` 筛选。`install` 安装 RPK。其余动作均传 `package`。`launch`、`restart` 可选 `page`。`stop` 正常退出，`uninstall` 卸载。`data_info` 查数据目录，`export_data`、`import_data` 传 ZIP 绝对路径 `archive`，`clear_data` 清除数据并保留程序，`removed_entries` 为删除的条目数。导出、导入和清空前先退出应用 |
| `device_watchface` | `list` 查看已装表盘。`install` 回执中的 `watchface.current` 为 `true` 表示已选中，`false` 表示未选中，`null` 表示设备未报告唯一的当前表盘。手动切换用 `select`，卸载用 `uninstall`，传完整 `id` 并保留前导零 |
| `device_canopus` | `development` 使用嵌套的 `request`，例如 `{"action":"resolve"}`。`completed:false` 时工具返回 `isError:true`，顶层 `error` 和 `message` 说明原因，`development` 保留已完成的步骤和设备回执。 `status` 查询 `environment`、`supervisor` 和 `modules`。构建目标见 `supervisor.target_id`。`install` 安装模块。其余操作传 `id`，支持 `enable`、`disable`、`activate`、`switch_generation`、`cancel_pending` 和 `uninstall`。另一代可能是已取消的更新 |

快应用 `list` 的 `apps` 按包名关联登记状态 `registered`、登记版本 `registered_version`、程序文件 `program_present`、程序版本 `program_version`、运行状态 `running`、任务号 `pid` 和近期页面。指定包名时，缺少登记和程序清单也能查到同名任务。`last_state` 和 `page_shown` 来自最近一次观察到的应用状态与页面事件。要确认当前画面，请查看截图或控件树。

`stop` 返回 `outcome`，取值为 `stopped` 或 `already_stopped`。`restart` 需要内置伴侣，成功时返回新任务的 `pid`。两者均需要设备调试服务，可能先唤醒屏幕，确认应用处于前台才发返回手势。中途失败时，`completed` 按顺序列出已完成的步骤，包括 `wake`、`back`、`already_stopped`（原本未运行）、`stopped`（原任务已退出）和 `launch_queued`（启动请求已入队）。启动后未等到新任务会返回 `timeout`。

三个 `install` 均传服务器能读取的 `path`，类型与工具不符会拒绝安装。启动快应用和激活模块需单独执行。固件通常会自动选中新表盘，先看安装回执，已选中时无需再调用 `select`。MWZ 安装时只发送选定的表盘运行文件。快应用和表盘可选 `if_changed:true` 在线比对文件，`verification` 包含 `files` 和 `bytes`。内容相同时返回 `status:"skipped"`，没有发送安装请求。快应用的 `package` 和 `version` 始终来自目标 RPK。`observed` 为实际读到的登记，可能仍是旧版本，设备未列出时为 `null`。

## 读取结果

- `tools/list` 的 `outputSchema` 描述成功时的 `structuredContent`。结果同时提供文本，截图另有 PNG 图片块。
- `device_status`、快应用列表和 Canopus 状态的 `issues` 按项目返回 `{code, message}`。例如内置伴侣断开后，`issues.registration.code` 为 `companion_disconnected`。未知字段保留 `null`，例如 `modules:null` 表示无法取得模块列表，空数组表示确认没有模块。
- 工具参数或执行出错时 `isError` 为 `true`。`structuredContent.error` 标识类型，`message` 给出说明。参数解析失败返回 `invalid_argument`，能定位时附 `field`，例如缺少 `action` 或传入未知设置 `key`。路径格式错误、日志条数越界、硬件输入超出范围等会返回 `invalid_argument`，机型缺少该输入返回 `unsupported`。`instance_replaced` 表示同名实例已经重建，`session_changed` 表示运行会话或固件代次已改变，需重新观察。需要伴侣的操作在断连时报告 `companion_disconnected`。需要重新连接时调用 `device_companion`，传 `action:"builtin"`。
- 安装和模块操作用 `status:"accepted"` 表示已接受但尚未确认目标状态，`status:"confirmed"` 表示已确认。模块的 `reboot_required` 单独报告。收到接受回执后读回失败会返回 `readback_failed`，并保留 `accepted:true`、`confirmed:false` 等已知结果。

## 官方模拟器

不建议使用官方模拟器进行日常调试。通用 SDK 镜像只支持快应用，系统接口和外设行为可能与目标机型不同。优先用 `emulator_instances` 选择真机固件实例。

`official_emulator` 单独管理[小米 SDK 开发镜像](OFFICIAL.md)。用 `name` 选定设备。`presets` 返回镜像、推荐运行时和 DPI。`list` 列出设备及状态。单台设备读取失败时，该行返回 `name` 和 `error`，其他设备仍可查询。`logs` 的 `limit` 也适用于带 `cursor` 的续读，下一次传入本页返回的游标。`pause` 和 `resume` 返回的 `changed` 表示本次是否改变了运行状态。以下各行独立调用，使用已有设备时跳过创建和开机。

```jsonl
{"name":"official_emulator","arguments":{"action":"presets"}}
{"name":"official_emulator","arguments":{"action":"create","name":"lab50","image":"vela-watch-5.0@20261106","screen":{"shape":"rect","width":336,"height":480,"density":340,"flavor":"band"}}}
{"name":"official_emulator","arguments":{"action":"start","name":"lab50"}}
{"name":"official_emulator","arguments":{"action":"screenshot","name":"lab50"}}
```

- `start` 默认等待就绪。传 `wait=false` 可先返回，再读 `status`。电源操作有 `pause`、`resume`、`stop` 和强制关机 `kill`。关机后可 `delete`。
- `tap` 传 `x`、`y`，`swipe` 传 `from`、`to` 两个坐标数组，`press` 传 `key`。时长用 `duration_ms`。`shell` 传 `command`。`logs` 可用上次的 `cursor` 继续读取。
- `install` 传宿主机上 RPK 的绝对路径 `path`。`launch`、`stop_app` 和 `inspect` 传 `package`。调试连接建立后可读 `tree`、`heap`，用 `detach` 断开。
- 成功回执位于 `structuredContent.result`。`screenshot` 返回宽高和独立的 PNG 图片内容。
