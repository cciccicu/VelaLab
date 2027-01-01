---
name: velalab
description: 使用 VelaLab 构建小米 Vela 工程，在原厂固件模拟器上安装和调试快应用、表盘或 Canopus 模块。也适用于管理模拟器、排查工具链问题和用 Python 编写自动化脚本。
---

# VelaLab 工程与模拟器

构建工程用命令行，交互式调试可以直接用 MCP，自动化脚本则可以调用 Python SDK。三种方式都无需打开图形界面。

## 构建工程

在工程根目录执行 `velalab build`。成功后，终端会列出产物类型和路径，安装时直接使用这里的路径。构建失败时查看标准错误，避免误装 `dist/` 中的旧文件。

不确定工程入口时，运行 `velalab inspect .` 查看工程类型和入口文件。CLI 不递归查找子工程。目录下有多个表盘时，直接指定文件，例如 `velalab build clock.vwf`。

用 `velalab toolchain check --project .` 查看当前工程缺少的工具。尚未创建工程时，按类型查询，例如 `velalab toolchain check quickapp`。

新建项目和编写源码时，可以参考[快应用开发](../velalab-quickapp/SKILL.md)、[表盘开发](../velalab-watchface/SKILL.md)或 [Canopus 模块开发](../velalab-canopus/SKILL.md)。

直接看结果用默认输出。需要更多信息时，在支持的命令上加 `--details`。脚本解析结果时加 `--json`，它只改变格式。例如，脚本要读取调试端口就用 `velalab device lab10 status --details --json`。

## 连接模拟器

用 `emulator_instances` 查询已有实例，再用列表里的 `instance` 查询设备状态。下例中的实例标识是 `lab10`，每行是一次 MCP 调用。

```jsonl
{"name":"emulator_instances","arguments":{"action":"list"}}
{"name":"device_status","arguments":{"instance":"lab10"}}
```

在命令行里，依次运行 `velalab emulator list` 和 `velalab device lab10 status`。实例标识与显示名称是两个字段。若 CLI 和 MCP 列出的实例不同，检查两边的 `VELALAB_HOME` 是否一致。

`emulator_models` 默认列标准版。传 `{"model":"o66"}` 查固件和同系列板型。创建时用板型代号或 AstroBox 资源 ID，共用 ID 选标准版。已有设备关机时，用 `device_lifecycle` 的 `start` 操作启动。`running` 表示模拟器进程在运行。等 `boot.state` 变为 `ready`、蓝牙已连接后再安装资源。

**日常调试优先使用目标机型的原厂固件，不建议使用[官方模拟器](references/official.md)。** 官方模拟器只支持快应用，通用 SDK 镜像的系统接口和外设行为可能与目标设备不同。

## 安装与调试

安装快应用或表盘时，选择对应的工具，使用 `action: "install"`，并将 MCP 服务端可以访问的产物绝对路径传给 `path`。Canopus 的普通 `install` 只传包，不会启动开发版 Manager 或激活模块；新模块首次开发部署用 CLI 的 `canopus dev develop .`，或通过 `device_canopus` 传 `action: "development"` 与 `request.action: "develop"`。

| 产物 | MCP 工具 | 常用部署方式 | 安装后如何验证 |
|---|---|---|---|
| 快应用 | `device_quickapp` | `action: "install"` | 按包名启动，查看预期页面 |
| 表盘 | `device_watchface` | `action: "install"` | 核对当前选中的表盘 ID，观察时间或数据变化 |
| Canopus 模块 | `device_canopus` | 新模块首次开发用 `action: "development"`、`request.action: "develop"`；普通 `install` 只传包 | 检查模块是否已启用和激活，再验证实际功能 |

以计数器为例，先找到「记一次」按钮。下例假设当前显示 0 次，按钮中心位于截图的 `(106, 240)`。实际点击时，根据当前控件的 `bounds` 计算中心点，画面旋转或边缘被裁剪时再用 `device_screenshot` 核对位置。

```jsonl
{"name":"device_widget_tree","arguments":{"instance":"lab10","text":"记一次","timeout_ms":5000}}
{"name":"device_interact","arguments":{"instance":"lab10","actions":[{"type":"tap","x":106,"y":240}]}}
{"name":"device_widget_tree","arguments":{"instance":"lab10","text":"1 次","timeout_ms":5000}}
```

`sent` 只说明操作已发出。这里要等页面显示「1 次」，才能确认计数器处理了点击。若请求超时，先查页面和日志，避免重复执行已经生效的操作。

## Python 自动化

使用安装了 `velalab` 的 Python 解释器，直接连接运行中的实例。

```python
from velalab import Host

session = Host().device("lab10").session()
session.screenshot("screen.png")
```

模拟手机收发消息时使用 `session.interconnect`。详见 [Python 联调示例](references/python.md)和 [SDK 接口参考](references/python-api.md)。

## 参考文档

- [工程与安装](references/projects.md)介绍工具链选择、产物检查和版本更新。
- [设备与调试](references/devices.md)介绍实例创建、沙箱权限、屏幕操作、控件树和日志。
- [硬件与通信](references/peripherals.md)介绍传感器、音频、伴侣通信、文件和终端。
- [MCP 工具速查](references/tools.md)列出各工具的用途、操作和参数。
