# 构建与创建实例

要开发快应用、表盘或 Canopus 模块，可以直接[下载安装 VelaLab](GETTING-STARTED.md#安装)。从源码构建 VelaLab 时，请在仓库根目录运行构建脚本。

| 想做什么 | 从这里开始 |
| --- | --- |
| 在 Windows 上运行模拟器 | 在 MSYS2 UCRT64 中构建 [QEMU](#windows-qemu)，再用 PowerShell 构建 [Windows 宿主](#windows-宿主) |
| 在 Linux 或 macOS 上运行模拟器 | [Linux](#linux) 和 [macOS](#macos) 可以一次构建宿主和 QEMU。无桌面环境时可[只构建核心](#命令行与增量构建) |
| 在编辑器里调试 | [VS Code 插件](#vs-code-插件)使用独立后端，无需构建桌面窗口 |
| 运行自己的第一台设备 | [新建开发设备](#新建开发设备) · [选择固件](#选择固件) · [程序与数据目录](#程序与数据目录) |
| 构建或分发程序 | [Windows 安装程序](#windows-安装程序) · [GitHub Actions](#github-actions) · [本地联调 QEMU](#本地联调-qemu) |

## Windows 安装程序

运行 `VelaLab-版本-Windows-x64-Setup.exe`，默认安装到 `%LOCALAPPDATA%\Programs\VelaLab`，无需管理员权限。

- 核心组件包含命令行、自动化服务、完整模拟器、设备端调试工具和编辑器后端。设备固件在创建设备时选择。
- **VelaLab Emulator UI** 是可选的模拟器图形界面。开始菜单可以直接打开，也可以运行 `velalab-emulator-ui`。
- 安装程序可以为检测到的编辑器安装扩展。已打开的编辑器需要重新加载窗口。图形界面和编辑器扩展可以分别安装。
- 命令搜索路径只添加当前用户的 `bin` 目录。安装完成后重新打开终端。Python SDK 在所需的 Python 环境中另行安装，见 [Python SDK](../sdk/python/README.md)。

安装程序在 `HKEY_CURRENT_USER\Software\VelaLab` 登记 `InstallRoot`，从源码构建时另行登记 `DevelopmentRoot`。VS Code 和 Python 的显式路径优先。自动查找依次使用已安装的程序、命令搜索路径和本地开发版本。用 F5 调试扩展时使用当前源码目录。

自行制作安装程序时，先构建 [Windows QEMU](#windows-qemu)，按 [Windows 宿主](#windows-宿主)的说明准备图形界面构建环境，再装好 Inno Setup 7。运行 `.\scripts\build-installer.ps1` 会编译发布版并在 `dist/` 生成安装程序。若编译器不在命令搜索路径，传入 `-Compiler "完整路径\ISCC.exe"`。

## Windows 宿主

准备 PowerShell 7、Git、Rust 1.95 或更高版本的 MSVC 工具链及 Visual Studio C++ 构建工具。更新程序前先停止正在使用该程序的实例和模拟器 MCP 服务。

执行 `.\scripts\build.ps1` 可构建命令行、MCP 服务、模拟器宿主和 VS Code 后端。脚本会按 [AstroBox 模块清单](../third_party/astrobox/revisions.txt)准备源码和补丁，并按根目录的 `Cargo.lock` 构建 Rust 程序。要启动原厂固件，还需要[单独构建 QEMU](#windows-qemu)。各组件的源码位置见[上游依赖说明](../third_party/README.md)。

需要设备端调试或桌面窗口时，首次构建前先运行 `rustup target add thumbv7m-none-eabi`。然后按需选择下面一种构建方式。

**命令行或 VS Code 调试**　加上 `-Guest` 构建[设备端调试工具](GUEST_TOOLS.md)。

```powershell
.\scripts\build.ps1 -Guest
```

**独立桌面窗口**　构建 [VelaLab Emulator UI](DESKTOP.md) 还需 Node.js、npm 和 WebView2 Runtime。`-EmulatorUI` 会一起构建 Guest Tools，安装 `apps/desktop` 的前端依赖，再把前端资源嵌入 Windows 程序。

```powershell
.\scripts\build.ps1 -EmulatorUI
.\bin\velalab-emulator-ui.exe
```

## VS Code 插件

使用 VS Code 1.106 或更新版本。已有 VelaLab 核心时，[安装扩展](../apps/vscode/README.md#安装)后即可[运行快应用示例](QUICKAPP.md#在-vs-code-中运行示例)。

自行开发扩展时，先构建对应平台的宿主。脚本会生成 `libexec/velalab-vscode` 后端，Windows 文件名带 `.exe`。要读设备端实时日志或使用 NSH，Windows 构建加 `-Guest`，Linux 和 macOS 加 `--guest`。若已构建桌面窗口，设备端工具也已就绪。扩展前端的编译、F5 调试和 VSIX 打包见[从源码运行插件](../apps/vscode/README.md#从源码运行)。

## 程序与数据目录

从源码构建时，仓库根目录就是程序根目录。分发时保留 `bin/` 和 `libexec/` 的相对位置，只把 `bin/` 加入 PATH。Linux 和 macOS 程序名去掉 `.exe`。

| 程序相对路径 | 用途 |
|---|---|
| `bin/velalab.exe` | [命令行](CLI.md)，内置快应用构建适配、Canopus 构建逻辑和表盘编译器 |
| `bin/velalab-emulator-ui.exe` | 可选的 [VelaLab Emulator UI](DESKTOP.md)，可从终端运行 `velalab-emulator-ui` |
| `bin/velalab-mcp.exe` | [模拟器 MCP](EMULATOR-MCP.md)，默认使用 stdio，可加 `--http 17867` |
| `libexec/official/` | [官方 SDK 独立后端](OFFICIAL.md)及 Inspector，按需用 Node.js 启动 |
| `libexec/velalab-emulator.exe` | [模拟器管理进程](../emulator/src/main.rs)，每个运行中的实例独立启动一个 |
| `libexec/velalab-vscode.exe` | [VS Code 扩展后端](../apps/vscode/backend/)，扩展按需启动，通过 stdio 通信 |
| `libexec/qemu/` | QEMU、动态库与键盘映射，由管理进程启动 |
| `libexec/velalab-guest.elf` | 可选的[原生服务](../emulator/guest/main.rs)，跨机型共用 |

Windows 的用户数据根目录默认为 `%LOCALAPPDATA%\velalab`。Linux 使用 `$XDG_DATA_HOME/velalab`，通常为 `~/.local/share/velalab`。macOS 使用 `~/Library/Application Support/velalab`。设置 `VELALAB_HOME` 可用**绝对路径**指定整个数据根目录。CLI、模拟器图形界面、VS Code、MCP 和 Python SDK 使用同一个规则。

| 数据相对路径 | 内容 |
|---|---|
| `instances/<实例标识>/` | 设备镜像、配置、存档和每次运行的日志 |
| `cache/firmware/` | 按下载文件名缓存的完整 OTA |
| `toolchains/quickapp/<版本>/` | AIoT Toolkit 和 JSC |
| `toolchains/easyface/<文件版本>/` | Windows 上[本地导入的 EasyFace](CLI.md#easyface) 编译器及配套文件 |
| `toolchains/canopus/sdk/<版本>/` | [Canopus SDK](CANOPUS.md#工具来源与离线构建) 和固件目标定义 |
| `toolchains/canopus/llvm/<版本>/<平台>/`、`toolchains/canopus/rust/<版本>/<平台>/` | 按需安装的宿主编译工具，平台例如 `windows-x86_64` |

开发时在仓库根目录执行以下命令，当前终端启动的各个客户端就会使用独立的数据目录。

```powershell
$env:VELALAB_HOME = Join-Path $PWD '.local/home'
$env:PATH = "$(Join-Path $PWD 'bin');$env:PATH"
```

```bash
export VELALAB_HOME="$PWD/.local/home"
export PATH="$PWD/bin:$PATH"
```

从其他终端、IDE 或 MCP 客户端启动时，要为相应进程设置相同的 `VELALAB_HOME` 才能共用开发实例。未设置时使用默认用户目录，Debug 和 Release 都遵循这一规则。`velalab toolchain list` 显示当前目录下的受管版本。`VELALAB_QEMU` 可指定外部 QEMU。编译 VelaLab 自身的缓存和第三方源码仍保存在仓库的 `.local/`。

更新模拟器时请一起构建 QEMU、宿主和 Guest Tools。以下实例需要新版创建流程准备的镜像，使用旧存档时请另建实例，原存档不会自动改写。

- BES Watch S3、S4 系列、Watch S5 41mm、REDMI Watch 6 国内版与国际版、手环 10 Pro 从完整 OTA 提取独立的 `bes-gnss.bin`。手环 10 Pro 和 Watch S5 41mm 还会写入定位芯片的工厂信息。
- REDMI Watch 6 的两版固件还需要在 NOR 中写入音频处理器镜像。详见[硬件输入与实测](SENSORS.md)。

各平台的构建脚本默认与 Cargo 共用工作区根目录下的 `target/`。可用 `CARGO_TARGET_DIR` 统一指定其他位置。首次准备好 `.local/upstream/astrobox` 后，可以在 [Cargo 工作区](../Cargo.toml) 单独检查[模拟器库](../emulator/Cargo.toml)。

```powershell
cargo check --locked -p velalab-emulator --lib
```

[Python SDK](../sdk/python/README.md#从源码构建与验证) 是可选的 Cargo 工作区成员，不随宿主默认构建。Windows 使用 PowerShell 7.3+ 在已安装 maturin 的环境中运行 `.\scripts\build-python.ps1`，独立生成 `sdk/python/dist/` 下的 wheel。默认不上传。分发选项见 [SDK 构建与发布](../sdk/python/README.md#从源码构建与验证)。SDK 使用相同的模拟器库，连接设备需要相配套的宿主和 QEMU。

## Windows QEMU

在 MSYS2 UCRT64 终端进入项目根目录。构建需要 make、diffutils、Git 和 UCRT64 的 gcc、pkgconf、python、glib2、pixman、ninja、meson。生成的 Windows 程序运行时无需 Python 或 WSL。先停止正在使用本项目 QEMU 的实例，再执行以下命令。

```bash
bash scripts/build-qemu.sh
```

脚本将 [QEMU Fork](https://github.com/cciccicu/qemu-miwear) 的固定提交检出到 `.local/upstream/windows-qemu-<提交前缀>/`，构建 ARM 系统模拟器，再将程序和运行依赖放到 `libexec/qemu`。源码检出保持 LF。首次构建用到的 dtc、keycodemapdb、berkeley-softfloat-3 和 berkeley-testfloat-3 按 QEMU 的 `subprojects/*.wrap` 取对应提交。后两者使用同名 `packagefiles` 的构建文件。

## Linux

Linux x86_64 可构建核心和 VelaLab Emulator UI。准备 Rust 1.95 或更高版本。以 Debian 为例，在仓库根目录执行以下命令。

```bash
sudo apt install build-essential git ninja-build pkg-config python3-venv \
    libglib2.0-dev libpixman-1-dev zlib1g-dev libssl-dev
# 图形界面还需要 Node.js 和 npm（本地使用 Node.js 24）
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libxdo-dev
rustup target add thumbv7m-none-eabi
bash scripts/build-unix.sh --release --emulator-ui --fetch
./bin/velalab-emulator-ui
```

请在图形会话里启动窗口。文件选择和截图另存为需要桌面环境的 XDG Desktop Portal 后端，例如 `xdg-desktop-portal-gtk`。如果系统缺少中文字体，可安装 `fonts-noto-cjk`。无桌面的服务器可[只构建核心](#命令行与增量构建)。

## macOS

预编译包仅提供 Apple Silicon 版本；自行编译使用当前机器的原生架构（Apple Silicon 与 Intel Mac 均可）。可直接[下载配套的核心与桌面应用](GETTING-STARTED.md#macos)。自行编译时，先安装 Xcode Command Line Tools、Rust 1.95 或更高版本及 Homebrew，再执行以下命令。

```bash
brew install git make ninja pkgconf python glib pixman node
rustup target add thumbv7m-none-eabi
bash scripts/build-unix.sh --release --emulator-ui --fetch
open "VelaLab Emulator UI.app"
```

生成的 `.app` 使用本地签名，和 `bin/`、`libexec/` 放在同一目录。移动时请保留这三个条目的相对位置。也可以在终端运行 `./bin/velalab-emulator-ui`，让窗口继承当前终端的 PATH，方便调用外部调试器。

macOS 使用原厂固件和 QEMU。小米官方 SDK 镜像目前没有对应的宿主程序，窗口不会显示这个选项。快应用工具链里的 `darwin_aiotjsc` 是 Intel 程序，Apple Silicon 上使用它编译 JSC 需要 Rosetta 2。

## 命令行与增量构建

Linux 和 macOS 共用 [build-unix.sh](../scripts/build-unix.sh)。`--emulator-ui` 包含 Guest Tools。只需核心时可以省略图形界面的依赖。

```bash
# 只准备 Cargo 工作区依赖，不构建 QEMU
bash scripts/build-unix.sh --modules-only

# 命令行、MCP、模拟器、VS Code 后端和 Guest Tools
rustup target add thumbv7m-none-eabi
bash scripts/build-unix.sh --release --guest --fetch
./bin/velalab emulator presets

# 复用已有的 QEMU，更新图形界面和核心
bash scripts/build-unix.sh --release --emulator-ui --rust-only
```

不需要 Guest Tools 时可省略 `--guest` 和 ARM 目标安装步骤。省略 `--release` 使用开发配置。`JOBS` 控制并行度。切换到使用不同 QEMU 提交的分支后，重新执行带 `--fetch` 的构建命令。

如需检查 Guest Tools 的位置无关性，运行 `bash scripts/test-guest-rom.sh`。脚本分别按两个 ROM 窗口链接同一份源码，比较可执行字节。设备程序只依赖 Rust `core`，无需 Vela SDK、Canopus 或额外的 ARM 链接器。改动共用的 ABI 或协议后请一起重编宿主和设备程序。

### 指定板型验证固件

所有板型使用同一构建。用 `velalab emulator presets --details` 查板型和版本。运行固件验证示例前，准备匹配的 QEMU、Guest Tools 与 AstroBox 源码。

```bash
cargo build --locked -p velalab-emulator --release --bin velalab-emulator --example guest_matrix
```

把编译出的 `release/velalab-emulator` 用作**独立测试目录**中 `libexec/velalab-emulator`，与配套的 `libexec/qemu` 和 `libexec/velalab-guest.elf` 一同使用。在该目录运行 `release/examples/guest_matrix`，显式指定板型与版本。按固件查看[已知限制](FIRMWARE_COVERAGE.md#已启动的受限组合)。

## 本地联调 QEMU

各平台共用 [QEMU 版本文件](../third_party/qemu/source.sh)。默认构建按提交缓存源码，Fork 上有新提交时仍使用指定版本。改动硬件模型时可直接编译本地工作树，包括尚未提交的修改。路径相对执行命令时的目录，避免空格和冒号。

```bash
# 在 VelaLab 根目录执行。已有 Fork 工作树时直接使用它的路径。
git -c core.autocrlf=false clone -b velalab https://github.com/cciccicu/qemu-miwear.git ../qemu-miwear

# Windows，MSYS2 UCRT64
bash scripts/build-qemu.sh --qemu-source ../qemu-miwear

# Linux 和 macOS
bash scripts/build-unix.sh --release --guest --qemu-source ../qemu-miwear
```

这两条构建命令都使用指定工作树的 `build/` 做增量编译，不切换提交。Linux 和 macOS 首次配置本地源码时由 QEMU 准备所需子项目。只想试用已编译的程序时，设置 `VELALAB_QEMU` 指向可执行文件即可。

联调通过后先把硬件改动推到 Fork，再更新 VelaLab 中的 `qemu_rev`。Unix 构建脚本的 `--qemu-archives` 使用同一提交生成的 `qemu-miwear.tar.gz` 和四份子项目归档。在 Fork 根目录按[版本文件](../third_party/qemu/source.sh)中的命令生成对应的 `qemu_archive_sha256`。

## 新建开发设备

从[预设表](DEVICES.md)中找到机型代号。下面给手环 10（`o66`）创建一台标识为 `dev10` 的设备。显示名称可以通过 `--display-name "小米手环 10"` 单独设置。运行[入门示例](GETTING-STARTED.md)时，记得把 `band10` 换成 `dev10`。

```powershell
.\bin\velalab.exe emulator create o66 dev10 --debug-service enabled --setup zh_CN
.\bin\velalab.exe device dev10 start
```

`emulator create` 从原厂全量 OTA 生成独立的设备镜像和本地虚拟伴侣配置。创建后设备保持关机。`device dev10 start` 默认等待固件就绪，分别检查原厂系统服务与蓝牙是否可连接。[服务检查](DEVELOPMENT_SETUP.md#系统启动与画面)不要求亮屏。读取画面时另行检查首帧和面板。超时会保留进程和日志。加 `--no-wait` 可提前返回，后台仍会检查开机状态。上例需要构建 Guest Tools。需要手动配对时可省略 `--setup zh_CN`，未构建设备端工具时同时省略 `--debug-service enabled`。手动流程见[首次连接](#首次连接)。

### 选择固件

`emulator create <预设[@版本]> <实例标识>` 省略版本时，使用 `emulator presets` 中该板型的默认固件。CLI 也接受 [AstroBox 资源 ID](DEVICES.md#astrobox-资源-id) 作为预设别名。例如，以下两条命令分别用手环 11 的标准版和 NFC 版创建不同实例，固件都指定为 4.100.211。

```powershell
.\bin\velalab.exe emulator create xmb11@4.100.211 band11
.\bin\velalab.exe emulator create q66nfc@4.100.211 band11nfc
```

默认先在用户数据目录的 `cache/firmware/` 查找对应文件。缺少时由模拟器核心通过 HTTPS 流式下载预设指定的完整 OTA，使用系统代理设置。固件成功导入后，按下载地址末尾的文件名缓存。已有全量包时用 `--ota` 直接读取本地文件，不联网。指定版本须与包内版本匹配。

```powershell
$ota = 'D:\Firmware\miwear.watch.o66cn_v3.1.33_full_1426746f.bin'
.\bin\velalab.exe emulator create o66nfc@3.1.33 dev10nfc --ota $ota
```

小米手环 12（`r66`、`r66nfc`、`r66tc`）的 5.100.002、5.100.005、5.100.007 和 5.100.013 仅支持本地导入原厂全量 OTA，不提供在线下载，也不会读取或写入固件缓存。创建时必须用 `--ota` 指定本地文件，否则会直接报错：

```powershell
.\bin\velalab.exe emulator create r66@5.100.013 lab12 --ota 'D:\Firmware\df96460aa56bc957df15141dafd29376_upd_miwear.watch.r66tc.bin'
```

手环 10 普通版和 NFC 版共用该版本的固件。预设决定具体机型。VelaLab 按内容识别索引式 OTA 或 ZIP，保留原始文件。每台实例单独保存镜像和日志。

| 机型 | 读取的数据 | 每个实例的可写镜像 |
|---|---|---|
| 手环 9、10 | ZIP 中的 `ota.json` 和 `main_res` 文件 | 8 MiB NOR、YAFFS2 NAND |
| 手环 9 Pro | 索引式全量包的 AP 和系统文件 | 8 MiB NOR，`0x7C000` 处写入 SER_FLASH，YAFFS2 NAND |
| 手环 10 Pro、11、12、REDMI Watch 6 | ZIP 中的 `vela_resource.bin`，Watch 6 还要加载 `vela_sensor.bin` | 16 MiB NOR、ROMFS 资源分区所在的 NAND |
| Watch S5 41mm | AP、TEE、传感器固件及分区镜像 | 传感器 NOR、GPT eMMC |
| Watch S3 / S4 系列的 BES 机型 | 固件内的 AP、资源和板级分区 | 按各机型配置初始化 eMMC 和数据分区 |
| 玄戒 T1 | AP、TEE、分区布局与外设数据 | eMMC 与独立的非易失状态 |

采用 YAFFS2 的实例按机型保留数据页和备用区。部分手表首次挂载时由固件初始化可写分区，等待时间较长。存储及启动参数可通过 [Rust 接口](RUST.md#实例管理)查看。

### 新实例的快应用

新实例不预装快应用。系统设置、运动、健康等原生功能保留。需要的快应用可用 `velalab device 实例标识 quickapp install 文件.rpk` 单独安装，重启后保留。

创建时在新实例的用户数据中写入当前固件的快应用扫描版本。固件不会把内置 RPK 当作升级内容重新安装。原始 OTA、只读资源分区和已有实例的数据保持不变。

### 首次连接

固件就绪后模拟器自动连接虚拟蓝牙。普通实例的 `start` 无需等到配对完成即可返回。在首次使用的实例上，查看截图，核对 AstroBox 的配对请求并点勾。若创建时或停机后用 `emulator config <实例标识>` 指定了 `--debug-service enabled --setup zh_CN`，则已授权本实例的开发初始化。此时管理进程会确认识别到的首次虚拟配对框。默认的 `start` 还会核对原生应答，在校时后读回固件保存的语言和时区。仅首次虚拟配对时发送初始语言，之后开机保留设备上的语言设置。新实例只传 `--debug-service enabled` 时保留手动确认。停用后再启用会保留之前的初始化设置，可用 `--clear-setup` 取消授权。

```powershell
.\bin\velalab.exe device dev10 screenshot pair.png
```

仅当手环 10 的截图中确认按钮位于 `(106, 474)` 时使用以下坐标。其他设备以截图为准，例如 [10 Pro 的确认框](screens/p67-pair.png)。

```powershell
.\bin\velalab.exe device dev10 tap 106 474 --duration 110
```

模拟器在每次开机连接成功后按宿主机时间和时区自动校时一次。用 `status` 查看连接及校时结果。不同客户端复用该实例的虚拟蓝牙连接，关机后保留配对状态。

```powershell
.\bin\velalab.exe device dev10 status
.\bin\velalab.exe device dev10 quickapp list
.\bin\velalab.exe device dev10 stop
```

## GitHub Actions

### 制作发行包

在 [Actions → 正式出包](https://github.com/cciccicu/VelaLab/actions/workflows/release.yml) 选择 **Run workflow**。默认只构建候选包，不会公开发布。仅构建时可以单独勾选 macOS。

要一次完成正式发布，请选择 `main`，勾选「出包成功后发布为 Latest 并更新官网」。工作流会自动包含 macOS Apple Silicon。

发布前请在同一次提交中准备好版本号和 [版本说明](releases/)。文件名为 `docs/releases/<版本>.md`，一级标题用作 GitHub Release 标题，正文作为发布说明。官网和文档使用 `releases/latest/download/` 下的固定附件名。Python wheel 需要保留版本号和平台标记，升级版本时一并更新文件名。

构建成功后，工作流会自动校验文件，将 Git 标签指向构建提交，上传附件并将此次发布设为 Latest。待 GitHub 返回的最新版本和附件清单与构建结果一致后，从同一提交的 `site/` 部署 GitHub Pages。整个过程不会向 PyPI 上传文件。

| 发行文件 | 内容 |
| --- | --- |
| Windows x64 安装程序 | 核心、可选的桌面应用和编辑器扩展 |
| Linux x86_64 包 | 在 Debian 12 上构建，提供 `.deb` 安装包与 `.tar.gz` 压缩包，均含核心与桌面应用 |
| macOS 归档 | Apple Silicon 版本，含核心和桌面应用 |
| 独立 VSIX | 版本号取自扩展的 `package.json` |
| Python wheel | Windows x64 和 Linux x86_64 各一份 |
| Skills 压缩包 | 模拟器、快应用、表盘和 Canopus 开发指南 |
| SHA256SUMS | 所有发行附件的 SHA-256 校验值，供安装脚本读取 |

在 **Artifacts** 下载 `VelaLab-<版本>-release` 可取得带版本号的候选包。要发布已经开始或完成的全平台构建，单独运行 [发布 GitHub Release](../.github/workflows/publish.yml)，填入「正式出包」运行页面地址中 `/runs/` 后的数字。它会等待该次构建成功并复用原有产物。单独更新官网时可以运行 [部署官网](../.github/workflows/pages.yml)。

### 日常构建

| 工作流 | 运行内容 |
| --- | --- |
| [跨平台构建](../.github/workflows/ci.yml) | 向 `main` 提交 PR 或手动运行时，原生构建 Windows 和 Linux，并在 Linux 上对 Apple Silicon 执行 `cargo check`。这一步不链接或运行 Mac 应用。 |
| [单平台原生构建](../.github/workflows/native.yml) | 手动选一个平台构建。需要在 Mac 上验证应用包时，选 `macos-15`（Apple Silicon）。 |

原生任务检查命令行、设备预设和 QEMU 机型，Mac 上还会验证本地签名并请求打开应用。任务不下载设备固件，也不验证固件开机。

日常构建提供测试用程序目录。Windows 产物可直接解压，Linux 和 macOS 还需解开其中的 `VelaLab.tar.gz` 以保留可执行权限和符号链接。

QEMU 按运行环境、架构、[固定版本文件](../third_party/qemu/source.sh)和对应平台的构建脚本缓存。缓存未命中时会重新编译，确认产物提供 `miwear` 机型后才写入缓存。要在本地只构建 QEMU，Windows 用 MSYS2 UCRT64 执行 `bash scripts/build-qemu.sh`，Linux 和 macOS 执行 `bash scripts/build-unix.sh --qemu-only --fetch`。

## 源码与改动

[上游依赖说明](../third_party/README.md)列出了固定版本、源码仓库、补丁用途和许可信息。更新依赖时，各平台共用两份文件。

- [AstroBox 模块清单](../third_party/astrobox/revisions.txt)指定 Core、Bluetooth、Pb 的提交和补丁顺序。切换版本或替换已有补丁时，先移走对应的 `.local/upstream/astrobox/<模块>` 目录，再运行准备命令。脚本会保留已有工作树，遇到版本不符会直接报错。
- [QEMU 版本文件](../third_party/qemu/source.sh)指定 Fork、提交和源码归档校验值。硬件改动先在[本地联调](#本地联调-qemu)，确认后提交到 Fork，再更新这里的版本。
