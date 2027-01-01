[VelaLab](../README.md) / 文档

# VelaLab 文档

**第一次用？** 从[创建小米手环 10](GETTING-STARTED.md)开始。可以从运行第一个快应用、给手环换表盘或构建 Canopus 模块开始。

[安装与构建](BUILD.md) · [设备列表](DEVICES.md) · [命令行参考](CLI.md) · [示例工程](../examples/README.md) · [常见问题](#常见问题)

## 写一个作品

| 项目 | 从例子学 | 查细节 |
| --- | --- | --- |
| 快应用 | [在 VS Code 中调试专注钟](QUICKAPP.md) · [三个单页应用](../examples/quickapp/README.md) · [两页计数器](../skills/velalab-quickapp/references/tally.md) | [导入官方工程与发布签名](CLI.md#快应用工程) · [UX 语法](../skills/velalab-quickapp/references/ux.md) · [不同屏幕的布局](../skills/velalab-quickapp/references/screens.md) |
| 表盘 | [带息屏的时钟](../skills/velalab-watchface/references/dial.md) · [Flight](../examples/watchface/flight/) | [VWF 语法](WATCHFACE-SOURCE.md) · [编译目标](../compilers/watchface/PROFILES.md) · [FPRJ 等已有工程](../compilers/watchface/README.md) · [SVG](WATCHFACE-SOURCE.md#完整-svg) |
| Canopus | [C 和 Rust 计分器](../skills/velalab-canopus/references/score.md) · [Hydration](../examples/canopus/hydration/) | [环境和构建](CANOPUS.md) · [选固件、部署和激活](CANOPUS-DEVELOPMENT.md#首次运行一个新模块) · [公开版 Manager](CANOPUS-PUBLIC.md) |

## 在模拟器上调试

| 你想做的事 | 看这里 |
| --- | --- |
| 选机型，查看实机尺寸、圆角和固件限制 | [机型和屏幕](DEVICES.md) · [版本覆盖](FIRMWARE_COVERAGE.md) · [国际版限制](DEVICE-STABILITY.md) |
| 安装文件、放大屏幕、拖动面板 | [图形界面](DESKTOP.md) · [VS Code 扩展](../apps/vscode/README.md) |
| 找出哪个控件挡住了按钮，排查闪退 | [控件树、日志和终端](DESKTOP.md#调试工具) · [快应用日志](CLI.md#从快应用日志定位错误) · [应用退出与重启](APP_LIFECYCLE.md) |
| 模拟手机端，调试双向消息 | [Interconnect](CLI.md#调试-interconnect) · [虚拟伴侣](COMPANION_DEBUG.md) · [Python 实例](../sdk/python/examples/relay.py) |
| 改电量、输入传感器数据、设置时间 | [传感器与供电](SENSORS.md) · [系统设置](SYSTEM_SETTINGS.md) · [各机型设置清单](SETTINGS_CATALOG.md) |
| 复制设备、恢复出厂设置或离线取文件 | [存档和文件](OFFLINE.md) · [暂停与继续](PAUSE.md) · [固件缓存](FIRMWARE_CACHE.md) |
| 开启开发初始化、连接 NSH 或 GDB | [首次启动](DEVELOPMENT_SETUP.md) · [Guest Tools](GUEST_TOOLS.md) · [调试固件](CLI.md#调试固件) |

日常调试请用目标机型的原厂固件。需要快应用 Inspector 时，可以单独创建[小米官方模拟器](OFFICIAL.md)。详见[镜像差异](official/MATRIX.md)、[组件与内存检查](official/INSPECTOR.md)、[热更新](official/WATCH.md)和[回到原厂固件验证](official/PORTABILITY.md)。

## 写脚本或接入 AI

- **AI 助手**　[安装开发 Skills](../skills/README.md)，[接入 MCP](EMULATOR-MCP.md)，再看[从装包到检查页面的调用示例](EMULATOR-MCP.md#在模拟器上验证快应用)。
- **Python**　[安装 SDK](../sdk/python/README.md) · [API 参考](../sdk/python/API.md) · [同步、订阅与交互终端示例](../sdk/python/examples/)。
- **命令行与 Rust**　[在脚本中读取 JSON](CLI.md#脚本调用) · [从 Rust 调用工程库和模拟器](RUST.md)。

## 常见问题

**用安装包安装后，还要自己编译 QEMU 吗？**

不用。Windows 安装程序、macOS 归档和 Linux 核心包都包含 QEMU。快应用工具链在首次开发时另装，穿戴设备固件在创建设备时按型号获取。

**能编译表盘，为什么机型列表里找不到这台设备？**

[表盘编译目标](../compilers/watchface/PROFILES.md)与[模拟器预设](DEVICES.md)分别维护。比如小米手环 8 Pro 可以编译表盘，目前没有原厂固件模拟器预设。

**窗口关了，设备还在运行吗？**

关闭窗口会保留运行中的设备。用 `velalab emulator list` 查看状态。要关机，在窗口中按电源按钮，或执行 `velalab device band10 stop`，把 `band10` 换成自己的实例标识。

**快应用安装成功，为什么没看到页面？**

安装和启动是两步。从「应用与资源」启动应用。若应用立刻退出，先查看[快应用日志](CLI.md#从快应用日志定位错误)，再核对该[固件版本的限制](DEVICE-STABILITY.md)。

## 深入了解

[参与开发和源码目录](../CONTRIBUTING.md) · [设计原则](DESIGN.md) · [项目计划](PLAN.md) · [上游与补丁](../third_party/README.md)

选设备时可以对照[快应用固件支持](FIRMWARE_COVERAGE.md)、[表盘编译目标](../compilers/watchface/PROFILES.md)和 [Canopus 开发版兼容表](CANOPUS-DEVELOPMENT.md#开发版与公开版的固件支持)。
