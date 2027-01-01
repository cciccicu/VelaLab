# 构建与创建实例

拿到安装包后，按[快速开始](GETTING-STARTED.md)操作即可。下面列出安装位置、源码构建和固件管理的细节。

从源码运行模拟器需要两部分。Windows 分别构建 [VelaLab 程序](#windows-宿主)和 [QEMU](#windows-qemu)，Linux 可[一次构建两者](#linux)。只编译快应用或表盘时无需启动模拟器。

## Windows 安装程序

运行 `VelaLab-版本-Windows-x64-Setup.exe`，默认安装到 `%LOCALAPPDATA%\Programs\VelaLab`，无需管理员权限。

- 核心组件包含命令行、自动化服务、完整模拟器、设备端调试工具和编辑器后端。设备固件在创建设备时选择。
- **VelaLab Emulator UI** 是可选的模拟器图形界面。开始菜单可以直接打开，也可以运行 `velalab-emulator-ui`。
- 安装程序可以为检测到的编辑器安装扩展。已打开的编辑器需要重新加载窗口。图形界面和编辑器扩展可以分别安装。
- 命令搜索路径只添加当前用户的 `bin` 目录。安装完成后重新打开终端。Python SDK 在所需的 Python 环境中另行安装，见 [Python SDK](../sdk/python/README.md)。

安装程序在 `HKEY_CURRENT_USER\Software\VelaLab` 登记 `InstallRoot`，从源码构建时另行登记 `DevelopmentRoot`。VS Code 和 Python 的显式路径优先。自动查找依次使用已安装的程序、命令搜索路径和本地开发版本。用 F5 调试扩展时使用当前源码目录。

制作安装程序前按下文构建 Windows QEMU，准备 Inno Setup 7、Node.js 和 Rust ARM 目标，运行 `.\scripts\build-installer.ps1`。若编译器不在命令搜索路径，传入 `-Compiler "完整路径\ISCC.exe"`。安装程序生成在 `dist/`。

## Windows 宿主

在项目根目录使用 PowerShell 7、Git、Rust 1.95 或更高版本的 MSVC 工具链及 Visual Studio C++ 构建工具。本机使用 Rust 1.97.1。更新程序前先停止正在使用该程序的实例和模拟器 MCP 服务。

```powershell
.\scripts\build.ps1
```

脚本按照 [AstroBox 模块清单](../third_party/astrobox/revisions.txt)准备源码和补丁，并按根目录的 `Cargo.lock` 构建 Rust 程序。QEMU 单独构建，见下节。上游检出、项目补丁和宿主代码的位置见[第三方源码边界](../third_party/README.md)。

如需[独立 Guest Tools](GUEST_TOOLS.md)，在第一次编译前安装 Rust 官方的 ARM 目标，再加 `-Guest`。QEMU 也要按下文重新构建，不能沿用没有通信设备的旧程序。

```powershell
rustup target add thumbv7m-none-eabi
.\scripts\build.ps1 -Guest
```

构建 [VelaLab Emulator UI](DESKTOP.md) 请准备 Node.js 和 npm（本机使用 Node.js 24）、WebView2 Runtime，以及上文的 ARM 目标。`-EmulatorUI` 会一起构建 Guest Tools，安装 `apps/desktop` 的前端依赖，再把前端资源嵌入 Windows 程序。无图形界面的默认构建无需这些前端依赖。

```powershell
.\scripts\build.ps1 -EmulatorUI
.\bin\velalab-emulator-ui.exe
```

## VS Code 插件

Windows 与 Linux 构建脚本均会生成扩展所需的 Rust 后端。准备 VSIX、配置安装根目录与开发调试方法见 [VS Code 插件](../apps/vscode/README.md)。使用设备端实时日志和 NSH 需要 Guest Tools。插件在 VS Code 1.106 及以上版本的辅助侧边栏内显示模拟器。Windows 下用 `-Guest` 即可准备插件所需的设备端工具，模拟器图形界面可单独选装。

## 程序与数据目录

从源码构建时，仓库根目录就是程序根目录。分发时保留 `bin/` 和 `libexec/` 的相对位置，只把 `bin/` 加入 PATH。Linux 程序名去掉 `.exe`。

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

Windows 的用户数据根目录默认为 `%LOCALAPPDATA%\velalab`。Linux 使用 `$XDG_DATA_HOME/velalab`，通常为 `~/.local/share/velalab`。设置 `VELALAB_HOME` 可用**绝对路径**指定整个数据根目录。CLI、模拟器图形界面、VS Code、MCP 和 Python SDK 使用同一个规则。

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

Windows 和 Linux 的构建脚本默认与 Cargo 共用工作区根目录下的 `target/`。可用 `CARGO_TARGET_DIR` 统一指定其他位置。首次准备好 `.local/AstroBox-NG` 后，可以在 [Cargo 工作区](../Cargo.toml) 单独检查[模拟器库](../emulator/Cargo.toml)。

```powershell
cargo check --locked -p velalab-emulator --lib
```

[Python SDK](../sdk/python/README.md#从源码构建与验证) 是可选的 Cargo 工作区成员，不随宿主默认构建。Windows 使用 PowerShell 7.3+ 在已安装 maturin 的环境中运行 `.\scripts\build-python.ps1`，独立生成 `sdk/python/dist/` 下的 wheel。默认不上传。分发选项见 [SDK 构建与发布](../sdk/python/README.md#从源码构建与验证)。SDK 使用相同的模拟器库，连接设备需要相配套的宿主和 QEMU。

## Windows QEMU

在 MSYS2 UCRT64 终端进入项目根目录。构建需要 make、diffutils、Git 和 UCRT64 的 gcc、pkgconf、python、glib2、pixman、ninja、meson。生成的 Windows 程序运行时无需 Python 或 WSL。先停止正在使用本项目 QEMU 的实例，再执行以下命令。

```bash
bash scripts/build-qemu.sh
```

脚本将 [QEMU Fork](https://github.com/cciccicu/qemu-miwear) 的固定提交检出到 `.local/windows-qemu-<提交前缀>/`，构建 ARM 系统模拟器，再将程序和运行依赖放到 `libexec/qemu`。源码检出保持 LF。首次构建用到的 dtc、keycodemapdb、berkeley-softfloat-3 和 berkeley-testfloat-3 按 QEMU 的 `subprojects/*.wrap` 取对应提交。后两者使用同名 `packagefiles` 的构建文件。

## Linux

在 Linux x86_64 上准备 Rust 1.95 或更高版本。Debian 需要 `build-essential git ninja-build pkg-config python3-venv libglib2.0-dev libpixman-1-dev zlib1g-dev`。首次获取指定版本的上游源码并构建宿主与 QEMU，执行以下命令。

```bash
bash scripts/build-linux.sh --release --fetch
./bin/velalab emulator presets
```

只需使用 Cargo 检查离线库时，先执行 `bash scripts/build-linux.sh --modules-only` 准备工作区依赖。此命令不下载或构建 QEMU。

后续只改 Rust 代码时执行 `bash scripts/build-linux.sh --release --rust-only`。省略 `--release` 使用开发配置。`JOBS` 控制并行度。Linux 版程序与 Windows 版的目录布局和命令参数一致，文件名没有 `.exe` 后缀。两端只在构建 QEMU 时需要 Python。

Linux 下使用 Guest Tools 时执行以下命令。若已有同一版本的 QEMU，可把构建命令中的 `--fetch` 换成 `--rust-only`。

```bash
rustup target add thumbv7m-none-eabi
bash scripts/build-linux.sh --release --guest --fetch
bash scripts/test-guest-rom.sh
```

最后一条命令分别按两个 ROM 窗口链接同一份源码，比较可执行字节。设备程序只依赖 Rust `core`，采用 Thumb 小端、位置无关的只读代码和数据。链接脚本拒绝静态可写段。构建不需要 Vela SDK、Canopus 或额外的 ARM 链接器。安装与运行时都检查接口版本，改动共用的 ABI 或协议后请一起重编宿主和设备程序。

### 未公开的实验板型

有完整固件的板型仍可能缺少对应的 AstroBox 表盘目标，或尚未完成应用验证。它们只供内部测试使用。普通构建无法创建这些板型，公开的 `MODELS` 保持原有清单。不要借用其他产品的表盘目标。使用不同的构建目录和独立 `VELALAB_HOME`，测试程序与后台进程都要启用同一编译条件。运行前按上文准备匹配的 QEMU、Guest Tools 与 AstroBox 源码。

```bash
export CARGO_TARGET_DIR="$PWD/.local/device-lab"
export RUSTFLAGS="--cfg velalab_device_lab"
cargo build --locked -p velalab-emulator --release --bin velalab-emulator --example guest_matrix
cargo test --locked -p velalab-emulator --release --lib public_and_lab_boards_have_unique_names
```

把编译出的 `release/velalab-emulator` 用作**独立测试目录**中 `libexec/velalab-emulator`，与配套的 `libexec/qemu` 和 `libexec/velalab-guest.elf` 一同使用。在该目录运行 `release/examples/guest_matrix`，显式指定板型与版本。每次运行的成功范围以[原厂实测](GUEST_RESULTS.md)为准。

## 本地联调 QEMU

两个平台共用 [QEMU 版本文件](../scripts/qemu-source.sh)。默认构建按提交缓存源码，Fork 上有新提交时仍使用指定版本。改动硬件模型时可直接编译本地工作树，包括尚未提交的修改。路径相对执行命令时的目录，避免空格和冒号。

```bash
# 在 VelaLab 根目录执行。已有 Fork 工作树时直接使用它的路径。
git -c core.autocrlf=false clone -b velalab https://github.com/cciccicu/qemu-miwear.git ../qemu-miwear

# Windows，MSYS2 UCRT64
bash scripts/build-qemu.sh --qemu-source ../qemu-miwear

# Linux
bash scripts/build-linux.sh --release --guest --qemu-source ../qemu-miwear
```

这两条构建命令都使用指定工作树的 `build/` 做增量编译，不切换提交。Linux 首次配置本地源码时由 QEMU 准备所需子项目。只想试用已编译的程序时，设置 `VELALAB_QEMU` 指向可执行文件即可。

联调通过后先把硬件改动推到 Fork，再更新 VelaLab 中的 `qemu_rev`。Linux 的 `--qemu-archives` 使用同一提交生成的 `qemu-miwear.tar.gz` 和四份子项目归档。在 Fork 根目录按[版本文件](../scripts/qemu-source.sh)中的命令生成对应的 `qemu_archive_sha256`。

## 新建开发设备

从[预设表](DEVICES.md)中找到机型代号。下面给手环 10（`o66`）创建一台标识为 `dev10` 的设备。显示名称可以通过 `--display-name "小米手环 10"` 单独设置。运行[入门示例](GETTING-STARTED.md)时，记得把 `band10` 换成 `dev10`。

```powershell
.\bin\velalab.exe emulator create o66 dev10 --debug-service enabled --setup zh_CN
.\bin\velalab.exe device dev10 start
```

`emulator create` 从原厂全量 OTA 生成独立的设备镜像和本地虚拟伴侣配置。创建后设备保持关机。`device dev10 start` 默认等待固件就绪，分别检查原厂系统服务与蓝牙是否可连接。[服务检查](DEVELOPMENT_SETUP.md#系统启动与画面)不要求亮屏。读取画面时另行检查首帧和面板。超时会保留进程和日志。加 `--no-wait` 可提前返回，后台仍会检查开机状态。上例需要构建 Guest Tools。需要手动配对时可省略 `--setup zh_CN`，未构建设备端工具时同时省略 `--debug-service enabled`。手动流程见[首次连接](#首次连接)。

### 选择固件

`emulator create <预设[@版本]> <实例标识>` 省略版本时，使用 `emulator presets` 中该预设列出的第一个固件。CLI 也接受 [AstroBox 资源 ID](DEVICES.md#cli-预设别名) 作为预设别名。例如，以下两条命令分别用手环 11 的标准版和 NFC 版创建不同实例，固件都指定为 4.100.211。

```powershell
.\bin\velalab.exe emulator create xmb11@4.100.211 band11
.\bin\velalab.exe emulator create q66nfc@4.100.211 band11nfc
```

默认先在用户数据目录的 `cache/firmware/` 查找对应文件。缺少时由模拟器核心通过 HTTPS 流式下载预设指定的完整 OTA，使用系统代理设置。固件成功导入后，按下载地址末尾的文件名缓存。已有全量包时用 `--ota` 直接读取本地文件，不联网。指定版本须与包内版本匹配。

```powershell
$ota = 'D:\Firmware\miwear.watch.o66cn_v3.1.33_full_1426746f.bin'
.\bin\velalab.exe emulator create o66nfc@3.1.33 dev10nfc --ota $ota
```

手环 10 普通版和 NFC 版共用该版本的固件。预设决定具体机型。VelaLab 按内容识别索引式 OTA 或 ZIP，保留原始文件。每台实例单独保存镜像和日志。

| 机型 | 读取的数据 | 每个实例的可写镜像 |
|---|---|---|
| 手环 9、10 | ZIP 中的 `ota.json` 和 `main_res` 文件 | 8 MiB NOR、YAFFS2 NAND |
| 手环 9 Pro | 索引式全量包的 AP 和系统文件 | 8 MiB NOR，`0x7C000` 处写入 SER_FLASH，YAFFS2 NAND |
| 手环 10 Pro、11、REDMI Watch 6 | ZIP 中的 `vela_resource.bin`，Watch 6 还要加载 `vela_sensor.bin` | 16 MiB NOR、ROMFS 资源分区所在的 NAND |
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

## 源码与改动

- 硬件模拟由 [VelaLab 的 qemu-miwear 分支](https://github.com/cciccicu/qemu-miwear/tree/velalab) 提供，保留 [AstralSight Studios 上游](https://github.com/AstralSightStudios/qemu-miwear) 的提交历史、[COPYING](https://github.com/cciccicu/qemu-miwear/blob/velalab/COPYING) 和各文件的许可。BES 和玄戒 T1 由同一个 `qemu-system-arm` 提供。具体分工见[第三方源码边界](../third_party/README.md#qemu)。
- AstralSight Studios 的 [MirageKit](https://github.com/AstralSightStudios/Mirage/tree/fda2da9dd40507590f12f9ffc62b072aca91c244/Packages/MirageKit) 使用 AGPL-3.0。Rust 开发实例参考其 BindInfo 和 BindSeed 存储约定。表盘编译器的资料和许可见[第三方说明](../compilers/watchface/THIRD_PARTY.md)。
- [伴侣代码](../emulator/companion/src/lib.rs) 基于 AstralSight Studios / AstroBox 开发团队的 [Bluetooth 示例](https://github.com/AstralSightStudios/AstroBox-NG-Module-Bluetooth/blob/8c9cc3c1ddb660da18a9e7206ae6f95500ed3597/examples/emulator.rs)，使用 [AGPL-3.0](../emulator/companion/LICENSE)。[构建脚本](../scripts/build.ps1) 固定了 [Core](https://github.com/AstralSightStudios/AstroBox-NG-Module-Core/tree/2e47df1f3f553c08c37d440d99748e13ade24d82)、[Bluetooth](https://github.com/AstralSightStudios/AstroBox-NG-Module-Bluetooth/tree/8c9cc3c1ddb660da18a9e7206ae6f95500ed3597)、[Pb](https://github.com/AstralSightStudios/AstroBox-NG-Module-Pb/tree/03a92010056dd41af114f6f46fd612104b27bd7b) 和 [Vivo-MsgPack](https://github.com/AstralSightStudios/AstroBox-NG-Module-Vivo-MsgPack/tree/baa814b3d90454c127008a85ac307acf92b4914f)。
- 内置伴侣启用小米蓝牙联网。[Core 补丁](../third_party/astrobox/network.patch) 将 ipstack 源改为 HTTPS 并锁定提交。固件仍需具备对应网络能力。[时区补丁](../third_party/astrobox/time.patch) 将两项偏移改成 protobuf 的 `sint32`，以 15 分钟为单位。对照 [Gadgetbridge 的 TimeZone 定义](https://codeberg.org/Freeyourgadget/Gadgetbridge/src/branch/master/GBProtobufGenerator/src/main/proto/xiaomi/wear_common.proto) 后，在两款设备均实测修复了东八区慢四小时的问题。
- [Canopus 通信补丁](../third_party/astrobox/canopus.patch) 锁定待安装目标并保留 CPC2 原始回执。模块开发步骤见 [Canopus](CANOPUS.md)。
- [同步补丁](../third_party/astrobox/sync.patch) 使校时可以省略小时制，并返回校时和语言设置的入队错误。[Interconnect 补丁](../third_party/astrobox/interconnect.patch) 按连接和包名保存模拟的手机端状态。
