<h1 align="center">
  <img src="docs/assets/velalab.svg" width="56" alt=""><br>
  VelaLab
</h1>

<p align="center">
  <strong>在电脑上运行小米穿戴设备的原厂固件，开发快应用、表盘和 Canopus 模块。</strong>
</p>

<p align="center">
  <a href="https://velalab.ccicc.icu/">官网</a> ·
  <a href="https://github.com/cciccicu/VelaLab/releases">下载</a> ·
  <a href="docs/GETTING-STARTED.md"><strong>快速开始</strong></a> ·
  <a href="docs/DEVICES.md">支持的设备</a> ·
  <a href="examples/README.md">示例工程</a> ·
  <a href="docs/README.md">文档</a> ·
  <a href="CONTRIBUTING.md">参与开发</a>
</p>

<p align="center">
  <img src="docs/screens/watchface/flight-n66.png" width="13%" alt="小米手环 9 上的 Flight 表盘">
  &nbsp;&nbsp;
  <img src="docs/screens/watchface/flight-p67.png" width="23%" alt="小米手环 10 Pro 上的 Flight 表盘">
  &nbsp;&nbsp;
  <img src="docs/screens/watchface/flight-p62.png" width="33%" alt="小米 Watch S5 46mm 上的 Flight 表盘">
</p>
<p align="center">
  <sub>同一份 <a href="examples/watchface/flight/Flight.vwf">Flight 表盘源码</a>，分别在小米手环 9、手环 10 Pro 和 Watch S5 46mm 的原厂固件模拟器上运行。<a href="examples/watchface/">更多表盘示例</a></sub>
</p>

## 项目目标

VelaLab 是一套面向小米 Vela 的开发工具。选一款手环或手表，把刚编译的作品装进模拟器，就能检查文字有没有被圆角裁掉、表盘切到息屏时显示什么。调试手机通信时，可以用 Python 脚本扮演手机，和快应用收发消息。

| 想做什么 | 从这里开始 | 可以直接看的源码 |
| --- | --- | --- |
| **快应用** | 用 UX、JavaScript 和 CSS 写页面，使用小米 AIoT Toolkit 构建 `.rpk` | [计数器、专注钟和手机通信](examples/quickapp/README.md) |
| **表盘** | 用便于 AI 读写的 [VWF](docs/WATCHFACE-SOURCE.md) 描述布局、数据和动效，也能直接编译已有的 [FPRJ 工程](compilers/watchface/README.md) | [Flight 自适应表盘](examples/watchface/flight/) |
| **Canopus 模块** | 用 C 或 Rust 编写模块，按目标固件编译并通过 [Manager](docs/CANOPUS-DEVELOPMENT.md) 激活 | [Hydration 喝水记录](examples/canopus/hydration/) |

## 从哪里开始

从 [Releases](https://github.com/cciccicu/VelaLab/releases) 下载安装包。Windows 用户想用鼠标操作设备，安装时勾选 **VelaLab Emulator UI**。只需要模拟器、命令行和 MCP 服务，可以直接安装核心组件。

**Windows x64 · PowerShell**

```powershell
irm https://raw.githubusercontent.com/cciccicu/VelaLab/main/site/install.ps1 | iex
```

**Linux x86_64 · 终端**

```sh
curl -fsSL https://raw.githubusercontent.com/cciccicu/VelaLab/main/site/install.sh | sh
```

查看[安装目录和运行依赖](docs/GETTING-STARTED.md#安装)，或先阅读 [PowerShell 脚本](site/install.ps1)和 [Shell 脚本](site/install.sh)。

**从源码构建** 支持 [Windows x64](docs/BUILD.md#windows-宿主) 和 [Linux x86_64](docs/BUILD.md#linux)，两端都能运行图形界面。[macOS](docs/BUILD.md#macos) 已提供 Apple Silicon 和 Intel 构建入口，尚待在 Mac 上实测。

第一次用，建议先试试内置表盘编译器。在空目录打开终端，执行下面两条命令，无需下载固件。

```sh
velalab init watchface --target xmb10
velalab build
```

打开 `main.vwf` 就能改表盘。重新构建后，把 `dist/main.face` 拖到运行中的小米手环 10 模拟器上。没有图形界面也能[从命令行创建设备、安装并截图](docs/GETTING-STARTED.md#用命令行创建设备)。

- [运行第一个快应用](docs/GETTING-STARTED.md#运行第一个快应用) · [调试工具和快捷键](docs/DESKTOP.md#调试工具) · [VS Code 扩展](apps/vscode/README.md)
- [命令行参考](docs/CLI.md) · [Python SDK](sdk/python/README.md) · [Rust 接口](docs/RUST.md)

## 已确定的方向

- **按真实机型调试。** [14 款设备、55 个板型](docs/DEVICES.md)共有 155 种板型与固件组合。创建时按需获取对应的原厂全量固件。各版本支持的应用服务和外设有差异，选型前可以查[逐版实测](docs/FIRMWARE_COVERAGE.md)。
- **同一台设备，随时接手。** 从窗口开机，在终端装包，再用 Python 读取控件和截图。各工具共享实例，关掉窗口后设备可以继续运行。
- **保留原有工程。** 官方快应用可以直接在项目根目录构建。新项目只生成必要文件，项目专用设置写在 `velalab.json` 中。构建、安装和启动可以分开执行。

> [!NOTE]
> 日常开发推荐使用原厂固件模拟器。需要快应用 Inspector 时再选[小米官方模拟器](docs/OFFICIAL.md)。它使用通用 SDK 镜像，只支持快应用，系统接口和外设行为可能与目标手表不同。

## 接入 AI

在 MCP 客户端中添加命令 `velalab-mcp`（stdio，无参数）。AI 可以用 `velalab build` 编译，再通过 MCP 把作品装到你正在用的设备上，操作屏幕、查看日志并截图。

[安装开发 Skills](skills/README.md) · [配置 MCP 和查看调用示例](docs/EMULATOR-MCP.md) · [用 Python 编写自动化脚本](sdk/python/examples/)

## 致谢

VWF 格式、Rust 表盘编译器、Guest Tools 和各端开发工具由 VelaLab 项目开发。硬件模拟基于 AstralSight Studios 的 [qemu-miwear](https://github.com/AstralSightStudios/qemu-miwear)，相关改动维护在 [VelaLab 分支](https://github.com/cciccicu/qemu-miwear/tree/velalab)。虚拟蓝牙伴侣使用 [AstroBox 模块](third_party/README.md)，配对数据格式参考 [Mirage](https://github.com/AstralSightStudios/Mirage)。

快应用构建使用小米 AIoT Toolkit，原生模块使用 [Canopus SDK](https://github.com/AstralSightStudios/Canopus)。感谢上游开发者和社区固件存档维护者。

## 许可证

VelaLab 自有代码采用 [GNU Affero General Public License v3.0](LICENSE)（`AGPL-3.0-only`）。上游代码、字体、素材与引用文档的出处和许可信息见[第三方来源与说明](third_party/README.md)。
