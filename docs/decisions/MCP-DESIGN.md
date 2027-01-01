[文档](../README.md) / [设计原则](../DESIGN.md)

# 模拟器 MCP 接口设计

模拟器 MCP 现有 **23 个工具**。参数和调用示例见[使用手册](../EMULATOR-MCP.md)。Rust、CLI 与 MCP 的分工见[接口整理记录](INTERFACE-PLAN.md)。后续研究见[调试能力补强](DEBUGGING-PLAN.md)。

## 调用规则

- `official_emulator` 处理小米 SDK 开发镜像，用 `name` 选择设备。`emulator_` 管理真机固件机型、实例和保存的配置。`device_` 对一台设备执行动作或读取状态。查机型、列实例无需指定设备，其他调用只传一个实例名 `instance`，直接返回该实例的结果。
- 同一资源有多种操作时用 `action` 选择。动作各有明确的参数和返回值。单一动作直接用动词命名，单一查询只需传查询条件。`device_interact` 用有序的 `actions` 数组表达连续操作。
- 配置给出希望保存的值。运行时设置写清生效范围。`wait`、`force`、超时等执行选项不会写入实例配置。
- 遵循[按资源组织接口的原则](../DESIGN.md#面向调用者的接口)。AI 可以直接询问设备状态，无需指定内部服务、芯片平台或数据读取路径。

## 工具与参数

### 模拟器管理

| 工具 | 操作或主要参数 | 用途 |
|---|---|---|
| `official_emulator` | `presets`、`list`、`create`、`start`、`status`、`install`、`inspect` 等 | [官方开发镜像](../EMULATOR-MCP.md#官方模拟器)的创建、操作与快应用调试 |
| `emulator_models` | 可选 `query`、`include_hardware` | 查机型、固件版本、屏幕和表盘目标。硬件输入规格按需展开 |
| `emulator_firmware` | `list`、`remove` | 按包统计缓存，删除指定 `model` 和 `version` 的托管包。 |
| `emulator_instances` | `list`、`create`、`clone`、`reset`、`delete` | 关机克隆传 `destination`，重置传 `confirm:true`。 列表可按 `query` 筛选。创建传 `instance` 和机型代号 `model`，可选 `version`、`ota` 和初始 `config`。创建后保持关机。删除前须停机，删除包含存档 |
| `emulator_config` | `display_name`、`debug_service`、`development_setup` | 在停机时保存调试服务和初始化设置，返回保存后的配置。未传字段保持原值 |

### 设备运行与观测

| 工具 | 操作或主要参数 | 用途 |
|---|---|---|
| `device_lifecycle` | `start`、`stop`、`restart`、`pause`、`resume` | 开机、停机、重启。开机或重启可选 `wait`、`timeout_seconds`、`debug`，停机或重启可选 `force` |
| `device_status` | 只传 `instance` 即可 | 一次查看机型、固件、启动进度、屏幕、蓝牙、校时、语言、资源占用、调试状态和最近故障摘要 |
| `device_logs` | `source`、`lines`、`errors_only`、`cursor` | 读日志、筛选错误、从上次位置续读。可选快应用、导航或系统日志，省略分类时看设备、模拟器和蓝牙日志 |
| `device_enable_app_events` | `instance` | 显式请求本次开机的应用生命周期日志。可能改变系统日志级别，读取日志不会触发此操作 |
| `device_screenshot` | 可选 `raw` | 直接返回 PNG 截图和尺寸，不写文件。可保留屏幕轮廓外的画布 |
| `device_widget_tree` | `text`、`at`、`after`、`timeout_ms`、`offset`、`limit` | 查控件、按文字或坐标筛选、等页面变化、分页。坐标查询不会点击 |

### 设备交互和模拟

| 工具 | 操作或主要参数 | 用途 |
|---|---|---|
| `device_interact` | `actions`，可选 `raw` | 按顺序唤醒、点击、长按、滑动、按键、旋转表冠或等待。见[连续操作](#连续操作) |
| `device_hardware` | `get`、`set`、`peripherals`、`display`、`haptic`、`optical`、`optical_signal`、`optical_enqueue`、`optical_clear` | 查询外设、控制光学采样。查看运动、环境、定位、电量和供电的当前读数、可写格式和采样计数。设置传 `type` 和 `value` |
| `device_settings` | `list`、`get`、`set` | 运行中读写固件设置。写入后等待属性发布，按固件能力保存并报告结果 |
| `device_audio` | `status`、`feed`、`clear`、`capture`、`export` | 麦克风输入、播放捕获和文件导出。使用服务端 WAV 或原始 PCM 文件 |
| `device_set_time` | `time`，可选 `hour_cycle` | 使用宿主时区校时，可指定 12 或 24 小时制。用 `device_status` 的 `include:["hour_cycle"]` 查看 |

### 文件、终端和通信

| 工具 | 操作或主要参数 | 用途 |
|---|---|---|
| `device_files` | `list`、`stat`、`upload`、`download`、`mkdir`、`move`、`remove` | 关机操作传 `offline_partition`，此时 `path` 为分区内路径。在线时 `path` 为设备路径。目录可分页，传输指定 `local`，仅上传可选 `replace`，移动指定 `to`。删除仅限单个文件或空目录 |
| `device_shell` | `command` | 省略 `command` 时返回本机命令 `commands` 和内置应用 `apps`。提供命令时执行一条设备端命令，返回输出。需启用调试服务并在本次启动时选择 `debug: true`。不从输出文字推断退出码 |
| `device_companion` | `builtin`、`disconnect`、`astrobox`、`request`、`events`、`notify`、`withdraw`、`configure`、`reorder_apps`、[天气操作](../EMULATOR-MCP.md#手机侧操作) | 管理手机连接和系统消息，分别观察入队和设备上报 |
| `device_interconnect` | `send`、`messages`、`set_peer` | 发送消息、读取双向记录、模拟指定包在手机端的安装和连接状态。改变单个包的状态不切换伴侣 |

### 应用与资源

| 工具 | 操作或主要参数 | 用途 |
|---|---|---|
| `device_quickapp` | `list`、`install`、`launch`、`stop`、`restart`、`uninstall`、`data_info`、`export_data`、`import_data`、`clear_data` | 查看应用与页面，安装、启动、退出、重启、卸载，查看数据目录、备份、恢复或清理应用数据 |
| `device_watchface` | `list`、`install`、`select`、`uninstall` | 查看已装表盘和当前选择，安装表盘，按完整 `id` 切换或卸载 |
| `device_canopus` | `development`、`status`、`install`、`enable`、`disable`、`activate`、`switch_generation`、`cancel_pending`、`uninstall` | 一次查看安装环境、运行版本、固件目标、安全模式和模块。安装模块，按 `id` 启用、禁用、激活、切换到另一代、取消待生效切换或卸载 |

## 配置和生效范围

**长期保存。** 创建实例时可用 `config` 提供初值。以后在设备关机时用 `emulator_config` 只写需要改变的项。`debug_service` 取 `enabled`、`disabled`、`removed`。停用保留配置，移除会一并清除该服务的设置。`development_setup` 指定初始语言并授权首次虚拟配对确认和新手引导设置，传 `null` 取消此授权。已配对设备保留自行选择的语言。用 `device_status` 查看保存的配置和实际运行情况。

```json
{"name":"emulator_config","arguments":{"instance":"band10","debug_service":"enabled","development_setup":{"language":"zh_CN"}}}
```

**设备系统设置。** `device_settings` 使用当前运行的 Guest Tools，需要调试启动。`set` 在属性发布后按固件能力提交整个设置库，回执见[设备设置和外设](../EMULATOR-MCP.md#设备设置和外设)。

**本次启动。** `debug: true` 仅为本次运行开放本地调试端口，并允许已启用的设备调试服务使用 Shell。`wait` 决定是否等待固件就绪，`timeout_seconds` 只限制客户端本次等待。超时不会停止设备或重发启动请求。

```json
{"name":"device_lifecycle","arguments":{"instance":"band10","action":"start","debug":true}}
```

**本次开机。** 个别固件默认缺少应用事件。授权开发初始化后可显式调用 `device_enable_app_events` 请求系统 INFO 日志。每次开机首次请求生效，部分固件可能覆盖手动设置的 DEBUG。返回 `requested: false` 表示该固件未配置日志级别控制。普通启动应用、重启应用、读日志都不改变日志级别。

**当前连接。** `device_interconnect` 的 `set_peer` 传 `package` 和 `state`。内置伴侣默认 `connected`，也可模拟 `disconnected` 或 `uninstalled`。这只影响当前内置连接中指定包的手机端状态，不卸载设备应用。`send` 传 `package` 和 `text` 或 `base64` 之一。`messages` 可按包筛选，原样传回包含 `session` 和 `after` 的 `cursor` 续读。业务消息原样传递，回复由应用协议关联。

## 连续操作

`device_interact` 的 `actions` 为非空数组，按顺序在同一次运行中执行。屏幕坐标使用设备像素。`raw` 允许坐标落在屏幕轮廓外，但仍须在矩形画布内。

| `type` | 参数 | 效果 |
|---|---|---|
| `screen_off` | 无 | 请求固件灭屏，息屏表盘由设备决定 |
| `keep_awake` | `enabled` 布尔值 | 仅控制本次开机的调试常亮，仍允许手动灭屏 |
| `wake` | 无 | 通过调试服务调用固件亮屏接口，已亮屏时跳过。不会模拟触摸或按键 |
| `tap` | `x`、`y`，可选 `duration_ms` | 按下后松开，延长按压时间可模拟长按 |
| `swipe` | `x`、`y`、`to_x`、`to_y`，可选 `duration_ms` | 在指定时间内从起点滑到终点 |
| `button` | `button`，可选 `duration_ms` | 按住实体键一段时间再松开 |
| `crown` | `steps` | 正数向下、负数向上旋转表冠 |
| `delay` | `duration_ms` | 上一个动作结束后等待指定毫秒数，期间不发送输入 |

例如，唤醒后等 500 毫秒，点击并松开，再等 1 秒，然后向上滑动。

```json
{
  "name": "device_interact",
  "arguments": {
    "instance": "band10",
    "actions": [
      {"type": "wake"},
      {"type": "delay", "duration_ms": 500},
      {"type": "tap", "x": 100, "y": 200},
      {"type": "delay", "duration_ms": 1000},
      {"type": "swipe", "x": 100, "y": 300, "to_x": 100, "to_y": 100, "duration_ms": 300}
    ]
  }
}
```

- 动作时长、延时和超时都按**宿主机单调时钟**计算。`delay` 不更改设备时钟，不等待固件走过等量时间。宿主繁忙时恢复执行可能稍晚。没有时钟源选择、虚拟时间加速或倍率参数。
- 固定停顿只控制节奏。需要等文字出现或确认切页时，分次调用 `device_interact` 和 `device_widget_tree`，用 `text` 或上一次返回的页面版本 `after` 配合 `timeout_ms` 等待实际变化。
- 第一个失败动作即中止序列。`results` 按原顺序记录完成的步骤，包含等待。`sent` 只统计能确认已发出的输入动作，等待不计入。`failed_index` 使用原数组从零开始的位置。例如点击、等待、滑动三步中，前两步完成，滑动在发送前失败，`sent` 为 1，`failed_index` 为 2。
- 失败步骤单独说明输入是否发出。若等待回执超时且无法确定发送状态，结构化结果应明确标示未知。`sent: 0` 仍可能伴随已生效的点击，不能仅凭计数决定重试。参见[连续操作的实测记录](INTERFACE-PLAN.md#本轮实测)。
- 延时不能把后续输入转交给重启后的设备。运行会话或固件代次改变时，中止旧序列并报告 `session_changed`。调用者重新观察设备后再决定要执行的动作。

## 安装和应用数据

在快应用、表盘、Canopus 对应工具上使用 `action: install`，传 `instance` 和 `path`。三个入口共用安装实现。包名或 ID 从包内读取，类型与所选资源不符时直接报错。快应用和二进制表盘可选 `if_changed` 跳过内容完全相同的安装。每次只返回该实例和安装包的结果，区分已接受、已确认、需要重启以及内容一致而跳过。安装后由调用者决定是否启动应用或激活模块。固件可自动选中新表盘，安装回执通过 `watchface.current` 返回设备报告的选择状态。仅需手动切换时使用 `select`。

```json
{"name":"device_quickapp","arguments":{"instance":"band10","action":"install","path":"C:/work/demo.rpk"}}
```

快应用的 `list` 可按 `package` 筛选。除安装和列举外均指定 `package`。启动和重启可传 `page`。启动用 `queued` 表示请求已入队，停止用 `outcome` 区分 `stopped` 与 `already_stopped`，重启返回 `pid`。任务出现后仍需另查实际页面。数据导出与导入指定 `archive`，导出、导入和清空前须先退出应用。`clear_data` 保留程序，以 `removed_entries` 报告清理条目数。`uninstall` 移除应用，以 `removed` 报告是否移除。

## 合并查询的行为

- `device_status` 只传实例名就有概况、资源和故障摘要。可选 `include` 数组按需请求任务表、寄存器或调试连接信息，分别用 `tasks`、`registers`、`debug_connection` 表示。`storage` 可指定额外查询的挂载点。
- `device_quickapp` 的 `list` 一次返回包名、名称、版本、安装状态、运行状态、任务号和最近页面。按包名关联结果，只看到程序文件时保留安装状态未知。近期页面事件不代表画面仍可见。
- `device_canopus` 的 `status` 同时说明设备里有哪些安装文件、框架是否响应、模块状态是否已知。无法获取模块列表时不能填成空列表。
- `device_logs` 默认标注串口、模拟器和蓝牙日志所属的 `session` 和该次运行的 `running` 状态。指定分类时用 `live` 区分实时与存档，实时读取可续读。轮转或重启导致无法接续时明确返回缺口。读取失败要报告原因，不用旧记录冒充新记录。
- `emulator_models` 传 `include_hardware:true` 时和 `device_hardware` 共用硬件描述 `{type,input}`。`type` 使用下划线命名，例如 `battery_level`。可写格式 `input` 使用与写入校验相同的范围。数组标明分量数，复合输入逐字段给出名称、单位和上下限，例如电池端电压和负载各有自己的范围。
- `device_hardware` 的 `get` 另给出当前读数 `value` 和采样数 `samples`。写入成功、硬件采样、应用收到数据分别判断。GNSS 只能读回有无信号。写入时传坐标对象，撤去信号显式传 `null`，遗漏 `value` 会报错。下面的加速度示例使用毫重力加速度（mg）。

```json
{"name":"device_hardware","arguments":{"instance":"band10","action":"set","type":"acceleration","value":[0,0,1000]}}
```

安装和模块操作的成功结果用 `status` 表示进度。`skipped` 表示未发送，`accepted` 表示设备已接受，`confirmed` 表示已核对目标状态。出错时保留收到的回执和失败原因，详见[返回字段](../EMULATOR-MCP.md)。

查询无需 `diagnostics`、`runtime` 或 `online` 等来源选择参数。只读查询不发起配对、重连、唤醒或切换伴侣。部分信息不可用时保留已取得的结果，`issues` 按项目给出 `code` 和 `message`。需要内置伴侣的操作使用已有连接，断开后必须显式切回。混合查询和修改的工具不能整体标为只读，含破坏性操作的工具应在动作说明中写明影响范围。
