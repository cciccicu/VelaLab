# 调研记录与源码入口

本文保留立项时的公开实现、上游自测结果和本机静态检查。0.3.0 已在 Windows x64 跑通 [七款机型](docs/DEVICES.md)，本地验证范围见 [本机实测](docs/RESULTS.md)。下列提交用于复现立项调研，[构建与导入](docs/BUILD.md) 列出了本轮实际采用的版本。

## 一、可复用的实现

| 项目 | 重点阅读 | 可借鉴的内容 |
|---|---|---|
| [AstralSightStudios/qemu-miwear](https://github.com/AstralSightStudios/qemu-miwear/tree/0d8b784cbeb521c83111a19d5b2906bc22b23f02) | [板级实现](https://github.com/AstralSightStudios/qemu-miwear/blob/0d8b784cbeb521c83111a19d5b2906bc22b23f02/hw/arm/bes_board.c)、[启动脚本](https://github.com/AstralSightStudios/qemu-miwear/blob/0d8b784cbeb521c83111a19d5b2906bc22b23f02/emu/run.sh)、[开发记录](https://github.com/AstralSightStudios/qemu-miwear/blob/0d8b784cbeb521c83111a19d5b2906bc22b23f02/emu/PROGRESS.md) | 统一的 miwear 机器类型，按 profile 选择板型。已有 BEST1503、BEST1502P 和 BEST1700 路线 |
| [AstralSightStudios/Mirage](https://github.com/AstralSightStudios/Mirage/tree/d192f4afb289ddb0e24e63c1570e082805e03317) | [MirageKit](https://github.com/AstralSightStudios/Mirage/tree/d192f4afb289ddb0e24e63c1570e082805e03317/Packages/MirageKit/Sources/MirageKit)、[miragectl](https://github.com/AstralSightStudios/Mirage/blob/d192f4afb289ddb0e24e63c1570e082805e03317/Packages/MirageKit/Sources/miragectl/MirageCTL.swift)、[CLI 使用说明](https://abox.run/docs/canopus-dev/mirage/cli) | 机型配置、镜像构建、启动、输入和截图的现成参考 |
| [0x504B0304/bes-qemu](https://github.com/0x504B0304/bes-qemu/tree/2030be5d0507437ab6a75e0211f1d264676dfe85) | [硬件配置](https://github.com/0x504B0304/bes-qemu/blob/main/docs/CONFIGURATION_ABI.md)、[休眠交界的双击测试](https://github.com/0x504B0304/bes-qemu/blob/2030be5d0507437ab6a75e0211f1d264676dfe85/tests/test_zinitix_qtest.py) | MiBand Studio 所用的公开核心。可对照电源、触摸、时钟、存储和外设模型。商业机型包与公开核心分开 |
| [DDlhy/Miband-qemu-simulator](https://github.com/DDlhy/Miband-qemu-simulator/tree/aa2af3d2ce9d3d053c3ed939fc191a41b8a15eb7) | [架构](https://github.com/DDlhy/Miband-qemu-simulator/blob/aa2af3d2ce9d3d053c3ed939fc191a41b8a15eb7/docs/ARCHITECTURE.md)、[验证](https://github.com/DDlhy/Miband-qemu-simulator/blob/aa2af3d2ce9d3d053c3ed939fc191a41b8a15eb7/docs/VERIFICATION.md)、[外设](https://github.com/DDlhy/Miband-qemu-simulator/blob/aa2af3d2ce9d3d053c3ed939fc191a41b8a15eb7/docs/MODELS.md) | Windows 构建、传感器、蓝牙与镜像生成。两个型号各自编译核心，适合用来交叉核对 |

Mirage 声明 AGPL-3.0，QEMU 及各衍生仓库包含不同来源的代码。实际引入代码时核对对应文件许可和署名。源码、厂商固件与商业软件分开管理，项目不依赖付费工作台或它的授权资料。

### 上游机型证据

Mirage 的 [DeviceProfile.swift](https://github.com/AstralSightStudios/Mirage/blob/d192f4afb289ddb0e24e63c1570e082805e03317/Packages/MirageKit/Sources/MirageKit/Models/DeviceProfile.swift#L269-L496) 实际列出 9 个内置配置，比当时 README 的清单多。以下按能找到的证据描述进展。已启动不代表所有外设、配对、快应用或其他固件版本均可用。

| 机型 | 板型 | 上游已记录的进展 |
|---|---|---|
| 小米手环 10 Pro | p67 | 有系统运行及 AstroBox 通信记录。DDlhy 另有 3.101.043 的原厂语言页、触摸和连接页记录 |
| 小米 Watch S5 | q63 | 有进入表盘、AstroBox 通信记录 |
| 小米手环 11 | q66 | 4.100.177 可进入向导并操作触摸。DDlhy 另测了 11 NFC 4.100.139 |
| 小米手环 9、10 | n66、o66 | [两款均有进入语言页的记录](https://github.com/AstralSightStudios/qemu-miwear/commit/218aa31feace265ebd48fda64e504fb7ed4e0d9d) |
| 小米手环 9 Pro | n67 | 早期启动受阻，后来修过系统目录引起的黑屏。3.1.190 有面板偏移修正，需核对所选版本 |
| REDMI Watch 6 | p65 | [进入开机向导](https://github.com/AstralSightStudios/qemu-miwear/commit/4c544f3e6bd32f3cc4159d6bdb19f931ca8a89b4)，该提交说明传感器核和音频协处理器未模拟 |
| REDMI Watch 7 | q65 | 有板级实现与 [NAND 布局修正](https://github.com/AstralSightStudios/Mirage/commit/491656299bd081759efb29f6ec7e26c66e7d04de)，未找到同等明确的启动记录 |
| 小米 Watch S6 46mm | r62 | 5.100.007 有进入开机向导及触摸、按键上报记录 |

### 第一次构建前值得看的文件

- `qemu-miwear/emu/run.sh` 展示内核、板型和存储参数。`mknor.py`、`mknand.py`、`mkemmc.py`、`mksensornor.py` 对应不同存储器。Windows 可参考 [Mirage 的 QEMU 构建脚本](https://github.com/AstralSightStudios/Mirage/blob/d192f4afb289ddb0e24e63c1570e082805e03317/Scripts/build-qemu-windows.sh)。
- MirageKit 的 `Library/FirmwareImporter.swift` 能区分普通 ZIP 与索引式 OTA。手环 9 Pro 的本地包属于后者，直接当单一 ZIP 读取会漏掉镜像。`Storage/ImageBuilder.swift` 准备存储，`Runtime/LaunchPlan.swift` 拼启动参数。
- [Windows 构建日志](https://github.com/AstralSightStudios/Mirage/actions/runs/50669025711/job/156348575247) 显示一次失败发生于 Mirage 向 `hw/arm/bes_board.c` 应用补丁。同次 macOS 构建在 `hynitron_ts.c` 补丁处失败，Linux 的 MirageKit 测试编译找不到 `ManagedImageTransaction`。先核对所选子模块和补丁版本，不要将外壳构建失败推断成底层无法启动。
- [DeviceSession.swift](https://github.com/AstralSightStudios/Mirage/blob/d192f4afb289ddb0e24e63c1570e082805e03317/Packages/MirageKit/Sources/MirageKit/Runtime/DeviceSession.swift#L897-L973) 提供输入排序和截图参考。Windows 下触摸通过 [QMPClient.swift](https://github.com/AstralSightStudios/Mirage/blob/d192f4afb289ddb0e24e63c1570e082805e03317/Packages/MirageKit/Sources/MirageKit/Runtime/QMPClient.swift#L192-L208) 发绝对坐标和按下、松开事件，画面从 VNC 取。安装 RPK 可查 [AstroBoxBridge](https://github.com/AstralSightStudios/Mirage/blob/d192f4afb289ddb0e24e63c1570e082805e03317/AstroBoxBridge/src/ops.rs#L120-L226)，须另验目标机型的连接与安装能力。
- 可复用的具体测试思路是检查第一次点击在熄屏前、第二次在熄屏后，触控芯片是否还识别为双击。按实际板型的控制器核对，避免把一种触控芯片的规则套到全部设备上。

## 二、为什么另做模拟器和 MCP

**官方模拟器。** 本机三个 SDK 内核的 ELF 信息均为 ARMv7-A。`windows-x86_64` 代表宿主程序。已有手环 10、Band Pro、REDMI Watch 三个虚拟设备分别为 212×520、336×480、432×514，共用 `vela-watch-5.0\nuttx`，虚拟 CPU 配置为 Cortex-A8。用户实际观察到文件系统等行为与真机差异很大，并经常需要人工恢复卡死的官方模拟器。差异根因未调查，用户明确暂不深究。

**官方 MCP。** 查过 [小米文档](https://iot.mi.com/vela/quickapp/zh/tools/dev/official-site-tutorial.html) 指向的 [velajs-mcp 0.0.13](https://www.npmjs.com/package/velajs-mcp/v/0.0.13) 发布包。它有两条不同的操作通道。

| 通道 | 官方实现 | 对本项目的意义 |
|---|---|---|
| 屏幕与输入 | [EmulatorController gRPC](https://github.com/open-vela/prebuilts_emulator_windows-x86_64/blob/dev/lib/emulator_controller.proto) 的 getScreenshot、sendMouse 和 sendKey | 由宿主处理即可。我们可直接接 QMP/VNC |
| 页面调试 | MQTT 传输 CDP 指令，读取组件树、样式、日志和网络事件 | 需要快应用运行时的 Inspector。串口输出和 JS 控制台要区分 |

官方 CLI 模式还负责构建、启动 VVD、运行 MQTT 服务和通过 ADB 推送应用。小米 [运行时配置](https://github.com/open-vela/frameworks_runtimes_quickapp/blob/dev/Kconfig#L201-L206) 中 `QUICKAPP_DEBUG` 默认关闭，[Inspector 接口](https://github.com/open-vela/frameworks_runtimes_quickapp/blob/dev/docs/api-reference.md#quickapp_inspectorh--inspector-调试接口) 依赖 MQTT。三套官方镜像均找到部分 CDP 命令文本，9 Pro 3.1.190 OTA 静态检查未发现相同标记。这是线索，不能据此判定所有零售固件的能力。项目无需复现这条页面调试通道。

## 三、本机可用材料

以下位置均在 `C:\Users\ccicc` 下。交接时只核对了现有材料，没有复制到项目中。

- `Downloads\miwear.watch.n67cn_v3.1.190_full_77174e6a.bin`，小米手环 9 Pro 原厂全量包。
- `Downloads\MiBandStudio`，现有 0.0.4 Windows x64 版。`release\build-info.json` 记录上游 bes-qemu 提交 `2030be5d0507437ab6a75e0211f1d264676dfe85`。可参考 `web-ui` 中的独立存档、实例固件选择、执行模式、时间同步、旋转和表冠交互。此前未运行此程序。
- `.vela\sdk` 和 `.vela\vvd`，小米官方 SDK 与虚拟设备。本机 `aiot-core`、`aiot-emulator` 均为 1.7.22。
- `DeskBox\Folder\Project\JSLab\vela-quickapp`，本轮使用其 `release-archive\JSLab-Community-Pro-2.1.1.rpk`。该项目的 `.vscode\mcp.json` 已有官方 MCP 配置，本轮未修改。

## 四、实际采用的设计

- MiBand Studio 0.0.4 支持范围以本机 `Downloads\MiBandStudio\release\catalog.json` 为准，另静态阅读了 `web-ui\manager-instances.js` 和 `web-ui\canvas-tools.js`。借鉴按实例保存机型、固件和状态的做法。对外操作始终指定实例名，使用设备原始像素坐标。未启动商业软件，未使用其机型包或授权资料。
- [Mirage CLI](https://abox.run/docs/canopus-dev/mirage/cli) 用于准备新的开发设备。Windows 运行时直接启动 qemu-miwear，使用 QMP 管理、注入输入，用本机 RFB 读取画面。日志来自独立的 QEMU、串口和 AstroBox 伴侣文件。
- [AstroBox 的模拟器示例](https://github.com/AstralSightStudios/AstroBox-NG-Module-Bluetooth/blob/8c9cc3c1ddb660da18a9e7206ae6f95500ed3597/examples/emulator.rs) 展示了虚拟 HCI 传输。项目只使用本机模拟器通道，无需启动桌面伴侣或连接实体蓝牙。连接成功后，分别核对应用列表、安装结果和设备实际显示的画面。
