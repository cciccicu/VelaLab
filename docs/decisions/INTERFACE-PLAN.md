[文档](../README.md) / [设计原则](../DESIGN.md)

# Rust、CLI 与 MCP 接口整理记录

**2026-12-29 已在本地实施。[接口冻结](../DESIGN.md#接口冻结)已生效。** 当前用法见 [Rust](../RUST.md)、[CLI](../CLI.md) 和[模拟器 MCP](../EMULATOR-MCP.md)。本文保留原审查发现和调整原因。旧命令和代码行号仅供追溯。

**三端对同一件事给出一致的答案，交互形式各自设计。** 例如点一下屏幕，人在终端里直接用 `tap X Y`，AI 可以把点按和等待放进一组 `actions`，窗口则要处理连续的按下、移动和松开。三者共用坐标规则、会话约束和输入结果的含义。命令数量、名称、参数形状和输出格式无需一一对应。

## 第二轮整理

| 位置 | 现在的调用约定 |
|---|---|
| [实例与运行](../../emulator/src/lib.rs) | 先取得 `device.session()?`，复用该会话调用 `files().list`、`shell`、`quickapps`、`install_resource` 等。停机诊断和已保存日志仍可在 `Device` 上读取 |
| [状态订阅](../../emulator/src/lifecycle/status.rs) | 同一 `Host` 的实例列表和多个窗口共享采样。实例列表跨重启，旧窗口订阅收到终止错误。XRING 活动计数静默刷新 |
| [错误](../../emulator/src/error.rs) | `OperationError` 携带 `ErrorCode` 和消息。综合查询保留部分结果。输入序列失败另给出完成步骤和本步送达情况 |
| [硬件](../../emulator/src/hardware.rs) | 设备预设、写入校验、读数和 CLI 共享单位、范围和分量定义。硬件适配负责 QMP 转换 |
| [安装](../../emulator/src/install.rs) | 逐实例绑定运行会话。成功区分跳过、已接受、已确认。失败保留拒绝或读回失败的回执。安装和查询都不会自行重连 |
| [快应用数据](../../emulator/src/guest/data.rs) | 导入前检查文件与设备目录重名。暂存名按实际剩余路径长度生成。同一次运行、同一应用的生命周期变更和数据写操作跨进程互斥，包含导出 |

## 调整前的审查结果

工程管理的主体可以保留。设备侧最突出的问题是按内部服务划分用户入口。查看状态需要跑好几条命令，文件、终端、运行诊断和持久配置却都归在 `tools` 下。其中有些问题会影响任何直接使用 Rust 的客户端。

本轮阅读了 [CLI 全部 9 个源码文件](../../apps/cli/src/)及相关 Rust 调用链，在 Windows 上检查了本地程序的帮助和参数解析。下文分开记录命令行观察和代码审查结论。此前云端的设备实测见[首批审查记录](https://github.com/cciccicu/VelaLab/blob/26ad19a131d9ec4dbb0a35f4236daf4ade28346d/FINDINGS.md)，以下判断来自改动前的代码和命令行。

### 命令行直接观察

- **帮助缺少实例名。** `velalab device lab quickapp status --help` 给出的用法是 `velalab.exe device quickapp status [PACKAGE]`，照抄会报缺少 `<NAME>`。本地共 54 个嵌套入口受影响，含 `tools` 18、`sensor` 12、`quickapp` 10、`canopus` 8、`watchface` 3、`interconnect` 3。云端 I01 的 50 个是当时版本的计数。
- **日志参数容易误用。** `logs --source quickapp` 读保存记录，加 `--online` 读一次实时记录，加 `--follow` 持续读实时记录。同时传后两个选项反而报互斥。使用者还得知道两条路径看到的历史范围不同，见 G09。
- **帮助列出实际不可用的选择。** `init quickapp --help` 仍列出 Canopus 模板和其他工程的目标选项。`toolchain update --help` 展示 `--path`，但更新会拒绝外部路径。`toolchain install` 列出 EasyFace，实际仅支持检查。对应判断见[工程初始化](../../crates/project/src/init.rs)和[工具管理](../../crates/project/src/toolchain/manage.rs)。

### 沿调用链发现的问题

| 使用场景 | 当前行为与影响 | 修改位置 |
|---|---|---|
| 断开伴侣后查看资源 | `quickapp list`、`watchface list`、`canopus info/list` 在内置连接丢失或为空时可能发起连接，改变正在观察的状态。外部 AstroBox 接管时已有独立保护 | [伴侣连接](../../emulator/companion/src/lib.rs) |
| 停用后重新启用服务 | `tools enable --setup en_US` → `tools disable` → `tools enable`。停用保留设置，最后一步却用空值覆盖开发初始化设置。当时的文档要求再次传入，容易误解。另有首次保存停用配置丢失的问题 G01 | [CLI 配置](../../apps/cli/src/instances.rs)、[Rust 配置](../../emulator/src/guest/install.rs) |
| 固件失去响应 | `tools diag` 先读设备应答、内核和偏好，再取宿主 QEMU 内存与累计 CPU 时间。设备端失败会挡住宿主测量 | [诊断](../../emulator/src/guest/diagnostics.rs) |
| 判断快应用能否使用 | `quickapp list` 读伴侣的安装登记，`quickapp status` 读设备程序清单、任务和日志。只看其中一条很难解释“文件存在但没登记”或“有任务但页面未知” | [快应用命令](../../apps/cli/src/device/quickapp.rs)、[设备任务](../../emulator/src/guest/apps.rs) |
| 判断设备和模块状态 | Rust 已返回会话、复位代次、退出原因，CLI 的 `status` 没有展示。Canopus 的错误提示让用户去列表看 `activation_error`，列表却没有这一列，见 I05、A06 | [设备状态](../../apps/cli/src/device.rs)、[模块列表](../../apps/cli/src/device.rs) |
| 按包名继续读消息 | `interconnect messages` 接受 `--after`，却丢弃结果里的 `next`。筛选后这一批可以没有匹配项，但全局序号已经前进 | [消息输出](../../apps/cli/src/device/interconnect.rs)、[消息记录](../../emulator/companion/src/interconnect.rs) |
| 查询硬件能力 | CLI 直接区分 BES 和 XRING，用户要理解 `battery-level` 和 `battery` 的平台差异。硬件输入、采样计数和固件消费情况也容易混淆，见 A03、H02、H04 | [硬件输出](../../apps/cli/src/device/hardware.rs)、[硬件模型](../../emulator/src/sensors.rs) |
| 确认使用了哪套工具 | `toolchain check` 成功时只展示类型、版本和就绪结论，省略了已解析的实际工具路径。通用参数 `--path` 也容易与工程路径混淆 | [工具链输出](../../apps/cli/src/toolchain.rs) |

## 一、Rust 公共接口

影响多个客户端的行为由 Rust 统一处理。保留 [Host、Device、Session 和模拟器图形界面的调用约定](../RUST.md#模拟器图形界面接口约定)。按能力提供有明确类型的查询和操作，避免让 Rust 跟着 MCP 的工具数拆分，或把所有操作塞进一个字符串 `action` 分发器。

1. **只读查询。** 由伴侣层区分使用现有连接和主动建立连接。查询不能触发连接、配对、切换伴侣、唤醒或调整日志级别。保留约定的开机自动连接和校时。连接不可用时说明缺失的证据，不能把未知当成空列表。
2. **状态与诊断。** 将宿主进程测量从 Guest 调用中拆出。按需汇总运行、调试、资源和最近故障，任务表、寄存器、存储明细单独请求。保持 `status()` 和状态订阅轻量，避免窗口每次刷新都访问设备文件或扫描日志。设备无响应时仍能在宿主查看状态并停机。
3. **资源查询。** 快应用按包名关联安装登记、程序文件、PID 和最近页面事件。Canopus 汇总安装资源、运行节点、框架应答、目标、版本和模块状态。某项取不到时保留其他结果并标明原因。查任务或正常退出应用仍可独立使用设备端能力。
4. **持久配置。** 区分未指定、显式修改和显式清除。仅启停调试服务时保留已有初始化设置，移除服务才一并清除。分别呈现保存值与本次运行是否生效。`debug` 属于本次启动，应用事件日志由调用者显式开启。
5. **日志与硬件。** 同一日志类别按设备状态选择实时或保存记录，返回来源、范围、续读位置和缺口。实时读取失败要报告原因，不能静默改读旧文件。按机型提供可读写的硬件项、单位和范围，保留百分比、电压、负载等物理差异。
6. **安装和回执。** 三类资源共用[已有安装流程](../../emulator/src/install.rs)。在同一份已读取的产物上核对期望类型再部署。分清跳过、已接受、已确认、待重启、拒绝和读回失败。构建、安装、启动、选中表盘、激活模块分别可控。
7. **连续操作和错误。** 区分发送前失败、已经发出、结果未知。旧操作序列不能跨运行会话或固件复位继续。单次手势与窗口订阅保持既有语义。底层返回错误类别及相关状态，具体命令和下一步提示由各客户端生成。

## 二、CLI

保留 `velalab device <实例名>` 和终端常用的短命令。默认输出让人能直接读懂的摘要，详细数据按需展开。以下按使用场景整理，最终拼写见 [CLI](../CLI.md)。

| 原入口 | 整理后 | 行为 |
|---|---|---|
| `status`、`faults`、`tools status/info/diag/tasks/storage` | `status`，可加 `--details` | 默认显示运行、连接、校时、服务配置与应答、资源和故障摘要。展示会话、复位代次和最近退出原因。任务表、寄存器、挂载点和调试端口按需查看 |
| 创建时的 `--tools`、`tools enable/disable/remove` | `emulator config <实例名>`，创建时也可给初值 | 将启用服务与授权开发初始化分开。停机修改后显示保存结果和生效时机 |
| `tools ls/stat/get/put/mkdir/mv/rm` | `files` 下保留熟悉的短动词 | 区分设备路径、本地路径和覆盖规则。文件操作无需了解 Guest Tools 的传输方式 |
| `tools shell`、`nsh`、`tools gdb` | `shell [命令]`、显式串口选项、独立的 `gdb` | 保留交互终端和单条命令。串口仅支持单条命令，明确启用条件，不自动切换通道。GDB 输出仍供调试器使用 |
| `tools app-events` | `enable-app-events` | 明示本次开机会请求 INFO，部分固件会覆盖 DEBUG。普通读日志不改变设置 |
| `logs --source … --online`、`--follow` | `logs --source …`，持续读取加 `--follow` | 省略分类仍看宿主收集的串口、模拟器和蓝牙输出。固件日志标明实际来源、截断和断档 |
| `quickapp list/status` | `quickapp list [包名]` | 一次展示安装、任务与最近页面事件。启动回执说明是否已入队，任务号和日志都不能证明页面此刻可见 |
| `canopus status/info/list`、`rollback --cancel-pending` | `canopus status`、`switch-generation`、`cancel-pending` | 状态中显示模块激活错误码。切换到另一代和取消待生效切换使用独立动词 |
| `install 文件` | `quickapp install`、`watchface install`、`canopus install` | 安装入口归入资源。只给快应用和二进制表盘提供内容核对。已有 CLI 批量安装能力独立处理，不扩展到其他操作 |
| `sensor` | `hardware` | 一处查看本机支持的运动、环境、定位、电池和供电输入。设置时直接使用相应物理量和单位 |
| `interconnect messages` | `messages`、`--cursor 会话:序号`、`--follow` | 续读时能取得会话和下一位置，即使筛选结果为空。标明历史缺失范围 |
| `wake`、`tap`、`swipe`、`button`、`crown` | 保留独立命令 | 一次手势可直接输入。终端无须构造动作数组 |

**工程和帮助。** 保留 `init`、`build`、`inspect`、`targets`、`unpack`、`toolchain`。初始化按工程类型展示可用选项。工具链按检查、安装、更新、移除列出适用工具，使用明确的工具路径参数，如 `--tool-path`。检查结果展示实际选择的版本和路径，区分内置、受管、外部工具与自定义构建。嵌套帮助保留所有必需的上级参数，示例能直接照着输入。

**代码组织。** [设备命令入口](../../apps/cli/src/device.rs)负责解析和分发。把状态展示、日志跟随、资源命令和文件操作放在各自模块，减少一个分支同时处理查询、设备判断和表格渲染的情况。CLI 自己处理帮助、表格、交互终端和退出码。

## 三、模拟器 MCP

原 42 个工具已合并为[23 个工具](MCP-DESIGN.md#工具与参数)。MCP 专注单设备自动化。工程、构建和工具链继续由 CLI 提供。

- **组织工具。** 同一资源的操作通过 `action` 选择，只需一次查询的工具直接接受查询条件。把实例配置、生命周期、观测和运行时设置分清。安装分别进入 `device_quickapp`、`device_watchface`、`device_canopus`，只传一个实例。
- **查询结果。** `device_status` 默认给摘要，可用 `include` 和 `storage` 请求明细。日志、快应用与 Canopus 查询使用 Rust 提供的结果，无需调用者选择 `online`、`runtime` 或 `diagnostics`。结构化保留缺失原因、游标、回执和错误。
- **动作与参数。** 按各动作的实际要求声明和解析参数。省略必填值不能触发状态变更，例如 GNSS 明确传 `null` 才表示撤去信号，见 I08。工具同时包含查询和修改时不整体标为只读。
- **连续交互。** `device_interact` 按顺序处理 `actions`，`delay` 使用宿主机单调时钟，计入步骤位置，不计入发送次数。不提供虚拟时间加速。失败即停止，明确失败步骤和发送是否可判定，避免按 `sent` 盲目重发，见 I06。

## 维护边界

- [模拟器入口](../../emulator/src/lib.rs) 保留公开类型和三个句柄。实例目录与创建、配置、概览、蓝牙请求、连续交互和硬件输入由各自模块实现。当前接口与[桌面窗口约定](../RUST.md#模拟器图形界面接口约定)一起审查。
- [CLI](../../apps/cli/src/main.rs) 和 [MCP](../../apps/emulator-mcp/src/main.rs) 各自注册入口，并在各自的功能模块里解释参数和展示结果。MCP 的工具声明、输入输出和示例一同维护。
- [接口冻结](../DESIGN.md#接口冻结)只约束云端 Agent。云端可独立完成内部修复，涉及接口变更的发现列为建议，交由本地处理。

## 本轮实测

在 Windows x64 的手环 9 原厂固件 `n66@3.1.32` 上，首次保存停用配置后再启停服务，初始化语言保留。安装快应用后按内容比较跳过了重复安装，断开内置伴侣仍可见程序、PID 和最近页面，连续查询没有重连。暂停固件时能读取 QEMU 资源，实时日志报告超时。MCP 延时中复位会中止序列，单独的回环测试确认按下后收不到回执时报告 `unknown`。文件名被截成同名时导出和清理都在写入前停止。

第二轮仍用 `n66@3.1.32`。CLI 安装后，MCP 重复安装返回 `skipped`，核对 7 个文件。断开内置伴侣后两种安装都返回 `companion_disconnected`，查询仍能读到程序。255 字节路径的 612000 字节文件经导入和导出后内容一致。备份与设备目录同名时，排序在前的文件也没有落盘。CLI 导入期间从 MCP 启动同一包返回 `busy`。回环测试分别模拟建立连接前失败、按下后丢失回执，结果为 `not_sent` 和 `unknown`。

第三轮在 `n66@3.1.32` 上验证快应用安装与跳过、按包名筛选和消息游标续读。断开伴侣并临时移走测试应用的清单后，仍能查到同一 PID。无清单时重启应用，超时回执保留了 `already_stopped` 和 `launch_queued`。恢复清单后启动成功。在 `p67@3.101.043` 上，测试程序将唤醒前的屏幕读数设为熄灭，第一次点击后通过 QMP 复位，管理进程以 `session_changed` 拒绝第二次点击。
