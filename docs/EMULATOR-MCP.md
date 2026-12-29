# VelaLab 模拟器 MCP

模拟器 MCP 提供 37 个工具，用来管理模拟器实例、操作设备和验证运行结果。它与同一台电脑上的 [VelaLab CLI](CLI.md) 共用实例，设备可以从任一端启动。工程源码和配置可直接阅读，构建和工具链管理使用 CLI。

通过 stdio 启动 `libexec/velalab-emulator-mcp`，Windows 上使用 `velalab-emulator-mcp.exe`。也可以运行 `velalab-emulator-mcp --http 17867`，连接本机的 `http://127.0.0.1:17867/mcp`。两种方式的服务标识（`serverInfo.name`）均为 `velalab-emulator-mcp`，提供相同的工具。启动和会话说明见[接入 AI](../README.md#接入-ai)。

## 在模拟器上验证快应用

以快应用模板工程 `C:/work/demo` 和小米手环 9 Pro 实例 `lab9` 为例。下面每个 JSON 对象都是一次独立的 `tools/call` 请求的 `params`。

### 选择实例

先用 `emulator_list_instances` 查看已有实例及其 `running` 状态。已有合适的实例时，沿用返回的 `instance`。需要创建新实例时，从 `emulator_list_presets` 选择设备代号作为 `preset`，再为它指定名称。

```json
{"name":"emulator_create_instance","arguments":{"preset":"n67","instance":"lab9"}}
```

新实例处于关机状态。启动时模拟器会自动连接并校时一次。未授权开发初始化时，首次配对用 `device_screenshot` 查看确认按钮位置，再通过 `device_input` 点击。可用 `device_status` 检查蓝牙连接。

```json
{"name":"device_start","arguments":{"instance":"lab9"}}
```

### 安装与启动

已有 RPK 时可直接安装。需要构建时，在终端运行下面的命令。构建无需启动模拟器。

```powershell
velalab build C:/work/demo
```

将 CLI 实际输出的文件路径传给 `device_install.path`。路径由模拟器 MCP 服务端解析，建议传服务端可读取的绝对路径。安装目标 `instances` 填正在运行的实例名称，即使只装一台，也使用数组。

```json
{"name":"device_install","arguments":{"instances":["lab9"],"path":"C:/work/demo/dist/com.example.demo.debug.1.0.rpk"}}
```

逐台检查 `devices[].result.confirmed` 和 `devices[].error`。安装不会启动应用。使用返回的 `artifact.package` 启动，也可以从 `quickapp_list` 获取已装应用的包名。

```json
{"name":"quickapp_launch","arguments":{"instance":"lab9","package":"com.example.demo"}}
```

### 确认页面

`sent:true` 表示已发送启动请求。可等待模板首页的文字出现，或调用 `device_screenshot` 查看实际画面。

```json
{"name":"device_widget_tree","arguments":{"instance":"lab9","text":"Hello Vela","timeout_ms":5000}}
```

## 实例与交互

| 工具 | 用途 |
|---|---|
| `emulator_list_presets` | 按可选的 `query` 查小米设备代号、默认及可选固件、屏幕和输入能力。`screen` 是像素宽高，`shape` 是 `pill`、`rounded_rect` 或 `round`，`corner_radius` 是[圆角半径](DEVICES.md#屏幕形状与遮罩)，单位为像素 |
| `emulator_list_instances` | `instances` 列出可读取的实例、运行状态和表盘资源目标。无法读取的实例单独放在 `issues`，每项给出 `instance` 和 `message` |
| `emulator_create_instance` | 传 `preset` 和新名称 `instance`。固件 `version` 可选。可用 `ota` 指定本地原厂全量固件，省略时使用缓存或按需下载。新实例不预装快应用 |
| `emulator_delete_instance` | 删除指定的已停机实例及存档。运行中会拒绝 |
| `device_start`、`device_restart`、`device_stop` | 启动和重启默认等固件就绪，可用 `wait:false` 提前返回。`timeout_seconds` 只限制本次等待，超时后管理进程继续启动和校时。停止和重启可用 `force:true` 处理失联实例 |
| `device_status` | 查询运行、屏幕、蓝牙和校时状态。排障时传 `diagnostics:true` 获取底层详情 |
| `device_faults` | 当前 CPU 状态、本次会话最后一次 QMP 复位 `last_reset` 和 UART 异常，停机后仍可查历史记录 |
| `device_logs` | 默认取串口、模拟器和蓝牙日志。传 `source:"quickapp"` 读 Console 和异常，`source:"navigation"` 读系统页面与快应用路由事件，`source:"system"` 读系统日志。默认 40 条，`lines` 支持 1 至 500 |
| `device_sensors` | 读回设备的模拟硬件输入 |
| `device_set_sensor` | 设置单项硬件输入。单位、范围与机型见[传感器](SENSORS.md) |
| `device_screenshot` | 返回实时 PNG 图片、保存路径、采集时间和尺寸。轮廓外默认透明，`raw: true` 返回完整画布 |
| `device_widget_tree` | 按 `text` 子串筛选，可用 `timeout_ms` 等待。`at:[x,y]` 在整页等待条件满足后，按裁剪矩形过滤节点。分页传 `offset` 和 `limit`，默认从 0 起取 100 项。下一页起点为 `next_offset` |
| `device_input` | 按顺序发送非空的 `actions` 数组。中断时检查 `sent` 和从 0 开始的 `failed_index`，避免重放已发出的输入 |
| `device_set_time` | 手动设置 `time`，支持 `09:30`、`2026-12-31 23:58:00` 和带偏移的 RFC 3339，按宿主机时区显示 |
| `device_install` | 传入 `path` 和 `instances`，自动选择快应用、表盘或 Canopus 安装方式 |

设备操作传 `instance`，只有安装用复数 `instances`。创建时的 `preset` 用小米代号，例如 `n67`。表盘目标取自 `watchface_target`，例如 `xmb9p`。Canopus 的完整固件目标来自 `canopus_info` 返回的 `target_id`。

两个列表的 `query` 忽略空白和英文大小写。完整代号或表盘目标精确匹配，机型名称按子串查找。例如 `n67` 只选这一预设，`手环 9 Pro` 或 `xmb9p` 能查到包括国际版在内的预设。实例列表也按实例名称查找，`issues` 只按名称筛选。省略时列出全部，无匹配返回空数组。

### 可选的设备端服务

[Guest Tools](GUEST_TOOLS.md) 按实例启用。以下两个调用在新实例上授权首次本机虚拟配对、校时和初始语言设置，并且仅在本次启动打开调试功能。等待式开发启动返回 `guest_preferences`，包含固件实际保存的语言、时区和引导状态。`device_status` 保持独立，不查询设备偏好。

```json
{"name":"emulator_create_instance","arguments":{"instance":"tools9","preset":"n66","version":"3.1.32","tools":"zh_CN"}}
```

```json
{"name":"device_start","arguments":{"instance":"tools9","debug":true}}
```

| 工具 | 参数与用法 |
|---|---|
| `guest_configure` | 已停机的 `instance`，`action` 为 `enable`、`disable` 或 `remove`。`enable` 可另加 `setup:"zh_CN"` 授权初始化。省略时仍手动确认 |
| `guest_diagnostics` | 查询固件、时钟、设备堆和宿主进程。可加 `tasks:true` 或 `storage:"/data"` |
| `guest_files` | `path` 用设备绝对路径，返回 `stat`。目录支持 `offset`、`limit` 分页，按 `next_offset` 继续 |
| `guest_transfer` | `direction` 为 `upload` 或 `download`。`path` 为设备路径，`local` 为服务端绝对路径。只有上传可选 `replace:true` |
| `guest_edit` | `action` 为 `mkdir`、`move` 或 `remove`，指定 `path`。移动时提供 `to`。不递归删除 |
| `guest_shell` | `command` 为单行 NSH 命令，需要 `debug:true` 启动。检查文本 `output`，命令错误可能由 NSH 写到这里。持续终端使用 CLI 或 Rust |

`guest_diagnostics` 返回的 `diagnostics.service` 含原生任务 CPU 和栈水位。`stack_in_extension` 依据实际栈地址和长度判断，无法确定时为 `null`。

`device_status` 的 `tools` 为本地配置，`diagnostics:true` 可以在已启用调试的 Tools 实例上取 `tools_gdb`。在线日志使用 `device_logs` 加 `source` 和 `online:true`。可选 `errors_only:true`。下次传回同一 `source` 的 `cursor`，留意 `gap` 和 `truncated`。`device_widget_tree` 的 `revision` 可作为下一次的 `after`，配合正的 `timeout_ms` 等待内容变化。读 `layer`、`properties` 和 `unclipped_bounds` 检查活动层和交互状态。

### 判断启动状态

`device_start`、`device_restart` 和 `device_status` 返回的 `running` 表示 QEMU 进程是否在运行。`boot.state` 为 `starting`、`ready` 或 `failed`。启动失败时查 `boot.error`。停机或管理进程未返回状态时，`boot` 和 `boot_generation` 为 `null`。

用 `device_status` 加 `diagnostics:true` 查看 `diagnostics.instance_id` 和 `diagnostics.session`。同名重建会更换实例 ID，重新启动会更换会话。同一会话中每次固件复位，`boot_generation` 加 1，旧的 `time_sent` 随之清空。固件就绪后再看 `bluetooth` 和 `clock_error` 判断连接与校时结果。

状态中的 `worker_error` 表示管理进程查询失败，`qmp_error` 表示 QEMU 状态查询失败。两者都包含 `code` 和 `message`。这时 `panel_visible:null` 表示屏幕状态未知。

### 输入和观察

配对按钮的位置以截图为准。下面的示例假设确认按钮位于设备坐标 `(248, 434)`。

```json
{"name":"device_input","arguments":{"instance":"lab9","actions":[{"type":"tap","x":248,"y":434}]}}
```

输入类型有 `wake`、`tap`、`swipe`、`button`、`crown`。滑动再传 `to_x`、`to_y`，实体键传 `button`，表冠传带方向的 `steps`。点按、滑动、按键支持 `duration_ms`。遇到需要判断画面变化的步骤时，先重新观察再决定下一次输入。控件坐标 `bounds` 按左、上、右、下排列，每次调用重新采样，节点 ID 仅在当次有效。

`device_screenshot` 和 `device_input` 使用同一套设备像素坐标，左上角为 `(0, 0)`。默认只允许触摸截图中的不透明区域。直线滑动只检查起点和终点，若任一端点越界，该动作不会发送。要操作屏幕轮廓外的画布，在工具参数中设置 `raw`，与 `instance` 同级。该设置仅对本次请求有效，触点仍须落在矩形画布内。

```jsonl
{"name":"device_screenshot","arguments":{"instance":"band10","raw":true}}
{"name":"device_input","arguments":{"instance":"band10","raw":true,"actions":[{"type":"tap","x":0,"y":0}]}}
```

截图结果中的 `raw` 表示是否保留完整画布。`path` 指向实例目录的 `screenshot.png`，后续截图会覆盖这个文件。

默认 `timeout_ms` 为 0，读一次，没找到时 `total` 为 0。设置正数时需提供非空 `text` 或上次完整树的 `revision` 作为 `after`，也可同时指定。等到内容变化并满足文本条件后使用该次采样结果分页。到期返回 `widget_timeout`，同时给出 `text` 和 `timeout_ms`。单次采样遇到尚在排版或树关系变化可返回 `widget_pending`。显式等待会在剩余时间内继续观察这类转场。无效地址、通信失败、会话更换和熄屏直接报告，不自动唤醒设备。

对刚刚出错的快应用调用 `device_logs`，例如 `{"instance":"band10","source":"quickapp","lines":80}`。响应包含日志文件路径和 `entries`，其中 `time` 是固件时间，`task` 为任务号，`level`、`tag` 在固件未提供时为空。多行异常栈保存在同一条 `message` 中。设备落盘有延迟，停机后仍可查询。详见[日志来源与调试限制](CLI.md#从快应用日志定位错误)。

## 已安装的内容

快应用、表盘和 Canopus 模块统一用 `device_install` 安装。切换表盘、启用或激活模块要单独调用相应工具。

| 工具 | 用途 |
|---|---|
| `quickapp_list`、`quickapp_launch`、`quickapp_uninstall` | 查看 `quickapps` 列表，按 `package` 启动或卸载。启动可指定 `page` |
| `watchface_list`、`watchface_select`、`watchface_uninstall` | 查看当前表盘，按完整 `id` 切换或卸载 |
| `quickapp_stop`、`quickapp_restart` | 通过 Guest Tools 核对 `package` 并正常退出。重启可指定 `page`，返回 `pid` |
| `quickapp_data` | `package` 指定已装包。`action` 默认为 `locate`，也可选 `export`、`import`、`clear`。前两种文件操作使用服务端 ZIP 绝对路径 `archive` |
| `canopus_status` | Guest Tools 读回 Manager 资源、模块文件及运行节点。无须 Supervisor 已经启动 |
| `canopus_info`、`canopus_list` | 查询 Supervisor 的目标和安全模式，或列出模块与实际状态 |
| `canopus_manage` | 传 `id` 和一项 `action`，可选 `enable`、`disable`、`activate`、`rollback`、`cancel_pending` |
| `canopus_uninstall` | 请求卸载指定 `id` 的模块，并读回结果 |

已启用服务时，给 `quickapp_list` 传 `runtime:true` 获取 PID、最后观测的生命周期和页面。`page_shown` 为当前任务栈顶页面最近的显示或隐藏事件，`null` 表示没有观察到。要确认内容已经绘制，用 `device_widget_tree` 或截图。`device_install` 可传 `if_changed:true` 在线核对 RPK 或表盘。检查 `devices[].result.verification` 的 `files`、`bytes` 和 `skipped`。相同内容跳过时没有新回执，`accepted` 为 `null`。

## 读取结果

- `tools/list` 为每个工具提供 `outputSchema`，描述成功时的 `structuredContent`。结果同时提供文本，截图另有 PNG 图片块。
- 工具执行失败时 `isError` 为 `true`，用 `error` 判断错误类型，`message` 用于展示。单台设备操作会带上 `instance`。例如 `{"error":"instance_not_found","instance":"lab9","message":"实例不存在"}`。
- 遇到 `instance_not_running` 时检查运行状态。`instance_replaced` 表示同名实例已重建，应重新选择目标。`session_changed` 表示复位或重启中断了操作，先查看新画面再决定是否继续输入。
- `busy` 表示设备正在处理同类操作，`timeout` 表示等待超时，`transport_failed` 表示管理进程通信失败。设备失联时仍可用 `device_logs` 读取日志。
- 多台安装部分失败时，顶层返回 `install_failed`，所有设备的回执仍保留。失败项的 `error` 和 `message` 给出具体原因，可能同时有 `result`。
- `sent` 或 `time_sent` 仅表明请求已发出。安装时区分 `accepted`、`confirmed` 和 `reboot_required`。详见[回执与故障](CLI.md#回执与故障)。
- 设备已接受安装、随后因复位等原因读回失败时，该项返回 `readback_failed`，并保留 `result.accepted:true` 和 `result.confirmed:false`。先查询设备现状再决定下一步。
