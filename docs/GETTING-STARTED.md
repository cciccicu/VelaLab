[VelaLab](../README.md) / [文档](README.md) / 快速开始

# 第一次使用 VelaLab

先安装 VelaLab，再创建一台小米手环 10。有了模拟器，就可以运行和修改快应用、安装表盘，或为指定固件开发 Canopus 模块。下面三个例子可以分开做。

[下载安装](#安装) · [创建设备](#创建小米手环-10) · [运行快应用](#运行第一个快应用) · [安装表盘](#给手环换张表盘) · [构建原生模块](#构建一个-canopus-模块) · [排查问题](#调试和关机)

## 安装

第一次用 Windows，建议下载**安装程序**并选「推荐安装」。已有 `.rpk` 或 `.face` 文件时，装好后直接[创建设备](#创建小米手环-10)，不用准备编译工具。

| 需要 | 下载与安装 |
| --- | --- |
| Windows x64 | [下载安装程序](https://github.com/cciccicu/VelaLab/releases/latest/download/VelaLab-Windows-x64-Setup.exe)。默认安装核心，可选桌面应用。检测到已安装的 VS Code 时，「推荐安装」会勾选 VelaLab 扩展。建议保留「将 VelaLab 加入当前用户的命令搜索路径」 |
| macOS | [Apple Silicon](https://github.com/cciccicu/VelaLab/releases/latest/download/VelaLab-macOS-arm64.tar.gz)。含核心和桌面应用，使用前先准备[运行依赖](#macos) |
| Linux x86_64 | Debian / Ubuntu 下载 [deb 安装包](https://github.com/cciccicu/VelaLab/releases/latest/download/VelaLab-Linux-x86_64.deb)（`sudo apt install ./VelaLab-Linux-x86_64.deb`，含核心、桌面端与图标）；其他发行版下载 [tar.gz 压缩包](https://github.com/cciccicu/VelaLab/releases/latest/download/VelaLab-Linux-x86_64.tar.gz)，或用下方脚本只装核心 |
| VS Code 扩展 | [下载 VSIX 0.3.11](https://github.com/cciccicu/VelaLab/releases/latest/download/velalab.vsix)。macOS、Linux 或 Windows 未检测到编辑器时，单独下载扩展，在 VS Code 1.106 或更新版本中打开「扩展 → … → 从 VSIX 安装」。Windows 双击文件可能打开 Visual Studio 的安装程序 |
| Python SDK | 下载 [Windows x64](https://github.com/cciccicu/VelaLab/releases/latest/download/velalab-0.4.3-cp310-abi3-win_amd64.whl)、[Linux x86_64](https://github.com/cciccicu/VelaLab/releases/latest/download/velalab-0.4.3-cp310-abi3-manylinux_2_28_x86_64.whl) 或 [macOS Apple Silicon](https://github.com/cciccicu/VelaLab/releases/latest/download/velalab-0.4.3-cp310-abi3-macosx_15_0_arm64.whl) 的 wheel，按 [SDK 安装说明](../sdk/python/README.md#安装)用运行脚本的 Python 安装 |
| AI 助手 | [下载 Skills](https://github.com/cciccicu/VelaLab/releases/latest/download/VelaLab-Skills.zip)，解压后按[接入说明](../skills/README.md#接入)选择要用的目录，另行[配置 MCP](EMULATOR-MCP.md#连接客户端) |

[VelaLab 0.4.3 Alpha](https://github.com/cciccicu/VelaLab/releases/latest) 供开发与测试使用。请在升级前备份重要数据，核心和扩展使用本页列出的配套版本。各文件的 SHA-256 见[校验清单](https://github.com/cciccicu/VelaLab/releases/latest/download/SHA256SUMS)。

### macOS

预编译包仅提供 Apple Silicon（M 系列芯片）版本，要求 macOS 15 或更高版本。QEMU 需要 Homebrew 提供的运行库，先在终端执行以下命令。

```sh
brew install glib pixman
```

将压缩包解压到固定目录，保留 `VelaLab Emulator UI.app`、`bin/` 和 `libexec/` 的相对位置。打开应用即可使用桌面端。要让终端和编辑器也能找到核心，请将该目录下的 `bin/` 加入 `PATH`。应用使用本地签名，未经 Apple 公证。

### 只安装核心组件

核心包含原厂固件模拟器、命令行、MCP 服务、VS Code 后端和表盘编译器。固件按需下载。用 AI 助手、命令行或 VS Code 调试都可以省去独立桌面窗口。

**Windows x64**　在 PowerShell 里执行[安装脚本](../site/install.ps1)。首次安装只选核心，升级沿用原有组件选择。

```powershell
irm https://velalab.ccicc.icu/install.ps1 | iex
```

**Linux x86_64 与 macOS**　[安装脚本](../site/install.sh)自动选择平台和架构，下载并校验预编译包。Linux 以 Debian 12 为基准，需要 curl、tar、sha256sum 以及 GLib、Pixman、zlib 和 libatomic。Mac 用户请先安装上面列出的运行库。

```sh
curl -fsSL https://velalab.ccicc.icu/install.sh | sh
```

### 确认安装

重新打开终端，执行 `velalab --version`。如果找不到命令，检查下面的目录是否在 `PATH` 里。

- Windows 默认安装在 `%LOCALAPPDATA%\Programs\VelaLab`，命令在其 `bin` 目录。
- Linux 和 macOS 脚本将程序放在 `~/.local/opt/velalab`，把命令链接到 `~/.local/bin`。需要时把 `export PATH="$HOME/.local/bin:$PATH"` 加到 shell 启动文件中。

若要从源码构建，请看[构建说明](BUILD.md)。使用 AI 助手时，先[配置 MCP](EMULATOR-MCP.md#连接客户端)，再按工程类型选择 [Skills](../skills/README.md)。

## 创建小米手环 10

窗口、VS Code 和命令行共用本机实例，**任选一种方式创建一次即可**。如果主要在编辑器里工作，可以直接走[在 VS Code 中运行示例](QUICKAPP.md#在-vs-code-中运行示例)这条路径。

### 用窗口创建设备

1. 打开 **VelaLab Emulator UI**，点左栏的 **+**，选择真机固件模拟器和「小米手环 10」。
2. 保留默认配置，点「创建设备」。第一次会下载该型号的原厂全量固件。已有完整 OTA 文件时，在「高级选项」里选择本地文件。
3. 选中设备，按旁边的电源按钮。默认设置会在首次开机时自动确认虚拟配对、跳过教程并请求切换到简体中文。
4. 看到表盘后，就可以把已有的安装包拖到设备画面上。快应用装好后，按 `Ctrl+3` 打开「应用与资源」并启动它。

窗口会自动分配一个实例标识。若接下来想改用命令行，执行 `velalab emulator list`，用列表中的标识（如 `device-1`）替换后文的 `band10`。

### 用命令行创建设备

```sh
velalab emulator create o66 band10 --debug-service enabled --setup zh_CN
velalab device band10 start --debug
velalab device band10 status
```

`o66` 是小米手环 10 的[机型代号](DEVICES.md)，`band10` 是这台虚拟设备的实例标识，后面的命令都用它。`--debug-service enabled` 启用设备端调试服务，`--setup zh_CN` 允许服务在首次开机时完成初始化。`--debug` 只对这次开机生效，供终端和固件调试使用。

`create` 只执行一次。下次直接用 `start`，应用和存档都会保留。想看看当前画面，执行 `velalab device band10 screenshot screen.png`，打开当前目录里的 `screen.png`。

## 运行第一个快应用

如果只做表盘，可以[直接跳到下一节](#给手环换张表盘)。首次准备快应用工具链需要 Node.js 和 npm。先运行 `velalab toolchain check quickapp`，如果提示尚未安装 Toolkit，执行 `velalab toolchain install quickapp`。同一套工具可以供多个工程使用。

在你平常放工程的目录打开终端。下面的命令会新建一个 `hello` 文件夹。

```sh
mkdir hello
cd hello
velalab init quickapp --id com.example.hello
velalab build
```

模板首页在 `src/pages/index/index.ux`，包名和版本在 `src/manifest.json`。按默认配置，这次构建会生成 `dist/com.example.hello.debug.1.0.rpk`。

**用窗口运行**，把这个 RPK 拖到手环上，确认安装，然后从「应用与资源」启动 `hello`。

**用命令行运行**，在刚才的 `hello` 目录执行以下命令。安装用文件路径，启动用包名。

```sh
velalab device band10 quickapp install dist/com.example.hello.debug.1.0.rpk
velalab device band10 quickapp launch com.example.hello
```

首页应该出现 **Hello Vela**。如果终端提示启动请求已入队，可以等页面出现后再截图，或在控件树中找这行字。

```sh
velalab device band10 widget-tree
velalab device band10 screenshot hello.png
```

### 改一行文字，看看效果

把 `src/pages/index/index.ux` 里的 `Hello Vela` 改成 `你好，手环`，保存后执行下面三条命令。构建成功后才继续安装。`restart` 只重启这个快应用。

```sh
velalab build
velalab device band10 quickapp install dist/com.example.hello.debug.1.0.rpk
velalab device band10 quickapp restart com.example.hello
```

接下来试试[计数器、专注钟和手机通信](../examples/quickapp/README.md)。三个例子都只用一页，先看 `index.ux` 就能了解交互。

已有官方工程时，在包含 `src/manifest.json` 的工程根目录直接执行 `velalab build`，跳过初始化。需要保留自己的构建脚本时，见[快应用工程配置](CLI.md#快应用工程)。

## 给手环换张表盘

另选一个空目录，在其中新建 `clock` 文件夹。表盘编译器随核心提供，无需安装快应用工具链。

```sh
mkdir clock
cd clock
velalab init watchface --target xmb10
velalab build
velalab device band10 watchface install dist/main.face
```

`xmb10` 是手环 10 的[表盘编译目标](../compilers/watchface/PROFILES.md)。打开 `main.vwf`，可以分别修改亮屏和息屏时钟。重新构建并安装即可更新同一张表盘。固件一般会自动切换，若仍显示旧表盘，执行 `velalab device band10 watchface list` 检查当前选中项。

想支持其他屏幕，可以看[同一份 VWF 如何编译出三种布局](WATCHFACE-SOURCE.md#一份表盘适配三种屏幕)和[表盘示例](../examples/watchface/README.md)。

## 构建一个 Canopus 模块

Canopus 模块使用设备的原生接口，构建时需要指定机型和固件版本。下面以小米手环 10 的 3.1.33 固件为例。构建模块不必先启动模拟器。

先执行 `velalab toolchain check canopus --language c`。如果还没装 C 开发工具，执行 `velalab toolchain install canopus --language c`。

在存放工程的目录执行以下命令。

```sh
mkdir taps
cd taps
velalab init canopus --template c-ui --id lab_taps --target xiaomi-band-10-3.1.33
velalab build
velalab inspect dist/lab_taps-0.1.0-xiaomi-band-10-3.1.33.canopus
```

在手环 10 的 3.1.33 开发实例上，首次自动初始化会预装开发版 Manager。在刚才的工程目录里执行以下命令，打开计分器，点「点击」查看次数变化。

```sh
velalab device band10 canopus dev develop .
velalab device band10 canopus dev open lab_taps
```

其他设备和固件见[首次部署和激活](CANOPUS-DEVELOPMENT.md#首次运行一个新模块)。

## 调试和关机

| 遇到的情况 | 先做什么 |
| --- | --- |
| 屏幕黑了 | 点窗口里的「唤醒」，或执行 `velalab device band10 wake` |
| 安装后没看到应用 | 在「应用与资源」中启动，或用 `velalab device band10 quickapp list` 核对包名 |
| 应用一打开就退出 | 按 `Ctrl+2` 查看快应用日志，或执行 `velalab device band10 logs --source quickapp -n 40` |
| 首次开机停在配对页 | 未启用自动初始化的设备需要[手动确认配对](BUILD.md#首次连接) |
| 终端里找不到窗口中的设备 | 核对 `velalab emulator list` 输出的目录，以及两端是否使用相同的 [VELALAB_HOME](BUILD.md#程序与数据目录) |

关闭图形窗口后设备仍会运行。结束调试时，按设备旁的电源按钮，或运行 `velalab device band10 stop`。
