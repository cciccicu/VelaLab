# 官方 SDK 快应用镜像

**不建议使用官方模拟器进行日常调试。** 通用 SDK 镜像仅支持快应用，系统接口和外设行为可能与目标机型不同。优先选真机固件实例。明确需要官方环境或 Inspector 时，可用官方镜像查看快应用组件树和内存。两类设备分别列举。

## 选择镜像和设备

```jsonl
{"name":"official_emulator","arguments":{"action":"list"}}
{"name":"official_emulator","arguments":{"action":"presets"}}
```

已有设备按 `name` 复用。新建前按现场预设选择 `image`，包含镜像日期。下例仅在预设中存在时使用。形状是 `rect`、`circle` 或 `pill-shaped`，圆形宽高一致，`density` 是 SDK 支持的 DPI。通用镜像可选 `watch/band`，固定镜像使用自身约束。

```jsonl
{"name":"official_emulator","arguments":{"action":"create","name":"lab50","image":"vela-watch-5.0@20261106","screen":{"shape":"rect","width":336,"height":480,"density":340,"flavor":"band"}}}
{"name":"official_emulator","arguments":{"action":"start","name":"lab50"}}
{"name":"official_emulator","arguments":{"action":"status","name":"lab50"}}
```

无启动条件时检查快应用工具链、镜像和运行时是否可用。`start` 默认等待就绪。`wait:false` 后再查 `status`。快应用尚未启动时可能显示黑屏，先看进程状态和日志。

## 安装及调试启动

运行 `velalab build` 生成调试包。将路径和包名替换为当前产物。正常启动用 `launch`，需要 Inspector 时在安装后直接用 `inspect` 调试启动。CLI 的 `velalab inspect 文件.rpk` 仅检查本地包，两者含义不同。

```jsonl
{"name":"official_emulator","arguments":{"action":"install","name":"lab50","path":"C:/work/tally/dist/org.example.tally.debug.1.0.rpk"}}
{"name":"official_emulator","arguments":{"action":"inspect","name":"lab50","package":"org.example.tally"}}
{"name":"official_emulator","arguments":{"action":"tree","name":"lab50"}}
{"name":"official_emulator","arguments":{"action":"screenshot","name":"lab50"}}
{"name":"official_emulator","arguments":{"action":"heap","name":"lab50"}}
{"name":"official_emulator","arguments":{"action":"detach","name":"lab50"}}
```

- 成功结果位于 `structuredContent.result`。`tree` 是调试连接里的组件树。`screenshot` 另带 PNG。记录结果时说明镜像、尺寸、DPI、应用包和调试连接状态。
- `tap` 用 `x/y`，`swipe` 用 `from:[x,y]`、`to:[x,y]`，`press` 用 `key`。这里不传 `device_interact.actions`。`logs` 用 `limit` 和返回的 `cursor`，核对 `missed`。重启后重新取游标。
- `detach` 释放调试连接，`stop_app` 针对包名，`stop` 针对虚拟设备。4.0 PRE 不提供单独停应用。不要把退出 Inspector 当作已结束应用。
- CLI 入口是 `velalab official catalog`、`velalab official list`、`velalab official start lab50`。启动后是交互终端，在内输入 `install 绝对路径`、`run 包名`、`inspect 包名`、`tree` 等。4.0 通过 CLI 交互终端调试需启动时附加 `--debug`，MCP 的 start 没有这个参数。
