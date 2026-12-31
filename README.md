# VelaLab

VelaLab 提供一套 Rust 工具，用于开发小米 Vela 快应用、Canopus 模块和表盘。CLI 负责工程管理、工具链和构建，也能操作原厂固件模拟器。VelaLab 模拟器 MCP 与 CLI 共用实例，支持实例管理、设备操作和调试。

默认构建提供 [27 个设备预设、88 种机型与固件组合](docs/DEVICES.md)。[实验构建](docs/BUILD.md#未公开的实验板型)另含 28 个预设、67 种组合。[逐版验证记录](docs/FIRMWARE_COVERAGE.md)列出系统启动与快应用支持情况。每款设备以小米代号 `board` 标识。自研表盘编译器提供 [18 个 AstroBox 资源目标](compilers/watchface/PROFILES.md)，其中 16 个有对应的模拟器预设。

| 小米手环 9 | 小米手环 10 Pro | 小米 Watch S5 41mm |
|---|---|---|
| ![手环 9 原厂表盘](docs/screens/n66-face.png) | ![手环 10 Pro 原厂表盘](docs/screens/p67-face.png) | ![Watch S5 原厂表盘](docs/screens/q63-face.png) |

[构建与创建实例](docs/BUILD.md) · [机型与固件](docs/DEVICES.md) · [VelaLab Emulator UI](docs/DESKTOP.md) · [CLI](docs/CLI.md) · [模拟器 MCP](docs/EMULATOR-MCP.md) · [Python SDK](sdk/python/README.md) · [Rust 接口](docs/RUST.md) · [实测记录](docs/RESULTS.md) · [项目规划](docs/PLAN.md)

原厂设备支持[关机克隆、重置和离线文件](docs/OFFLINE.md)、[固件缓存](docs/FIRMWARE_CACHE.md)、[暂停与继续](docs/PAUSE.md)及[跨版本 Canopus 开发](docs/CANOPUS-DEVELOPMENT.md)。日常调试**不建议使用[官方模拟器](docs/OFFICIAL.md)**。它只支持快应用，通用 SDK 镜像的系统接口和外设行为可能与目标机型不同。需要 [Inspector](docs/OFFICIAL-INSPECTOR.md) 时可用 `velalab official`。

## 项目目标

开发者可以通过 [VS Code 插件](apps/vscode/README.md) 识别工程、准备环境、构建、选择模拟器和部署，在辅助侧边栏操作实时模拟器，在原生视图中检查控件和资源、模拟硬件输入，在底部查看日志或使用交互终端。AI 可按[开发 Skills](skills/) 阅读源码和工程配置，用 CLI 构建，再用模拟器 MCP 或 CLI 在设备上验证。独立的 [VelaLab Emulator UI](docs/DESKTOP.md) 用 Tauri 2 和 React 显示实时画面，支持交互终端、控件检查和设备调试。各部分的进度与先后顺序见[项目规划](docs/PLAN.md)。

## 已确定的方向

1. **原厂固件优先。** 使用对应型号的完整 OTA 包构建虚拟设备。按机型需要加载 AP、资源、存储分区及其他处理器镜像。保留原始固件，运行产生的可写状态按实例隔离。首要目标是运行原厂系统，单独预览 RPK 不能证明设备模拟成功。
2. **在 [qemu-miwear 的 VelaLab 分支](https://github.com/cciccicu/qemu-miwear/tree/velalab) 维护硬件模拟。** 复用上游芯片和外设模型。VelaLab 直接从原厂全量 OTA 生成每个实例的设备镜像和虚拟伴侣配置。
3. **AI 可以独立操作。** 在无 GUI 环境下，AI 也能通过 CLI 构建工程，通过模拟器 MCP 或 CLI 管理实例和调试设备。编译、安装和启动是独立操作，调用方决定何时执行。
4. **通过真实画面判断结果。** 截图来自虚拟屏幕，坐标按设备实际像素解释。输入已发出与页面已发生预期变化要分开报告。`device <实例标识> widget-tree` 可从宿主读取当前页面的控件树，调试无需向快应用注入代码。
5. **故障可诊断、可恢复。** 即使固件卡死，宿主仍能查看日志、诊断和停止指定实例，其他设备继续运行。默认保留现场，由调用者决定是否重启。

**[Rust 公共 API、CLI 和模拟器 MCP 的接口冻结只约束云端 Agent](docs/DESIGN.md#接口冻结)。** 本地开发可按任务需要调整接口，遵循[底层设计原则](docs/DESIGN.md)，同步更新调用方与文档。

## 从哪里开始

Windows 用户可直接使用[安装程序](docs/BUILD.md#windows-安装程序)，也可按[构建与创建实例](docs/BUILD.md)自行构建。需要图形窗口时，构建时加 `-EmulatorUI`，然后打开 `bin/velalab-emulator-ui.exe`。以下命令在项目根目录的 PowerShell 中执行。Linux 下使用 `./bin/velalab` 和对应的文件路径。

```powershell
.\bin\velalab.exe emulator presets
.\bin\velalab.exe emulator list
```

`emulator presets` 列出预设、默认固件和可选版本，`emulator list` 列出本地实例。以小米手环 10 为例，运行 `.\bin\velalab.exe emulator create o66 band10` 创建名为 `band10` 的开发实例。首次使用会下载对应的全量 OTA，已有本地文件可用 `--ota` 指定。下文的 `band10` 使用固件 3.1.33。各机型的实际画面见[设备图册](docs/DEVICES.md#开发实例的原厂表盘)。

### 可选的 Guest Tools

[按需构建](docs/BUILD.md)后，可以给单台原厂固件实例启用独立的设备端助手。下例创建手环 9，授权首次虚拟配对和开发初始化，在调试启动后查询运行状态。普通实例保持手动确认。

```powershell
.\bin\velalab.exe emulator create n66@3.1.32 tools9 --debug-service enabled --setup zh_CN
.\bin\velalab.exe device tools9 start --debug
.\bin\velalab.exe device tools9 status --challenge 314159
.\bin\velalab.exe device tools9 files ls /data
.\bin\velalab.exe device tools9 shell "uname -a"
```

原生任务随固件启动，不依赖快应用、表盘或 Canopus。见[在线文件、应用数据和调试](docs/GUEST_TOOLS.md)及[逐个固件的实测结果](docs/GUEST_RESULTS.md)。

### 从表盘源码到设备画面

[Layers](examples/watchface/layers/Layers.vwf) 用 [VelaLab 表盘源码](docs/WATCHFACE-SOURCE.md) 布置时钟、秒值和日期，手环 10 再加载 [Lua 脚本](examples/watchface/layers/lua/main.lua) 绘制独立计数器。两部分都在原厂固件上刷新。

```powershell
.\bin\velalab.exe inspect .\examples\watchface\layers
.\bin\velalab.exe targets --project .\examples\watchface\layers
.\bin\velalab.exe build .\examples\watchface\layers --output .local\layers
```

这三步无需启动设备。`velalab.json` 指定目标 `xmb10`，`Layers.vwf` 声明表盘 ID `921736408`。自己的作品应选择未占用的 ID。启动实例后会自动连接并按宿主机本地时间校时一次。首次启动时，先在屏幕上[确认配对](docs/BUILD.md#首次连接)，再安装 `build` 输出的文件。

```powershell
.\bin\velalab.exe device band10 start
.\bin\velalab.exe device band10 watchface install .local\layers\Layers.face
.\bin\velalab.exe device band10 watchface list
```

安装后核对表盘 ID 和版本。固件未返回版本时，无法确认同 ID 的旧版已被替换。若固件没有自动选中它，执行 `.\bin\velalab.exe device band10 watchface set 921736408`。

```powershell
.\bin\velalab.exe device band10 wake
.\bin\velalab.exe device band10 widget-tree
.\bin\velalab.exe device band10 screenshot .local\layers\a.png
Start-Sleep -Seconds 2
.\bin\velalab.exe device band10 screenshot .local\layers\b.png
.\bin\velalab.exe device band10 stop
```

对照两帧中的原生秒值和脚本计数。`widget-tree` 只读当前亮屏页面。位图中的文字可用截图确认。传统 FPRJ 示例见 [Pulse](examples/watchface/pulse/Pulse.fprj)，默认用内置编译器，也可在 Windows 上[导入并选用 EasyFace](docs/CLI.md#easyface)。其他工程格式见[独立表盘编译器](compilers/watchface/README.md)，各目标已运行的工程和限制见[表盘验证记录](docs/WATCHFACE-VALIDATION.md)。

### 其他工程

| 工程入口 | 构建选择 | 设备端确认 |
|---|---|---|
| 快应用 `src/manifest.json` | 默认使用共享 AIoT Toolkit，发布包加 `--release`。新建工程无需 npm，支持[显式自定义命令](docs/CLI.md#快应用工程) | 安装 RPK 后查 `device band10 quickapp list`，再用 `device band10 quickapp launch <包名>` 启动 |
| 原生模块 `Canopus.toml` | 从 `targets canopus` 中选择固件目标，用 `build --target <目标>` 编译 | 先查 `device band10 canopus status` 核对 Supervisor 的固件目标，再安装和激活 |

把 `bin/` 加入 PATH 后，在准备好的目录执行 `velalab init quickapp`、`velalab init watchface` 或 `velalab init canopus`，工程文件直接写入当前目录。Canopus 模板需要先准备 SDK。`velalab toolchain check` 报告缺少的工具，`velalab toolchain install` 按需安装。`velalab build` 在当前目录识别工程。多台设备可用 `velalab device band10,band11 quickapp install <文件.rpk>` 安装同一产物。参见 [Canopus 原生开发指南](docs/CANOPUS.md)、[快应用示例](examples/quickapp/pulsepad/)和[工程与部署接口](docs/CLI.md)。

### 屏幕、按键与应用

坐标原点在屏幕左上角，单位为设备像素。`wake` 在黑屏或息屏显示时通过设备调试服务调用固件亮屏接口，已亮屏时直接返回。测试按键、双击或上滑时请单独发送对应操作。支持实体键的手表可用 `button home` 按压表冠或上键，用 `button down` 按压下键。以下示例使用名为 `s5` 的 Watch S5 41mm 实例。首次使用先执行 `velalab emulator create q63 s5`，启动后完成引导与配对，再从表盘打开运动列表。

```powershell
.\bin\velalab.exe device s5 start
.\bin\velalab.exe device s5 wake
.\bin\velalab.exe device s5 button down --duration 115
.\bin\velalab.exe device s5 screenshot .local\s5.png
.\bin\velalab.exe device s5 stop
```

下文用 `lab9` 代表已启动的手环 9 Pro 实例，可按 [CLI 快速开始](docs/CLI.md) 创建。长按可用 `device lab9 tap 168 240 --duration 800`，上滑可用 `device lab9 swipe 168 370 168 120 --duration 350`。截图默认按机型轮廓裁剪，触摸范围与可视区域一致。`screenshot`、`tap` 和 `swipe` 可加 [`--raw`](docs/CLI.md#截图与触控范围) 使用完整矩形画布。

同一实例的 CLI 和模拟器 MCP 共用一条虚拟蓝牙连接，由模拟器自动管理。每次开机自动校时一次，之后可以用 `.\bin\velalab.exe device lab9 set-time '2026-12-11 09:00'` 测试指定时间的表盘或应用。设备按宿主机时区显示，重连保留手动时间，下次开机重新同步。

用 `device lab9 interconnect messages --follow` 观察快应用双向消息。需要和 AstroBox 插件联调时，用 `device lab9 companion astrobox` 打开本机 Mirage Connect，外部断开后用 `device lab9 companion builtin` 切回。详见[调试 Interconnect](docs/CLI.md#调试-interconnect)。

### 诊断和恢复

```powershell
.\bin\velalab.exe device lab9 status
.\bin\velalab.exe device lab9 logs -n 12
.\bin\velalab.exe device lab9 logs --source quickapp -n 40
.\bin\velalab.exe device lab9 logs --source system -n 20
.\bin\velalab.exe device lab9 hardware
.\bin\velalab.exe device lab9 screenshot .local\screen.png
```

调试快应用时，`logs --source quickapp` 和模拟器 MCP 的 `device_logs` 在调试服务运行时读取实时 Console 和异常栈，未启用服务或停机后读取保存的记录。系统日志用 `--source system`，开机串口和宿主输出则省略 `--source`。调试原厂系统可按需[开启 GDB 和 NSH 串口](docs/CLI.md#调试固件)。支持的[传感器和供电输入](docs/SENSORS.md)随设备而异。

`status` 显示运行状态、屏幕、蓝牙和最近一次校时结果，设备无响应时会提示。截图只读取实时画面。运行日志和退出原因在[用户数据目录](docs/BUILD.md#程序与数据目录)的 `instances\实例标识\runs\会话号`。决定强制恢复时执行 `.\bin\velalab.exe device lab9 restart --force`，或用 `device lab9 stop --force` 仅结束进程。模拟器不会自动重启或抹除存档。

### Python 自动化

[Python SDK](sdk/python/README.md) 直接调用 Rust 模拟器库，可接手已有实例。在安装好 SDK 并将 `bin/` 加入 PATH 后，可读取运行中设备的状态和画面。

```python
from velalab import Host

session = Host().device("lab9").session()
print(session.status().screen_state, session.peripherals())
print(session.frame())
```

同步方法和 `.aio` 异步方法共用同一会话。订阅画面、安装应用、读写设置、模拟传感器和收发伴侣消息等用法见 [Python API 参考](sdk/python/API.md)。

### 接入 AI

按开发目标选用[快应用](skills/velalab-quickapp/SKILL.md)、[表盘](skills/velalab-watchface/SKILL.md)或 [Canopus 模块](skills/velalab-canopus/SKILL.md) Skill。搭配 [VelaLab](skills/velalab/SKILL.md) 查工具链、构建和设备操作。安装方法和可直接交给模型的任务见 [Skills 目录](skills/)。

建议在单独的 PowerShell 窗口运行 `.\bin\velalab-mcp.exe --http 17867`，把 MCP 客户端的 Streamable HTTP 地址设为 `http://127.0.0.1:17867/mcp`，本机回环连接应直连。客户端断开后实例仍能运行。服务仅在本机监听。按 Ctrl+C 停用服务，实例可用 `device <实例标识> stop` 关机。

也支持 stdio。客户端的命令填 `velalab-mcp`，无需参数。若客户端没有继承 PATH，填 `bin\velalab-mcp.exe` 的绝对路径。部分 Windows 客户端在结束 stdio 会话时会结束它创建的整个进程树。需要跨会话保留运行中设备时，使用上面的独立 HTTP 服务，或先从 CLI 启动实例。

通过 `emulator_models` 查看设备代号和可选固件，再将 `{"action":"create","model":"o66","version":"3.1.33","instance":"band10"}` 传给 `emulator_instances`。省略 `version` 时使用默认固件。调用 `device_lifecycle` 并指定 `action="start"` 启动实例。`device_screenshot` 直接返回 PNG 和元数据。路径由服务端解释，建议使用绝对路径。完整示例见 [模拟器 MCP 工具目录](docs/EMULATOR-MCP.md)。

## 代码目录

| 目录 | 职责 |
|---|---|
| [apps/cli/](apps/cli/) · [apps/emulator-mcp/](apps/emulator-mcp/) | 分别处理终端命令和 [模拟器 MCP 工具](apps/emulator-mcp/src/)，直接调用共享 Rust 库 |
| [apps/desktop/](apps/desktop/) | [独立模拟器窗口](docs/DESKTOP.md)，设备管理、实时操作与调试 |
| [apps/vscode/](apps/vscode/) | VS Code 扩展、编辑辅助和独立 Rust 后端 |
| [sdk/python/](sdk/python/) | 模拟器 Python SDK、原生绑定、类型声明和[调用示例](sdk/python/examples/) |
| [emulator/](emulator/) | 设备预设、固件解析、实例管理、安装与读回、画面和输入，包含[蓝牙伴侣](emulator/companion/) |
| [third_party/](third_party/) | [AstroBox 版本与补丁](third_party/astrobox/) 及 [QEMU 源码维护说明](third_party/README.md#qemu) |
| [compilers/quickapp/](compilers/quickapp/) | 快应用构建、AIoT Toolkit 和 JSC 管理 |
| [compilers/watchface/](compilers/watchface/) | 内置 Rust 表盘编译器和资源目标，含专项验证用的独立入口 |
| [compilers/canopus/](compilers/canopus/) | Canopus SDK、模板、固件目标选择、C 和 Rust 编译与打包 |
| [crates/project/](crates/project/) | [初始化](crates/project/src/init.rs)和识别三类工程，按调用方指定的工具和目标[构建](crates/project/src/build/) |
| [crates/toolchain/](crates/toolchain/) | 宿主工具检查、EasyFace 版本管理、Cargo 工作区定位和子进程管理 |
| [crates/paths/](crates/paths/) | 用户数据、实例、固件缓存和受管工具链的路径 |
| [crates/artifacts/](crates/artifacts/) · [crates/images/](crates/images/) | 分别负责离线产物校验和 PNG、LVGL、RLE 图像处理 |
| [docs/](docs/) | 面向开发者的操作说明、接口参考与实测记录 |
| [skills/](skills/) | 三类工程开发 Skill 和通用 VelaLab 调试 Skill |
| [examples/](examples/) · [scripts/](scripts/) | 示例工程与 Windows、Linux 构建脚本 |

以上是源码目录。构建产物的布局见[程序与数据目录](docs/BUILD.md#程序与数据目录)。只需把 `bin/` 加入 PATH。开发时可将 `VELALAB_HOME` 设为仓库下 `.local/home` 的绝对路径，隔离开发实例、下载缓存和工具链。

QEMU 模拟芯片和外设，Rust 模拟器库按机型准备镜像与启动参数。每台运行中的设备有独立的 `velalab-emulator` 管理进程、QEMU 进程、Flash、日志和回环端口。管理进程持有虚拟蓝牙会话，从本地 RFB 读取屏幕，通过 QMP 控制输入、查询状态和退出。桌面端可以从[同一套 Rust 接口](docs/RUST.md)订阅画面和状态。

## 上游与署名

硬件模拟基于 AstralSight Studios 的 [qemu-miwear](https://github.com/AstralSightStudios/qemu-miwear)。虚拟配对数据的存储格式参考了 [MirageKit](https://github.com/AstralSightStudios/Mirage) 中的 BindInfo 和 BindSeed。虚拟蓝牙伴侣使用 AstralSight Studios / AstroBox 开发团队的 [Core](https://github.com/AstralSightStudios/AstroBox-NG-Module-Core)、[Bluetooth](https://github.com/AstralSightStudios/AstroBox-NG-Module-Bluetooth)、[Pb](https://github.com/AstralSightStudios/AstroBox-NG-Module-Pb) 及 [Vivo-MsgPack](https://github.com/AstralSightStudios/AstroBox-NG-Module-Vivo-MsgPack)。伴侣部分采用 [AGPL-3.0](emulator/companion/LICENSE)。固定版本、改动和固件来源见 [构建说明](docs/BUILD.md)。[立项调研](RESEARCH.md) 保留了上游运行记录和 MiBand Studio 等参考资料。
