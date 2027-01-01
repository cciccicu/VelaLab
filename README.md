<h1 align="center">
  <img src="site/assets/mark.svg" width="38" height="38" align="absmiddle" alt="">
  VelaLab
</h1>

<p align="center">
  <strong>AI 原生亲和的小米穿戴模拟器与一体化开发环境</strong><br>
  在电脑上运行小米手环和手表的原厂固件，开发 Vela 快应用、表盘和 Canopus 原生模块。
</p>

<p align="center">
  <strong><a href="https://github.com/cciccicu/VelaLab/releases/download/v0.3.2/VelaLab-0.3.2-Windows-x64-Setup.exe">下载 Windows x64 安装程序</a></strong> ·
  <strong><a href="https://github.com/cciccicu/VelaLab/releases/download/v0.3.2/VelaLab-0.3.2-Linux-x86_64.tar.gz">下载 Linux x86_64 核心包</a></strong> ·
  <strong><a href="https://github.com/cciccicu/VelaLab/releases/download/v0.3.2/velalab-0.3.7.vsix">VS Code 扩展</a></strong>
</p>

<p align="center">
  <a href="docs/GETTING-STARTED.md#安装">安装指南</a> ·
  <a href="docs/GETTING-STARTED.md#只安装核心组件">命令行安装</a> ·
  <a href="https://github.com/cciccicu/VelaLab/releases">全部版本</a> ·
  <a href="docs/DEVICES.md">支持机型</a> ·
  <a href="examples/README.md">示例工程</a> ·
  <a href="docs/README.md">文档</a> ·
  <a href="https://velalab.ccicc.icu/">官网</a>
</p>

VelaLab 的核心工具链可以独立完成工程构建、安装和调试。[命令行](docs/CLI.md)、[MCP](docs/EMULATOR-MCP.md) 和 [Python SDK](sdk/python/README.md) 都能直接控制模拟器。[VS Code 扩展](#在-vs-code-中开发)和[独立桌面窗口](#velalab-emulator-ui)可按需安装，各端共享运行中的设备和存档。

## 原厂固件模拟器

VelaLab 基于 QEMU 模拟穿戴设备的硬件，通过虚拟蓝牙伴侣连接原厂系统，无需实体手表或手机。目前支持 **[14 款设备、55 个板型](docs/DEVICES.md)**，覆盖小米手环、小米 Watch 和 REDMI Watch。

可以为同一机型创建多个实例，分别选择固件地区和版本，比较应用在不同系统上的表现。固件按需下载，也支持导入[本地全量 OTA](docs/FIRMWARE_CACHE.md#离线存档)。

- **设备与外设**　模拟触摸、按键和表冠，手动设置时间、亮屏或灭屏。可按机型[调整电量、GPS 坐标和加速度](docs/SENSORS.md)，或[将 WAV 送入麦克风并捕获播放音频](docs/SENSORS.md#麦克风和音频输出)。
- **蓝牙与手机通信**　内置[虚拟伴侣](docs/COMPANION_DEBUG.md)负责配对、安装和消息收发，支持通知与天气同步。可以用 [Python 模拟手机端](docs/DESKTOP.md#调试-interconnect-消息)，也可以让 [AstroBox 接管连接](docs/CLI.md#调试-interconnect)。
- **运行时调试**　读取实时画面、应用日志、控件树、设备文件和任务列表。通过 [Guest Tools](docs/GUEST_TOOLS.md) 打开交互式 NSH 终端，或使用[串口和 GDB 调试固件](docs/CLI.md#调试固件)。
- **实例管理**　支持[暂停与继续](docs/PAUSE.md)、[关机克隆和离线文件访问](docs/OFFLINE.md)。复制一台已完成配置的设备，可以在副本上复现问题，保留原来的应用数据。

[固件实测记录](docs/FIRMWARE_COVERAGE.md)覆盖 Linux 上启动过的 155 种板型与固件组合。其中 145 种通过了快应用安装、启动、交互、重启、停止和卸载验证。其余 10 种的限制已[逐项列出](docs/FIRMWARE_COVERAGE.md#已启动的受限组合)。

## AI 开发与自动化

从创建工程、编译安装到操作设备、检查页面和读取日志，整个过程都能在无图形界面的环境中完成。AI 助手可以直接读取应用画面，按控件文字定位按钮，再用页面变化或设备回执验证修改结果。

| 开发工具 | 用途 |
| --- | --- |
| [开发 Skills](skills/README.md) | 快应用、表盘、Canopus 和 VelaLab 各有独立的 Skill。按需读取语法、系统接口、机型差异和可运行示例 |
| [命令行](docs/CLI.md) | 管理工具链、构建工程、检查产物和控制模拟器。脚本可用 `--json` 读取结构化结果 |
| [MCP 服务](docs/EMULATOR-MCP.md#连接客户端) | 让助手直接操作设备、设置硬件输入、查看安装回执、等待页面变化并截图。支持 stdio 和 Streamable HTTP |
| [Python SDK](sdk/python/README.md) | 直接调用 Rust 模拟器库，支持同步调用、异步任务和事件订阅，适合自动化测试与手机端联调 |

## 图形界面

### 在 VS Code 中开发

[VS Code 扩展](apps/vscode/README.md)通过独立的 Rust 后端连接模拟器。编辑源码后可以直接构建、安装并运行，设备预览和调试面板可拖到侧栏或底部。

[![VS Code 中开发专注钟，左侧为运行中的设备与控件树，右侧为 REDMI Watch 5 eSIM 实时预览](docs/screens/vscode-focus.png)](docs/screens/vscode-focus.png?raw=true)

### VelaLab Emulator UI

[独立桌面窗口](docs/DESKTOP.md)可以管理多台设备，也可以直接连接由命令行、VS Code 或 AI 助手启动的实例。将安装包拖到设备画面上即可安装，调试时可在同一窗口调整硬件输入、查看日志和追踪手机通信。

[![VelaLab Emulator UI 运行小米手环 10 Pro 原厂表盘，右侧打开电量模拟面板](docs/screens/desktop-band10pro.png)](docs/screens/desktop-band10pro.png?raw=true)

## 快应用、表盘与原生模块

### Vela 快应用

可直接打开小米官方工程，也可以用 `velalab init quickapp` 创建精简工程。VelaLab 按版本管理小米 AIoT Toolkit，多个工程共用一套工具链，构建生成 `.rpk`。已有项目的自定义构建命令与发布签名见[构建配置](docs/CLI.md#快应用工程)。

[专注钟](docs/QUICKAPP.md)演示页面与计时逻辑。[传个信](examples/quickapp/README.md#传个信)通过 Interconnect 向[手机端 Python 脚本](examples/quickapp/ping/phone.py)发送消息，并在手环上显示收到的回复。[手机伴侣面板](docs/DESKTOP.md#调试-interconnect-消息)可以按包名查看双向通信记录。

### 表盘与 VWF 条件编译

[VWF](docs/WATCHFACE-SOURCE.md) 是为 AI 辅助创作设计的单文件表盘格式。布局、数据绑定、交互和息屏画面都写在文本里，支持自定义字体和[内联 SVG](docs/WATCHFACE-SOURCE.md#完整-svg)。内置 Rust 编译器也能直接编译 [FPRJ、Vela XML 和 GMF 工程](compilers/watchface/README.md)。

[Flight](examples/watchface/flight/Flight.vwf) 用一份源码适配三种屏幕。小时和分钟在手环 9 上分两行显示，在手环 10 Pro 和 Watch S5 上横排。编译器根据目标屏幕的形状和尺寸选择控件、应用样式，为每个目标生成独立的 `.face` 文件。

<p align="center">
  <a href="docs/screens/watchface/flight-n66.png"><img src="docs/screens/watchface/flight-n66.png" width="15%" alt="小米手环 9，时分分行显示"></a>
  &nbsp;&nbsp;&nbsp;
  <a href="docs/screens/watchface/flight-p67.png"><img src="docs/screens/watchface/flight-p67.png" width="27%" alt="小米手环 10 Pro，时分横排"></a>
  &nbsp;&nbsp;&nbsp;
  <a href="docs/screens/watchface/flight-p62.png"><img src="docs/screens/watchface/flight-p62.png" width="38%" alt="小米 Watch S5 46mm，圆屏布局"></a>
</p>

[查看条件编译源码与构建命令](docs/WATCHFACE-SOURCE.md#一份表盘适配三种屏幕) · [编译目标](compilers/watchface/PROFILES.md) · [表盘示例](examples/watchface/README.md)

### Canopus 原生模块

支持在 Windows 和 Linux 上用 C、Rust 或两者混合编写模块，构建为 `.canopus`。VelaLab 可以按实例固件匹配开发目标，检查设备端的 Manager 与 Supervisor，完成安装、激活和状态查询。部署前请核对[固件支持表](docs/CANOPUS-DEVELOPMENT.md#开发版与公开版的固件支持)。

[开发指南](docs/CANOPUS.md) · [喝水记录 · C](examples/canopus/hydration/) · [计分器 · Rust](examples/canopus/rally/)

## 平台与安装选项

Windows 安装程序可选装桌面端和 VS Code 扩展。Linux 预编译包包含核心组件，桌面端需[从源码构建](docs/BUILD.md#linux)。[macOS](docs/BUILD.md#macos) 提供 Apple Silicon 和 Intel 构建步骤，尚未在 Mac 上实测。Python SDK [单独安装](sdk/python/README.md#从源码构建与验证)。

核心组件包含模拟器、CLI、MCP 服务、编辑器后端和表盘编译器。

[安装与第一次开机](docs/GETTING-STARTED.md) · [构建 VelaLab](docs/BUILD.md) · [常见问题](docs/README.md#常见问题)

## 参与开发

欢迎[报告问题](https://github.com/cciccicu/VelaLab/issues)或[提交 Pull Request](https://github.com/cciccicu/VelaLab/pulls)。反馈设备兼容性问题时，请附上机型、固件版本、VelaLab 版本和复现步骤。

[贡献指南](CONTRIBUTING.md) · [源码目录](CONTRIBUTING.md#从哪里读代码) · [Rust 接口](docs/RUST.md) · [设计原则](docs/DESIGN.md)

## 致谢与许可

VWF 格式、Rust 表盘编译器、Guest Tools 和各端开发工具由 VelaLab 项目开发。感谢以下上游项目和社区维护者。

- 硬件模拟基于 AstralSight Studios 的 [qemu-miwear](https://github.com/AstralSightStudios/qemu-miwear)，改动维护在 [VelaLab 分支](https://github.com/cciccicu/qemu-miwear/tree/velalab)。
- 虚拟蓝牙伴侣使用 AstralSight Studios / AstroBox 团队的 [AstroBox 模块](third_party/README.md#astrobox)，配对数据格式参考 [Mirage](https://github.com/AstralSightStudios/Mirage)。
- 快应用构建使用小米 AIoT Toolkit，原生模块使用 [Canopus SDK](https://github.com/AstralSightStudios/Canopus)。[固件存档](https://github.com/cciccicu/VelaLab-Firmware)保留各版本的社区来源。

VelaLab 自有代码采用 [GNU Affero General Public License v3.0](LICENSE)（`AGPL-3.0-only`）。第三方代码、字体、素材和文档的来源与许可见[第三方说明](third_party/README.md)。
