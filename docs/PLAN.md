# VelaLab 项目规划

VelaLab 让开发者和 AI 使用同一份工程和同一台模拟器。你可以在编辑器中修改页面，用命令行构建，让 AI 检查截图和日志，然后接手同一台设备继续调试。第一次使用请看[快速开始](GETTING-STARTED.md)。

## 当前进度

| 能力 | 已实现 | 实测范围 |
|---|---|---|
| 模拟器 | [14 款设备、55 个板型](DEVICES.md)，按需选择固件。虚拟蓝牙、屏幕、输入、只读控件树、[日志与调试](CLI.md#从快应用日志定位错误)和[传感器](SENSORS.md) | [155 种组合启动过原厂系统，145 种完成快应用操作验证](FIRMWARE_COVERAGE.md)。[国际版快应用限制](DEVICE-STABILITY.md)按机型与固件版本生效 |
| 调试 | 从固件日志读取快应用 Console 和 JS 异常，按次启动 GDB 与 NSH 串口 | 手环 9 Pro 与手环 10 读回 JS 异常栈，手环 9 Pro 在启动早期执行 NSH，并通过 GDB 读寄存器 |
| 工程与构建 | 在当前目录初始化三类工程，识别工程，检查和显式安装环境，独立构建，检查产物 | Windows 已构建 AIoT 快应用、Canopus C、Rust 与 C 混合模块、Lua 与 [GMF 表盘](../compilers/watchface/AUTHORING.md#gmf-wfdefjson)。Linux 已构建 AIoT 快应用和 Canopus 模块 |
| 部署 | 单台或多台安装、列表读回和状态确认 | BES 与玄戒均已运行自研表盘。四款手环通过公开 Manager 完成 Canopus 部署及激活，Windows 手环 10 验证了[喝水记录模块](CANOPUS.md#手环-10-的实测结果) |

[设备预设](DEVICES.md)列出机型和已知限制。表盘格式和 Canopus 模块的兼容范围请分别核对对应的[编译目标](../compilers/watchface/PROFILES.md)和[固件支持](CANOPUS-DEVELOPMENT.md#开发版与公开版的固件支持)。

## 开发者和 AI 如何协作

[Rust 库](RUST.md)按能力划分。项目识别、环境检查、工具安装、编译、部署和运行分别提供接口。**调用方决定操作顺序。** 例如，编译只返回产物，启动已安装的快应用只需要设备和包名。一键构建并运行由调用方显式组合，也可以把一次构建的产物分别部署到多台设备。

[CLI](../apps/cli/) 和 [模拟器 MCP](../apps/emulator-mcp/) 各自定义参数和输出，共用模拟器接口。CLI 通过[工程库](../crates/project/)调用[快应用构建适配](../compilers/quickapp/)、[Canopus 构建库](../compilers/canopus/)和[表盘编译器](../compilers/watchface/)。[模拟器](../emulator/)负责实例、安装和运行。每台运行中的设备由一个 `velalab-emulator` 进程管理，编译和检查产物无需启动该进程。

**VS Code 插件是面向开发者的完整工作环境。** 按 VS Code 原生工作区的每个根目录识别工程。当前文件所属的工作区文件夹决定构建哪个工程，多个入口可手动选择。提供环境检查与一键安装、创建项目、构建打包、选择设备、运行和调试。见[在 VS Code 中运行示例](QUICKAPP.md#在-vs-code-中运行示例)。

**Agent 直接阅读工程文件，用 CLI 构建，用模拟器 MCP 或 CLI 操作设备。** CLI 管理工具链、构建产物，也提供完整的模拟器命令。模拟器 MCP 返回结构化的设备状态、操作回执和截图。

[Python SDK](../sdk/python/README.md) 直接绑定 Rust，提供同步调用、异步操作和实时订阅。脚本可以接手同一台运行中的设备，反复验证一组操作或[模拟手机收发消息](../examples/quickapp/README.md#传个信)。

**文档和 Skills 分开维护。** [开发文档](../docs/)供人查阅，解释各类工程、命令、机型差异与限制。[Skills](../skills/) 按快应用、表盘、Canopus 和 VelaLab 工具分开，提供针对模型的语法、可构建示例和设备调试步骤。

**[VelaLab Emulator UI](DESKTOP.md) 是独立模拟器窗口。** 已用 Tauri 2、React 和 TypeScript 接入实例管理、实时画面、触摸和按键、设备状态以及可停靠的调试工具。按 [模拟器图形界面接口约定](RUST.md#模拟器图形界面接口约定)接入。实例列表使用 `Device`，窗口绑定一个 `Session`。底层实现的调整应保留窗口所用的公开接口和会话语义。

## 三类项目怎样构建和验证

| 项目 | 构建选择 | 在设备上验证 |
|---|---|---|
| Vela 快应用 | 保留官方 UX、JS、CSS、清单与签名结构。默认通过 [AIoT Toolkit](https://iot.mi.com/vela/quickapp/zh/tools/toolkit/start.html) 的 `VelaUxBuilder` 生成 RPK。自定义命令由工程显式指定。 | 安装后读回包名和版本，启动后查看实际页面、输入响应和日志。 |
| Canopus | 识别 `Canopus.toml`，根据机型和固件选择匹配的 SDK，用 [Canopus 工具链](https://abox.run/docs/canopus-dev/getting-started) 构建 `.canopus`。 | 先确认设备端的 Supervisor 或 Manager 正在运行且支持 CPC2，再验证模块安装、启用和状态读回。需要重启时明确提示。 |
| 表盘 | 选择[自主 Rust 编译器](../compilers/watchface/README.md)构建 [VWF（`.vwf`）](WATCHFACE-SOURCE.md)、`.fprj`、Vela XML 或 GMF 工程。Windows 上也可[导入并选择 EasyFace](CLI.md#easyface) 编译 `.fprj`。 | 读回 ID 和版本，核对当前表盘、画面、交互及数据刷新。 |

新工程用 `velalab.json` 声明类型。快应用默认共享按版本安装的 [Toolkit 和 JSC](BUILD.md#程序与数据目录)，无需 npm 工程。已有官方工程可以直接打开。只有显式指定时才使用外部工具或自定义命令，失败后直接报告错误。见[工程配置与构建](CLI.md#快应用工程)。

## 调试与稳定性

- 默认使用 [VelaLab 维护的 qemu-miwear](https://github.com/cciccicu/qemu-miwear) 和机型对应的原厂固件。每个实例的管理进程在固件就绪后自动连接虚拟蓝牙，开机校时一次，之后允许开发者手动设置时间。CLI、模拟器 MCP 和桌面端共享该连接与设备状态。
- 从宿主获取真实帧、设备日志、输入反馈和可用的只读控件信息，不在快应用里插入调试代码。串口输出和快应用 Console 分别读取。优先用输入法等控件密集页面验证流畅性与稳定性。
- 区分指令已发送、设备已接受、界面已变化。发生超时或崩溃时保留现场，允许从宿主查看日志和单独停止实例。不静默重试或重启。

## 平台选择

Windows x64 和 Linux x86_64 提供预编译核心。[macOS](BUILD.md#macos) 面向 Apple Silicon 和 Intel，已提供源码构建方式，尚未在 Mac 上实测。宿主和模拟器管理使用 Rust，直接从 OTA 创建开发设备。运行模拟器无需 Python、WSL2 或 Docker。自行编译 QEMU 时才需 Python，Windows 使用 MSYS2。

[Canopus](CANOPUS.md) 直接复用上游的清单、ELF 与打包库，由 [Canopus 编译器](../compilers/canopus/)调用本机工具。Windows 使用原生程序，无需 WSL2。模块运行还需匹配固件的 Manager 和 Supervisor。

## 后续重点

- 按机型和固件记录快应用、表盘和模块的实际运行情况。启动系统、安装成功和应用可以正常使用分别验证。
- 在三类工程中检查 VS Code、独立窗口和脚本能否接手同一台设备，保留现场并读到相同的日志。
- 用可运行的示例完善 Skills，优先补充实际开发时遇到的语法和设备差异。

[小米官方模拟器](OFFICIAL.md)提供独立的快应用调试入口。通用 SDK 镜像的结果不能替代目标机型的原厂固件验证。完整的 JavaScript 断点与单步调试暂未纳入计划。
