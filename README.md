<p align="center">
  <img src="docs/assets/velalab.svg" width="68" alt="">
</p>

<h1 align="center">VelaLab</h1>

<p align="center">
  <strong>AI 原生亲和的小米穿戴模拟器与一体化开发环境</strong>
</p>

<p align="center">
  <a href="https://github.com/cciccicu/VelaLab/releases"><img src="https://img.shields.io/github/v/release/cciccicu/VelaLab?include_prereleases&amp;color=2563eb" alt="GitHub 发布版本"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-475569" alt="AGPL-3.0-only"></a>
</p>

<p align="center">
  <a href="#安装"><strong>下载安装</strong></a> ·
  <a href="docs/GETTING-STARTED.md">快速开始</a> ·
  <a href="#让-ai-接手一台正在运行的设备">接入 AI</a> ·
  <a href="docs/DEVICES.md">支持的设备</a> ·
  <a href="examples/README.md">示例工程</a> ·
  <a href="docs/README.md">文档</a> ·
  <a href="https://velalab.ccicc.icu/">官网</a>
</p>

在电脑上运行小米手环和手表的**原厂固件**，开发 **Vela 快应用、表盘和 Canopus 原生模块**。选定机型和固件版本，就能在 VS Code 里改代码、构建、安装，直接操作旁边的手表。

**你和 AI 助手用的是同一台设备。** 遇到一个只在手环上出现的布局问题，可以把页面留在现场，让助手读取画面和日志、修改工程、重新装包。你可以随时接手，试试改过的按钮。

[![VS Code 中编辑专注钟，左侧是运行中的设备和页面控件，右侧是 REDMI Watch 5 eSIM 的实时画面](docs/screens/vscode-focus.png)](docs/QUICKAPP.md)

## 安装

| 平台 | 下载与安装 |
| --- | --- |
| Windows x64 | **[下载 Windows 安装程序](https://github.com/cciccicu/VelaLab/releases/download/v0.3.2/VelaLab-0.3.2-Windows-x64-Setup.exe)**，按需勾选独立窗口和 VS Code 扩展 |
| Linux x86_64 | **[下载 Linux 核心包](https://github.com/cciccicu/VelaLab/releases/download/v0.3.2/VelaLab-0.3.2-Linux-x86_64.tar.gz)**，或使用下面的脚本。图形界面可[从源码构建](docs/BUILD.md#linux) |
| macOS | [Apple Silicon 和 Intel 构建说明](docs/BUILD.md#macos)，尚未在 Mac 上实测 |
| VS Code | [下载扩展](https://github.com/cciccicu/VelaLab/releases/download/v0.3.2/velalab-0.3.7.vsix)，在扩展面板选择「从 VSIX 安装」。需要 VelaLab 核心和 VS Code 1.106 或更新版本 |

[全部版本](https://github.com/cciccicu/VelaLab/releases) · [安装目录与依赖](docs/GETTING-STARTED.md#安装) · [Python SDK 单独安装](sdk/python/README.md#从源码构建与验证)

只用终端、AI 助手或 VS Code 时，可以用脚本安装核心。核心已包含模拟器、命令行、MCP 服务、VS Code 后端和表盘编译器。固件在创建设备时按需下载。

**Windows · [PowerShell](site/install.ps1)**

```powershell
irm https://velalab.ccicc.icu/install.ps1 | iex
```

**Linux · [Shell](site/install.sh)**

```sh
curl -fsSL https://velalab.ccicc.icu/install.sh | sh
```

## 先跑起来

打开 **[VelaLab Emulator UI](docs/DESKTOP.md)**，点左栏的 **＋**，选择「真机固件模拟器」和「小米手环 10」，创建后按电源键。已有 `.rpk` 或 `.face` 文件可以直接拖到设备画面上。

也可以在终端里创建。下面的命令会创建小米手环 10，启用设备调试、自动配对和中文初始化，开机后保存一张截图。

```sh
velalab emulator create o66 band10 --debug-service enabled --setup zh_CN
velalab device band10 start
velalab device band10 screenshot screen.png
```

`o66` 是机型代号，`band10` 是你给这台设备取的标识。已有设备用 `velalab emulator list` 查标识即可。关掉窗口后设备仍在运行，用 `velalab device band10 stop` 关机。

| 想做什么 | 从这里开始 | 可以直接运行的工程 |
| --- | --- | --- |
| **快应用** | [在 VS Code 中改一个倒计时](docs/QUICKAPP.md) · [导入官方工程与发布签名](docs/CLI.md#快应用工程) | [计数器](examples/quickapp/tally/) · [专注钟](examples/quickapp/focus/) · [传个信](examples/quickapp/ping/) |
| **表盘** | [写一张带息屏的表盘](docs/GETTING-STARTED.md#给手环换张表盘) · [VWF 语法](docs/WATCHFACE-SOURCE.md) | [Flight 航线表盘](examples/watchface/flight/) · [世界时钟](examples/watchface/skies/) |
| **Canopus 原生模块** | [匹配固件和 SDK](docs/CANOPUS.md) · [安装和激活模块](docs/CANOPUS-DEVELOPMENT.md#首次运行一个新模块) | [C 喝水记录](examples/canopus/hydration/) · [Rust 计分器](examples/canopus/rally/) |

## 让 AI 接手一台正在运行的设备

把下面这段话交给能读写工程、执行命令并调用 MCP 的助手，就可以用仓库里的[专注钟](examples/quickapp/focus/)试一次。

> 把专注钟改成可以在 5 分钟和 25 分钟之间切换。分别在小米手环 10 和 REDMI Watch 5 eSIM 上试一下，确认切换时长、暂停和重置都能用，把两个屏幕上的效果给我看。

- **[Skills](skills/README.md)** 给助手提供工程写法、组件语法和示例。选通用的 `velalab` 和对应的快应用、表盘或 Canopus Skill，具体接口文档在用到时再读取。
- **[命令行](docs/CLI.md)** 负责创建工程、准备工具链、构建和检查产物。在工程根目录执行 `velalab build`，脚本可加 `--json` 读取产物路径。
- **[MCP](docs/EMULATOR-MCP.md#连接客户端)** 让助手安装应用、点击、滑动、改变硬件输入、读日志和截图。添加 stdio 服务时，命令填 `velalab-mcp`，参数留空。无需打开图形界面。
- **[Python SDK](sdk/python/README.md)** 直接调用 Rust 模拟器库。可以把反复验证的步骤写成脚本，也可以用异步接口订阅设备消息。

例如，打开「专注钟」后，用下面的脚本找到「开始」按钮，点击它，等标题变为「专注中」再保存截图。把 `redmi5` 换成自己的实例标识。

```python
from velalab import Host

session = Host().device("redmi5").session()
page = session.wait_for_widgets("开始", timeout=5)
start, = page.find_all("开始")
session.tap(*start.center)
session.wait_for_widgets("专注中", timeout=5)
session.screenshot("running.png")
```

## 在原厂固件上调试

同一个应用，在方表上能点到的按钮，放到手环底部就可能被圆角裁掉。即使是同款手表，不同地区固件提供的快应用服务也可能不同。

VelaLab 可以按型号、地区和版本创建相互独立的设备存档。目前收录 **[14 款设备、55 个板型](docs/DEVICES.md)**。在 Linux 上启动过的 **155 种板型与固件组合**中，145 种完成了快应用安装、启动、交互、重启、停止和卸载。[按版本查看实测结果和限制](docs/FIRMWARE_COVERAGE.md)。

[![VelaLab Emulator UI 中的专注钟、控件树和快应用日志](docs/screens/desktop-focus.jpg)](docs/DESKTOP.md)

| 调试任务 | 可以怎么做 |
| --- | --- |
| 页面错位、点不到按钮 | 在预览中右键点目标位置，对照[控件边界和实际屏幕](docs/DESKTOP.md#调试工具)。画面可以缩放，调试面板可以拖到右边或底部 |
| 应用一打开就退出 | 按任务筛选 [Console、页面导航和固件日志](docs/CLI.md#从快应用日志定位错误)，查看固件提供的 JS 异常栈 |
| 测试低电量、定位和传感器 | 在支持的机型上[设置电量、GPS 坐标、加速度等输入](docs/SENSORS.md)，也可给麦克风输入 WAV、捕获扬声器输出 |
| 测试息屏、时间和日期变化 | 调试时可保持亮屏，手动灭屏检查 AOD，或[设置设备时间](docs/CLI.md#设备设置和时制)验证跨日显示 |
| 重现一次故障 | [复制已关机的实例](docs/OFFLINE.md)，在副本上操作。运行中可以[暂停和继续](docs/PAUSE.md)，也可以[导出应用数据](docs/CLI.md#模拟器与设备) |
| 调试系统和原生代码 | 打开 [Guest Tools](docs/GUEST_TOOLS.md) 提供的交互式 NSH 终端，查看串口输出，或[用 GDB 调试固件](docs/CLI.md#调试固件) |

快应用需要 Inspector 或热更新时，也可单独创建[小米官方模拟器](docs/OFFICIAL.md)。它使用通用 SDK 镜像，不建议用它判断某款设备的系统接口和外设表现。

## 用 Python 模拟手机

[「传个信」](examples/quickapp/README.md#传个信)演示了最小的双向通信。手表通过 Interconnect 发送带序号的 `ping`，[手机端脚本](examples/quickapp/ping/phone.py)回传相同序号的 `pong`。改动协议时，可以用[消息记录](docs/CLI.md#调试-interconnect)查看两个方向的数据。先在 `band10` 上运行「传个信」，然后在仓库根目录启动脚本，点手表上的「发给手机」。

```sh
python examples/quickapp/ping/phone.py band10
```

[内置蓝牙伴侣](docs/COMPANION_DEBUG.md)还能发送通知、同步天气和模拟手机端应用断开。开发 AstroBox 插件时，可以让 [AstroBox 接管连接](docs/CLI.md#调试-interconnect)。

## 一份表盘源码，三种屏幕

[VWF](docs/WATCHFACE-SOURCE.md) 用一个文本文件描述表盘布局、数据绑定、交互和息屏画面，便于 AI 直接修改，也方便在 Git 中审阅。支持自定义字体和[完整 SVG](docs/WATCHFACE-SOURCE.md#完整-svg)。内置 Rust 编译器也能处理 [FPRJ、Vela XML 和 GMF 工程](compilers/watchface/README.md)。

[Flight](examples/watchface/flight/Flight.vwf) 在小米手环 9 上把时、分分成两行，在手环 10 Pro 和小米 Watch S5 46mm 上横排。编译时用 `media` 选择控件，用 `@media` 调整样式。每个目标生成自己的 `.face`，固件直接加载编译结果。

<p align="center">
  <a href="docs/screens/watchface/flight-n66.png"><img src="docs/screens/watchface/flight-n66.png" width="15%" alt="小米手环 9，时分分行显示"></a>
  &nbsp;&nbsp;&nbsp;
  <a href="docs/screens/watchface/flight-p67.png"><img src="docs/screens/watchface/flight-p67.png" width="27%" alt="小米手环 10 Pro，时分横排"></a>
  &nbsp;&nbsp;&nbsp;
  <a href="docs/screens/watchface/flight-p62.png"><img src="docs/screens/watchface/flight-p62.png" width="38%" alt="小米 Watch S5 46mm，圆屏布局"></a>
</p>

```xml
<text media="(min-width:300px)" class="clock">{hour24:D2}:{minute:D2}</text>
<text media="(shape:pill)" class="clock">{hour24:D2}</text>
<text media="(shape:pill)" class="clock minutes">{minute:D2}</text>
```

[按三个设备分别构建](docs/WATCHFACE-SOURCE.md#一份表盘适配三种屏幕) · [支持的编译目标](compilers/watchface/PROFILES.md) · [更多表盘示例](examples/watchface/README.md)

## 用 C 和 Rust 开发 Canopus 模块

[喝水记录](examples/canopus/hydration/)和[计分器](examples/canopus/rally/)分别展示了 C 和 Rust 的写法。可以在 Windows 和 Linux 直接构建 `.canopus` 包。部署前按[固件支持表](docs/CANOPUS-DEVELOPMENT.md#开发版与公开版的固件支持)选择目标，检查设备端的 Manager 和 Supervisor，再安装、激活并读回模块状态。

[开发第一个模块](docs/CANOPUS-DEVELOPMENT.md#首次运行一个新模块) · [使用公开版 Manager](docs/CANOPUS-PUBLIC.md) · [C 和 Rust 模板](skills/velalab-canopus/references/score.md)

## 参与开发

欢迎提交问题和 Pull Request。遇到设备兼容性问题，请在 [Issue](https://github.com/cciccicu/VelaLab/issues/new) 里注明机型、固件版本、VelaLab 版本和复现步骤。准备改代码时，可以先看[源码目录和贡献指南](CONTRIBUTING.md)、[构建说明](docs/BUILD.md)和[设计原则](docs/DESIGN.md)。

## 致谢与许可

VWF 格式、Rust 表盘编译器、Guest Tools 和各端开发工具由 VelaLab 项目开发。感谢以下上游项目和社区维护者。

- 硬件模拟基于 AstralSight Studios 的 [qemu-miwear](https://github.com/AstralSightStudios/qemu-miwear)，改动维护在 [VelaLab 分支](https://github.com/cciccicu/qemu-miwear/tree/velalab)。
- 虚拟蓝牙伴侣使用 AstralSight Studios / AstroBox 团队的 [AstroBox 模块](third_party/README.md#astrobox)，配对数据格式参考 [Mirage](https://github.com/AstralSightStudios/Mirage)。
- 快应用构建使用小米 AIoT Toolkit，原生模块使用 [Canopus SDK](https://github.com/AstralSightStudios/Canopus)。[固件存档](https://github.com/cciccicu/VelaLab-Firmware)保留各版本的社区来源。

VelaLab 自有代码采用 [GNU Affero General Public License v3.0](LICENSE)（`AGPL-3.0-only`）。第三方代码、字体、素材和文档的来源与许可见[第三方说明](third_party/README.md)。
