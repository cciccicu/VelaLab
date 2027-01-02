<h1 align="center">
  <img src="site/assets/mark.svg" width="38" height="38" align="absmiddle" alt="">
  VelaLab
</h1>

<p align="center">
  <strong>AI 原生亲和的小米穿戴模拟器与一体化开发环境</strong>
</p>

<p align="center">
  <a href="https://velalab.ccicc.icu/">官网</a> ·
  <strong><a href="https://velalab.ccicc.icu/#download">下载 VelaLab 0.4.3 Alpha</a></strong> ·
  <a href="https://github.com/cciccicu/VelaLab/releases/latest">GitHub Release</a> ·
  <a href="docs/README.md">使用文档</a>
</p>

VelaLab 是一套开源的小米穿戴设备开发工具，支持 **Vela 快应用、表盘和 Canopus 原生模块**。模拟器在电脑上运行对应机型的原厂固件，内置虚拟手机伴侣，无需连接实体手环、手表或手机。

## 主要功能

- **AI 辅助开发**　AI 编程助手可以调用命令行构建工程，通过 MCP 安装应用、操作设备、截取画面和读取日志。
- **多版本测试**　可为同一机型创建多台虚拟设备，分别运行不同地区和版本的固件。每台设备独立保存应用、设置和数据。
- **设备调试**　支持触摸、滑动、按键和表冠操作。可检查控件布局、按应用筛选日志、浏览设备文件，也可使用交互式终端和 GDB。
- **硬件模拟**　可调整电量和系统时间，手动开关屏幕，测试息屏表盘。部分机型支持模拟 GPS、加速度、陀螺仪和音频输入输出。
- **手机联调**　支持通知、天气同步和 Interconnect 双向通信。可用 Python 脚本模拟手机端，也可连接 AstroBox 调试插件。

## 安装

**0.4.3 Alpha** 供开发和测试使用。功能和接口可能调整，升级前请备份重要数据。

VelaLab 核心包含模拟器、命令行、MCP 服务和表盘编译器。桌面端和 [VS Code 扩展](https://github.com/cciccicu/VelaLab/releases/latest/download/velalab.vsix) 均依赖核心，可分别安装。各端共用本机的设备和存档。

- **Windows x64**　运行[安装程序](https://github.com/cciccicu/VelaLab/releases/latest/download/VelaLab-Windows-x64-Setup.exe)，选择「推荐安装」即可使用桌面端。可选装 VS Code 扩展。
- **Linux x86_64**　Debian / Ubuntu 可下载 [deb 安装包](https://github.com/cciccicu/VelaLab/releases/latest/download/VelaLab-Linux-x86_64.deb)（含核心、桌面端和桌面图标，用 `sudo apt install ./VelaLab-Linux-x86_64.deb` 自动安装依赖）；其他发行版可下载 [tar.gz 压缩包](https://github.com/cciccicu/VelaLab/releases/latest/download/VelaLab-Linux-x86_64.tar.gz)。
- **macOS**　下载 [Apple Silicon](https://github.com/cciccicu/VelaLab/releases/latest/download/VelaLab-macOS-arm64.tar.gz) 版本（需 macOS 15 或更高版本）。按[安装说明](docs/GETTING-STARTED.md#macos)准备依赖，解压后保留桌面应用和配套目录。

<details>
<summary>通过命令行安装核心组件</summary>

Windows PowerShell

```powershell
irm https://velalab.ccicc.icu/install.ps1 | iex
```

Linux 和 macOS

```sh
curl -fsSL https://velalab.ccicc.icu/install.sh | sh
```

重新打开终端，运行 `velalab --version` 确认安装。

</details>

## 支持的设备

| 系列 | 型号 |
| --- | --- |
| 小米手环 | 9、9 Pro、10、10 Pro、11 |
| 小米 Watch | S3、S4、S4 41mm、S4 Sport、S5 41mm、S5 46mm |
| REDMI Watch | 5、6、7（实验性支持） |

创建设备时可以选择固件版本，部分型号还提供 NFC 版、eSIM 版或国际版。固件按需下载，也可导入本地完整固件包。部分国际版固件不支持第三方快应用。

## 快速开始

### 接入 AI 编程助手

在助手的 MCP 设置中添加本地服务，连接方式选择 `stdio`，启动命令填写 `velalab-mcp`，参数留空。连接后，助手可以直接创建、启动和操作模拟器，无需打开桌面端。

如果助手支持 [Skills](skills/README.md)，可[下载 Skills 压缩包](https://github.com/cciccicu/VelaLab/releases/latest/download/VelaLab-Skills.zip)，安装用于构建和调试的 `velalab`，再按项目类型选装快应用、表盘或 Canopus 开发指南。各指南均附有语法参考和示例。

### 在 VS Code 中开发

扩展需要 VS Code 1.106 或更高版本。单独下载扩展时，请先安装 VelaLab 核心，再在 VS Code 中选择「扩展 → … → 从 VSIX 安装」。

1. 打开工程根目录，或从命令面板选择「VelaLab: 新建工程…」。
2. 点击活动栏的 **VelaLab** 图标，在「设备」中选择或新建一台模拟器。
3. 点击编辑器右上角的「构建并运行」。首次构建会检查工具链。扩展会打开设备预览，并按工程类型启动快应用、切换表盘或激活模块。

[![VS Code 中开发专注钟，左侧为运行中的设备与控件树，右侧为 REDMI Watch 5 eSIM 实时预览](docs/screens/vscode-focus.png)](docs/screens/vscode-focus.png?raw=true)

### 在桌面端安装快应用和表盘

已有 `.rpk` 或 `.face` 文件时，无需安装编译工具。

1. 打开 **VelaLab Emulator UI**，点击左侧的 **＋**，选择「真机固件模拟器」、设备型号和固件版本。
2. 创建设备后，点击设备旁的电源按钮。默认设置下，首次开机会自动配对并将系统语言设为简体中文。
3. 看到表盘后，将安装包拖到设备画面上并确认安装。快应用可从「应用与资源」启动，表盘安装后通常会自动切换。

桌面端的安装百分比表示传输进度，达到 100% 后仍需等待设备回执。日志面板默认跟随 UART，开机过程中也可以切换到模拟器或蓝牙伴侣日志。Shell 来源记录当前窗口的 NSH 终端输出；固件内的系统、快应用和导航日志需要等调试服务就绪。

关闭窗口后设备仍会运行。需要关机时，点击设备旁的电源按钮。

[![VelaLab Emulator UI 运行小米手环 10 Pro 原厂表盘，右侧打开电量模拟面板](docs/screens/desktop-band10pro.png)](docs/screens/desktop-band10pro.png?raw=true)

### 命令行与自动化

已有工程可在根目录执行 `velalab build`。要新建快应用，先准备好 Node.js 和 npm，然后在空目录中执行以下命令。

```sh
velalab toolchain install quickapp
velalab init quickapp --id com.example.hello
velalab build
```

生成的 `.rpk` 文件位于 `dist/` 目录。快应用工具链只需安装一次，多个工程可以共用。

命令行和 [Python SDK](sdk/python/README.md) 都可以在无图形界面的环境中操作模拟器。Python SDK 需单独安装，支持等待页面变化、收发手机消息和保存截图。

## 工程与示例

| 工程类型 | 开发方式 | 构建要求 |
| --- | --- | --- |
| Vela 快应用 | 使用 UX、JavaScript 和 CSS 编写，可直接打开小米官方工程 | 首次安装快应用工具链需要 Node.js 和 npm |
| 表盘 | 支持 VWF、FPRJ、Vela XML 和 GMF 工程 | 默认使用内置表盘编译器 |
| Canopus 原生模块 | 支持 C、Rust 和混合开发 | 需要与目标机型和固件匹配的 Canopus SDK |

[示例工程](examples/README.md)包括专注钟、手机通信示例、多款表盘，以及用 C 和 Rust 编写的原生模块。

### 表盘条件编译

VWF 是 VelaLab 为 AI 辅助开发设计的单文件表盘格式。布局、数据绑定、交互和息屏样式都可以直接用文本描述，支持自定义字体和内联 SVG。编译器根据目标屏幕的形状和尺寸选择布局，为各机型生成独立的 `.face` 文件。

下面是同一份 Flight 表盘源码在三款设备上的效果。小时和分钟在小米手环 9 上分两行显示，在小米手环 10 Pro 和小米 Watch S5 46mm 上横向排列。

<p align="center">
  <a href="docs/screens/watchface/flight-n66.png"><img src="docs/screens/watchface/flight-n66.png" width="15%" alt="小米手环 9，时分分行显示"></a>
  &nbsp;&nbsp;&nbsp;
  <a href="docs/screens/watchface/flight-p67.png"><img src="docs/screens/watchface/flight-p67.png" width="27%" alt="小米手环 10 Pro，时分横排"></a>
  &nbsp;&nbsp;&nbsp;
  <a href="docs/screens/watchface/flight-p62.png"><img src="docs/screens/watchface/flight-p62.png" width="38%" alt="小米 Watch S5 46mm，圆屏布局"></a>
</p>

## 反馈与贡献

欢迎通过 [Issues](https://github.com/cciccicu/VelaLab/issues) 报告问题或提出建议。反馈设备兼容性问题时，请附上设备型号、固件版本、VelaLab 版本和复现步骤。参与开发请参阅[贡献指南](CONTRIBUTING.md)。

## 致谢与许可

模拟器基于 AstralSight Studios 的 qemu-miwear，虚拟手机伴侣使用 AstroBox 团队的模块，配对数据格式参考了 Mirage。快应用和原生模块分别使用小米 AIoT Toolkit 和 Canopus SDK 构建。感谢各上游项目及社区维护者。

VelaLab 自有代码采用 [GNU Affero General Public License v3.0](LICENSE)（`AGPL-3.0-only`）。第三方代码与资源的来源及许可见[第三方说明](third_party/README.md)。
