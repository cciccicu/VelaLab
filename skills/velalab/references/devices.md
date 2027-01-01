# 原厂固件与调试

## 准备连接

- 终端以 `velalab --help` 确认 CLI。本机安装版通常在程序 `bin` 目录。源码树 Windows 可用 `.\bin\velalab.exe`。无需启动桌面 UI。
- MCP 客户端可用 stdio 命令 `velalab-mcp`，没有参数。若当前上下文已连接，直接使用工具。另一种方式是单独运行 `velalab-mcp --http 17867`，客户端以 Streamable HTTP 连接 `http://127.0.0.1:17867/mcp`。需要跨客户端会话保留设备时可用独立服务或 CLI 启动。
- 设备列表不一致先对照两边进程的用户、程序版本和 `VELALAB_HOME`。Windows 默认数据目录为 `%LOCALAPPDATA%\velalab`，Linux 为 `$XDG_DATA_HOME/velalab`，未设通常用 `~/.local/share/velalab`。覆盖变量填绝对路径，非程序安装目录。

## 实例查询和权限

用 MCP 的 `emulator_instances` 或命令行 `velalab emulator list` 查找设备。后续操作使用列表中的实例标识。若设备读取失败，先查失败原因，避免重复创建同名实例。

- 列表为空或不完整时，先看 `velalab emulator list` 显示的实例目录和读取错误。沙箱可能重定向 `LOCALAPPDATA`。`VELALAB_HOME` 应指向宿主使用的数据目录，即 `instances` 的父目录。
- 只读查询无需创建锁文件或写存档。`velalab device lab10 status` 会分别报告管理进程连接失败和宿主资源统计失败。只有后者时，设备仍可正常调试。实时消息、输入、调试需要本机回环连接。原厂固件实例停止时无需写入存档。启动和重启会创建管理进程，它需要向实例目录写入运行记录和日志，子进程同样受沙箱限制。创建和修改配置也需要写入权限。遇到权限不足，报告失败步骤和路径，使用已连接且有权限的设备工具。
- 熄屏时先 `velalab device lab10 wake`，再检查控件或截图。不要为了防止息屏循环点按或改动用户设置。

## 新建或启动

先查 `emulator_instances/list`。有合适实例则复用其标识。新建时用 `emulator_models` 查标准版，传 `model` 查具体板型、固件和同系列 `variants`。创建时用代号。共享 AstroBox 资源 ID 选中标准版，显示名称不参与匹配。以下是用户需要中文自动初始化的独立开发实例示例。新建标识为 1–48 位 ASCII 字母、数字、短横或下划线，首位字母或数字，显示名另传。

```jsonl
{"name":"emulator_models","arguments":{"model":"n67","include_hardware":true}}
{"name":"emulator_instances","arguments":{"action":"create","instance":"lab9","model":"n67","version":"3.1.190","config":{"display_name":"手环 9 Pro 调试","debug_service":"enabled","development_setup":{"language":"zh_CN"}}}}
{"name":"device_lifecycle","arguments":{"instance":"lab9","action":"start","debug":true}}
{"name":"device_status","arguments":{"instance":"lab9"}}
```

`debug_service` 是保存的 Guest Tools 配置。`development_setup` 是开发初始化授权，控制初次虚拟配对、引导和语言。`debug:true` 是本次启动的调试端口。三者相互独立。读取设备设置或执行 NSH 需要服务和本次调试启动。普通实例按屏幕完成初始流程。不要为截图或普通构建重配已有设备。

```sh
velalab emulator list
velalab emulator presets n67
velalab emulator create n67@3.1.190 lab9 --debug-service enabled --setup zh_CN
velalab device lab9 start --debug
velalab device lab9 status --details
```

`create` 后设备关机。`start` 默认等待，`wait:false` 提前返回。超时后检查 `boot.state`，后台可能仍在启动。`running` 仅指进程。`ready` 后再检查配对和目标服务。`paused` 时设备不执行代码，`resume` 后继续。关机状态的 `session` 可能指上次运行。

## 控件、坐标与连续动作

- `device_widget_tree` 按 `text` 子串、`at:[x,y]` 或 `offset/limit` 查询。重名时对照父节点、边界和截图。`next_offset` 为下一页。节点 ID 限当次结果。`at` 查询页面逻辑坐标，不能替代点击。
- 等待已知目标用 `text` 加正数 `timeout_ms`。等任意变化用上次完整树的 `revision` 原样作为 `after`，同时指定文本时必须两者满足。`widget_pending` 常见于转场，`widget_timeout` 后查看当前树、屏幕、进程和日志。时间变化也能改变树，最终判断要看业务内容。
- `device_screenshot` 返回图片块和宽高，默认有形状遮罩。`raw:true` 返回矩形完整画布。用 CLI `velalab device lab9 screenshot screen.png` 才直接写到指定文件。若模型不能读图，用树和状态核实可访问的内容，保留 PNG 供视觉核对。
- 触控按当前截图实际像素。节点边界属于页面逻辑坐标，发生屏幕旋转时要先换算。图像、二维码、Lua 自绘等不能仅靠文本结果判断。

```jsonl
{"name":"device_interact","arguments":{"instance":"lab9","actions":[{"type":"wake"}]}}
{"name":"device_interact","arguments":{"instance":"lab9","actions":[{"type":"swipe","x":160,"y":340,"to_x":160,"to_y":120,"duration_ms":300},{"type":"delay","duration_ms":200}]}}
{"name":"device_widget_tree","arguments":{"instance":"lab9","offset":0,"limit":40}}
```

只有无需中途判断的动作才一次提交。`delay` 按宿主毫秒。`sent` 不含等待和未实际发出的唤醒。出错看 `failed_index` 和 `failed_delivery`。`unknown` 时先观察，按钮可能已生效。`device_set_time` 发送设备时刻，不加速时间。

## 错误排查

```jsonl
{"name":"device_logs","arguments":{"instance":"lab9","source":"quickapp","lines":60}}
{"name":"device_logs","arguments":{"instance":"lab9","source":"navigation","lines":30}}
{"name":"device_status","arguments":{"instance":"lab9","include":["tasks"],"storage":"/data"}}
```

- 原厂固件启用调试服务后默认调试常亮。`device_interact` 用 `{"type":"screen_off"}` 测试熄屏或 AOD，用 `{"type":"wake"}` 唤醒。`{"type":"keep_awake","enabled":false}` 恢复自动熄屏，重启后恢复默认。不会模拟按键。控件树报 `screen_off` 时先判断测试是否允许亮屏。
- 机型查询用 `query` 指定目标。控件树默认每页 40 个节点，优先用 `text` 筛选，需核对裁剪再加 `details:true`。一般日志先读 10–20 条，`contains` 筛消息，`tag` 精确匹配标签，在最近 500 条内筛选。`details:true` 附带任务、处理器和路径。
- 日志 `source` 可选 `quickapp/navigation/system`。省略取宿主机、伴侣与串口。按 `task` 和出现顺序关联，JS 栈在 `message` 中，INFO 也可能有异常。需要页面事件且开发初始化已授权时可用 `device_enable_app_events`。它会改变本次固件日志级别。
- 每次 1–500 条。`live:true` 才按相同来源用 `cursor` 续读。`gap` 表示衔接不确定，`truncated` 表示截断。`live:false` 是保存的日志，可能延迟。CLI 可用 `velalab device lab9 logs --source quickapp -n 60`。
- `instance_replaced`、`session_changed` 或 `boot_generation` 变化时重新读状态，弃用旧 PID、坐标和游标。启动失败先读 `boot.error` 和无来源日志。程序未响应时仍能读取宿主状态和故障，按需要停止指定实例，保留现场。
- CLI `velalab device lab9 widget-tree --details`、`wake`、`tap X Y`、`swipe X Y X2 Y2` 适合没有 MCP 的环境。其余语法用各子命令 `--help` 查询。
