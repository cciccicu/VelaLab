<p align="center">
  <img src="docs/assets/velalab.svg" width="72" alt="">
</p>

<h1 align="center">VelaLab</h1>

<p align="center">
  <strong>AI 原生亲和的小米穿戴模拟器与一体化开发环境</strong><br>
  在电脑上运行小米手环和手表的原厂固件，开发快应用、表盘和 Canopus 原生模块。
</p>

<p align="center">
  <a href="https://github.com/cciccicu/VelaLab/releases"><img src="https://img.shields.io/github/v/release/cciccicu/VelaLab?include_prereleases&amp;color=2563eb" alt="GitHub 发布版本"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-475569" alt="AGPL-3.0-only"></a>
</p>

<p align="center">
  <a href="https://velalab.ccicc.icu/">官网</a> ·
  <a href="https://github.com/cciccicu/VelaLab/releases"><strong>下载</strong></a> ·
  <a href="docs/GETTING-STARTED.md">快速开始</a> ·
  <a href="docs/DEVICES.md">支持的设备</a> ·
  <a href="examples/README.md">示例</a> ·
  <a href="docs/README.md">文档</a> ·
  <a href="CONTRIBUTING.md">参与开发</a>
</p>

<p align="center">
  <a href="examples/quickapp/ping/"><img src="docs/screens/o65m-ping.png" width="20%" alt="REDMI Watch 5 eSIM 上的快应用收到 Python 发来的 Pong"></a>
  &nbsp;&nbsp;&nbsp;
  <a href="examples/watchface/flight/Flight.vwf"><img src="docs/screens/watchface/flight-p62.png" width="24%" alt="小米 Watch S5 46mm 上的 Flight 表盘"></a>
  &nbsp;&nbsp;&nbsp;
  <a href="examples/canopus/hydration/"><img src="docs/screens/o66-hydration.png" width="10%" alt="小米手环 10 上的 Canopus 喝水记录模块"></a>
</p>
<p align="center">
  <sub>原厂固件模拟器截图 · <a href="examples/quickapp/README.md#传个信">快应用「传个信」</a> · <a href="examples/watchface/flight/">Flight 表盘</a> · <a href="examples/canopus/hydration/">Canopus 喝水记录</a></sub>
</p>

**你和 AI 助手可以操作同一台虚拟设备。** 在 VS Code 里改完页面，点「构建并运行」，就能在模拟器里试用。把遇到的问题交给助手，它可以通过 MCP 重现操作、读取日志，再对比修改前后的截图。整个过程无需连接实体手表或手机。

- **按机型和固件调试。** 在手环、方表和圆表上检查同一个快应用的排版，或用不同版本的固件复现问题。查看 [14 款设备的可选固件](docs/DEVICES.md)与[逐版实测结果](docs/FIRMWARE_COVERAGE.md)。
- **模拟设备输入。** 改变电量、加速度或 GPS 坐标，观察应用如何响应。可用输入取决于[机型和外设](docs/SENSORS.md)。
- **在电脑上调试手机通信。** 通过 Interconnect 让快应用与 [Python 脚本](examples/quickapp/ping/phone.py)收发消息。上图中「传个信」收到的 `Pong` 就来自这个脚本。
- **排查运行时问题。** 在[调试面板](docs/DESKTOP.md#调试工具)查看页面层级和应用日志，打开 NSH 终端，或[用 GDB 调试固件](docs/CLI.md#调试固件)。

## 安装

**图形界面**　在 [GitHub Releases](https://github.com/cciccicu/VelaLab/releases) 下载 Windows x64 安装程序，选择「推荐安装」即可使用 [VelaLab Emulator UI](docs/DESKTOP.md)。[VS Code 扩展](apps/vscode/README.md)可以单独勾选，无需安装图形界面。

**命令行安装**　以下脚本默认安装核心组件，包含模拟器、CLI、MCP 服务和表盘编译器。

**Windows x64 · PowerShell**

```powershell
irm https://velalab.ccicc.icu/install.ps1 | iex
```

**Linux x86_64 · Shell**

```sh
curl -fsSL https://velalab.ccicc.icu/install.sh | sh
```

安装后运行 `velalab --version`。[安装位置与依赖](docs/GETTING-STARTED.md#安装) · [PowerShell 脚本](site/install.ps1) · [Shell 脚本](site/install.sh)

Linux 图形界面需[从源码构建](docs/BUILD.md#linux)。[macOS](docs/BUILD.md#macos) 提供 Apple Silicon 和 Intel 的源码构建方式，尚未在 Mac 上实测。

## 启动第一台设备

打开 **VelaLab Emulator UI**，点左栏的 **＋**，选择「小米手环 10」并创建设备，随后点击电源键。也可以直接在终端完成这一步。

```sh
velalab emulator create xmb10 band10 --debug-service enabled --setup zh_CN
velalab device band10 start
velalab device band10 status
```

`xmb10` 代表小米手环 10，`band10` 是这台虚拟手环的实例标识。创建时会按需下载固件，首次开机会自动配对并设置中文。已在窗口里创建过设备？用 `velalab emulator list` 查到它的标识，替换下面的 `band10` 即可。

开机后，运行 `velalab device band10 screenshot screen.png` 就能在当前目录看到表盘截图。关掉窗口后设备会继续运行，结束调试时用 `velalab device band10 stop` 关机。

## 开发与示例

已有 `.rpk` 或 `.face` 文件可以直接拖到设备窗口。从源码开始时，在工程根目录执行 `velalab build`。快应用和 Canopus 需要先准备各自的工具链，表盘编译器已随核心安装。

| 工程 | 开发方式 | 从示例开始 |
| --- | --- | --- |
| [快应用](docs/GETTING-STARTED.md#运行第一个快应用) | 使用 UX、JavaScript 和 CSS。已有官方工程可以直接在根目录构建 `.rpk`。 | [计数器](examples/quickapp/tally/) · [专注钟](examples/quickapp/focus/) · [手机通信](examples/quickapp/ping/) |
| [表盘](docs/GETTING-STARTED.md#给手环换张表盘) | 用 [VWF](docs/WATCHFACE-SOURCE.md) 描述布局、动效和息屏画面，编译为 `.face`。也支持[已有 FPRJ 工程](compilers/watchface/README.md)。 | [同一份源码适配三种屏幕](examples/README.md#一份表盘三种屏幕) |
| [Canopus 原生模块](docs/CANOPUS.md) | 用 C 或 Rust 编写，按[目标固件](docs/CANOPUS-DEVELOPMENT.md)构建、安装和激活。 | [喝水记录](examples/canopus/hydration/) · [Rust 计分器](examples/canopus/rally/) |

> 日常调试建议使用原厂固件。需要快应用 Inspector 时，可另建[小米官方模拟器](docs/OFFICIAL.md)。它使用通用 SDK 镜像，仅支持快应用，系统接口和外设行为可能与目标机型不同。

## AI 开发与自动化

在 AI 编程助手中添加一个 **stdio** 类型的 MCP 服务，命令填 `velalab-mcp`，参数留空。再按项目类型安装 [VelaLab Skills](skills/README.md)，让助手按需查阅 UX 语法、VWF 格式或 Canopus 接口。

以仓库里的[「传个信」](examples/quickapp/README.md#传个信)为例，装好 [Python SDK](sdk/python/README.md) 后，可以把这个任务交给助手。

> 给「传个信」加个往返耗时显示，收到 Pong 时更新。用项目里的 phone.py 模拟手机，分别在小米手环 10 和 REDMI Watch 5 eSIM 上试一下，把收到回复后的截图给我。

助手通过终端执行 `velalab build`，再通过 [MCP 安装、启动和操作应用](docs/EMULATOR-MCP.md#在模拟器上验证快应用)。

也可以用 Python 直接控制模拟器。下面的脚本连接正在运行的 `band10`，等[入门快应用](docs/GETTING-STARTED.md#运行第一个快应用)显示首页后保存截图。

```python
from velalab import Host

session = Host().device("band10").session()
session.wait_for_widgets("Hello Vela", timeout=10)
session.screenshot("hello.png")
```

[Python 示例](sdk/python/examples/) · [命令行参考](docs/CLI.md) · [Rust 接口](docs/RUST.md)

## 参与开发

欢迎提交问题和 Pull Request。遇到设备兼容性问题，请在 [Issue](https://github.com/cciccicu/VelaLab/issues/new) 里注明机型、固件版本、VelaLab 版本和复现步骤。准备改代码时，可以先看[源码目录和贡献指南](CONTRIBUTING.md)、[构建说明](docs/BUILD.md)和[设计原则](docs/DESIGN.md)。

## 致谢与许可

VWF 格式、Rust 表盘编译器、Guest Tools 和各端开发工具由 VelaLab 项目开发。感谢以下上游项目和社区维护者。

- 硬件模拟基于 AstralSight Studios 的 [qemu-miwear](https://github.com/AstralSightStudios/qemu-miwear)，改动维护在 [VelaLab 分支](https://github.com/cciccicu/qemu-miwear/tree/velalab)。
- 虚拟蓝牙伴侣使用 AstralSight Studios / AstroBox 团队的 [AstroBox 模块](third_party/README.md#astrobox)，配对数据格式参考 [Mirage](https://github.com/AstralSightStudios/Mirage)。
- 快应用构建使用小米 AIoT Toolkit，原生模块使用 [Canopus SDK](https://github.com/AstralSightStudios/Canopus)。[固件存档](https://github.com/cciccicu/VelaLab-Firmware)保留各版本的社区来源。

VelaLab 自有代码采用 [GNU Affero General Public License v3.0](LICENSE)（`AGPL-3.0-only`）。第三方代码、字体、素材和文档的来源与许可见[第三方说明](third_party/README.md)。
