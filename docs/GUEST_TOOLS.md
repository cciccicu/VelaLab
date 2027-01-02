# Guest Tools

在一个原厂固件实例里启动独立的 NuttX 任务。宿主通过专用虚拟设备提交请求。文件、时钟、任务和终端由运行中的固件提供。**不需要 Canopus、特定表盘、已安装的快应用、桌面或 GDB。**

- [按机型和固件选择设备](DEVICES.md)
- [启动、通信与新固件适配](../emulator/guest/README.md)
- [Rust 接口](RUST.md) · [模拟器 MCP](EMULATOR-MCP.md) · [命令行](CLI.md)

## 先启动一台

按[构建说明](BUILD.md)同时构建 QEMU、宿主和设备程序。Linux 和 macOS 可从仓库根目录执行以下命令。没有本地固件缓存时，创建实例会读取预设指定的原厂全量 OTA，也可用 `--ota 路径` 指定本地文件。小米手环 12（`r66`、`r66nfc`、`r66tc`）各板型只支持本地导入，必须用 `--ota 路径` 指定原厂全量 OTA，不会下载或使用缓存。

```bash
rustup target add thumbv7m-none-eabi
bash scripts/build-unix.sh --release --guest --fetch
v=./bin/velalab
"$v" emulator create n66@3.1.32 lab9 --debug-service enabled --setup zh_CN
"$v" device lab9 start --debug
"$v" device lab9 status --challenge 314159 --details
"$v" device lab9 shell "uname -a"
"$v" device lab9 screenshot
```

Windows PowerShell 使用 `.\scripts\build.ps1 -Guest`，另按[构建说明](BUILD.md#windows-qemu)生成包含虚拟设备的 QEMU。下文以 `velalab` 代表 `.\bin\velalab.exe` 或 `./bin/velalab`。示例设备名为 `lab9`，已占用时另取名字。

`status --challenge 数字` 要求设备返回给定的 u32。另传一个数，核对回显、累计请求数、固件运行时间和 QEMU 虚拟时间。`status --tasks` 可看到名为 `velalab` 的原生任务。`velalab emulator config lab9` 仅读本地设置。服务的实际响应可用 `velalab device lab9 status` 查看。

### 分开选择服务和开发初始化

调试服务、开发初始化是持久的实例设置。创建时可直接指定，之后要先停止实例再修改。下表中的配置命令都在下次启动生效。

| 需要的行为 | 做法 |
|---|---|
| 保留原厂流程 | `velalab emulator create n66@3.1.32 lab9`。无需构建设备程序 |
| 只启用原生服务 | 在普通实例上执行 `velalab emulator config lab9 --debug-service enabled`。首次配对仍手动确认 |
| 授权开发初始化 | `velalab emulator config lab9 --debug-service enabled --setup zh_CN`。显式指定语言，单独使用 `--setup` 不会启用服务 |
| 取消开发初始化 | `velalab emulator config lab9 --clear-setup`，保留服务设置 |
| 停用服务 | `velalab emulator config lab9 --debug-service disabled`，恢复启动卷。再次设为 `enabled` 会沿用已保存的初始化设置 |
| 移除服务及其设置 | `velalab emulator config lab9 --debug-service removed`，无须先停用 |

仅在需要本次启动的调试终端、串口或 GDB 时，给 `velalab device lab9 start` 或 `restart` 加 `--debug`。普通文件和监测操作无需这个选项。

启用后冷启动和固件复位都由原厂启动脚本创建任务。宿主不会替卡住的实例重启。停用或移除不回滚已完成的配对、偏好、安装内容和用户文件。要从首次开机流程开始，请另建实例。

开发初始化包含两段独立操作。

1. 原生任务只在缺值时设置新手引导状态和初始时区。固件有独立的应用列表教学标志时，也只补齐缺失值。
2. 宿主只对本实例虚拟伴侣发起的首次配对请求提交一次确认。优先由原厂服务或蓝牙框架处理。`n62w`、`o62gl` 和 `o65m` 的已登记版本只核对原厂配对提示并单次按压。各版本的语言、配对及提醒差异见[开发初始化](DEVELOPMENT_SETUP.md)。

调试启动时，[系统设置](SYSTEM_SETTINGS.md)可通过设备端服务读取、修改和提交。当前提供内部实现和[机型设置目录](SETTINGS_CATALOG.md)。

等待式 `start` 会核对原生应答。授权开发初始化后，伴侣只在首次虚拟配对时发送初始语言。已配对的设备保留用户选择的语言，每次开机仍按宿主时区校时。固件可能会把请求的语言映射到其他区域，实际结果以 `status --details` 读到的偏好为准。启动返回的偏好是固件采样值。校时入队后，固件可能还在返回上次保存的时区。依赖新时区的操作应再读设备偏好确认。`persist.system_tz_offset` 是固件原值，不能直接当作秒数。

启动时，管理进程独立观察启动、连接和校时。客户端等待两次相隔至少 300 ms 虚拟时间且内容相同的完整语言和时区读数。`start` 和 `restart` 可用 `--timeout 秒数` 限制本次等待，或用 `--no-wait` 提前返回。等待超时不影响后台初始化，也不会重新发送配对或校时请求。

## 在线文件

以下修改只发生在运行实例的文件系统。路径从设备根目录开始，大小写、只读挂载、权限和可用空间由固件决定。按实例操作，避免在运行时另行挂载或写入底层镜像。

```text
velalab device lab9 files ls /
velalab device lab9 status --storage /data
velalab device lab9 files mkdir /data/example
velalab device lab9 files put README.md "/data/example/中文 1.md"
velalab device lab9 files stat "/data/example/中文 1.md"
velalab device lab9 files mv "/data/example/中文 1.md" /data/example/check.md
velalab device lab9 files get /data/example/check.md downloaded.md
velalab device lab9 files rm /data/example/check.md
velalab device lab9 files rm /data/example
```

- 使用 UTF-8 绝对路径，最长 255 字节。省去末尾斜线、`.`、`..` 和重复分隔符。`ls` 可浏览挂载点。部分固件在列目录时会截短长文件名。完整列目录和备份会检查整个目录的重复名称。MCP 分页仅检查本次读取的目录项。普通文件操作不写 `/dev` 或 `/proc`，也不把设备节点当作普通文件复制。动态 `/proc` 报告只支持单帧快照。
- 快应用数据导入按目标固件能完整列出的 UTF-8 名称长度检查每一级目录和文件名。已验证的 n66 3.1.32、3.1.35、o66 3.1.33 和 p67 3.101.043 为 95 字节，o65m 3.110.078 为 96 字节。跨设备恢复时先把 ZIP 中过长的条目改短。已有文件被截短时，按原始完整路径改名再导出或清理。这项限制只用于快应用数据恢复。
- 普通安装与按内容核对均检查 RPK 解压后的完整路径长度。已安装的包优先采用实际程序目录。首次安装按已验证的固件目录计算，例如 p67 3.101.043 使用 /data/app/，n67 3.1.190 使用 /data/quickapp/app/。
- `get` 创建新的宿主文件。`put` 允许空文件，按帧写同一目录下独占创建的暂存文件，核对上传长度和宿主文件修改时间后改名。传输期间请勿改写源文件。暂存名随剩余空间缩短，目标路径可用满 255 个 UTF-8 字节。暂存名冲突时会直接报告错误。默认不覆盖，确实需要替换时加 `--replace`。`mv` 只能在同一文件系统内移动，不覆盖。`rm` 删除单个文件或空目录。
- `ENOENT`、`EACCES`、`ENOSPC` 等保留固件错误。某些文件系统写满时返回 `EINVAL`，检查同时报告的可用字节。通信中断时结果可能未知，先查目标和提示的暂存路径，确认后再处理。没有后台重放。元数据检查不能保证多个并发写者之间的快照一致性。

## 快应用和表盘

```text
velalab device lab9 quickapp install ./app.rpk --if-changed
velalab device lab9 quickapp list
velalab device lab9 quickapp restart com.example.demo
velalab device lab9 quickapp list com.example.demo
velalab device lab9 quickapp data com.example.demo
velalab device lab9 quickapp stop com.example.demo
velalab device lab9 quickapp data com.example.demo export demo.zip
velalab device lab9 quickapp data com.example.demo clear
velalab device lab9 quickapp data com.example.demo import demo.zip
velalab device lab9 quickapp remove com.example.demo
```

将路径和包名换成实际工程。导入导出和清理只针对已安装、已退出的应用。先运行应用以产生数据。`clear` 会删除数据，需要备份时先确认导出成功。导入校验完整 ZIP、包名、目录层次、相对路径和解压总量，拒绝覆盖同包已有文件。多文件操作不具备整体回滚能力，中断后按报错位置检查。备份不含程序和全局安装索引。导入按设备实际目录布局预检路径。备份文件与设备目录同名时，在首次写入前返回 `path_already_exists`。

- 安装、卸载和 `quickapp launch` 复用模拟伴侣，需配对并有对应固件服务。`--if-changed` 是可选的在线核对。先看列表，再核对 RPK 文件集合和各文件内容，或核对已安装表盘资源。完全相同才跳过。其余情况仍交给原有安装器，安装后读回验证。保留原厂版本限制，改变文件内容可能需要提高版本。该选项不用于 Canopus 模块。
- `quickapp list [包名]` 按包名合并安装登记、程序文件、任务和最近页面。调试服务读取设备上 `/data/app` 或 `/data/quickapp/app` 下的 `manifest.json`，忽略空目录。程序文件可见与安装服务登记是两种不同的证据。是否在运行以包名完全匹配的任务为准。最近状态、路径和显示事件来自日志，可能延迟、轮转或缺失。页面事件未知时显示 `-`。某项来源不可用时会说明缺失原因。`data` 和 `stop` 无需内置伴侣。`restart` 先通过内置伴侣核对安装，再退出、启动并等到任务出现。判断首帧是否显示还需查看画面。
- `p67@3.101.043` 和 `o65m@3.110.078`、`3.110.075`、`3.110.029` 的原厂默认日志缺少应用事件。需要记录这些事件时，在授权开发初始化的实例上，启动应用前执行 `velalab device lab9 enable-app-events`。本次开机首次请求会给系统日志增加 INFO，后续请求保留手动设置。`o65@3.100.105` 只有内置命令入口，会将系统日志级别设为 INFO，可能覆盖已有的 DEBUG。`quickapp launch` 和 `quickapp restart` 都不会修改日志级别。
- 快应用是共享系统进程内的任务。已核实[原厂按包名退出](APP_LIFECYCLE.md)的固件上，`stop` 核对同名任务后请求页面管理器正常结束该应用，等原任务消失。无需唤醒、日志或返回手势。查不到页面或请求超时均不会改用手势。只有预先标为前台返回的固件会核对日志、前台及当前任务页面后发送返回，遇到缓冲日志可请求原厂 `offline_log sync`。这条路径可能受日志、页面栈和应用拦截返回的影响。两种路径均不终止共享进程。`restart` 仍在启动请求前唤醒屏幕，避免 Home 键退出刚打开的应用。
- `watchface list`、`watchface set ID` 和 `watchface remove ID` 仍走原有协议。表盘通过切换管理，先切回其他可用表盘再移除。`canopus status` 可用在线文件检查 [Manager 资源与运行节点](CANOPUS.md#在模拟器上验证)。

导出、还原、清理期间，其他 VelaLab 客户端对同一运行中同一包的安装、卸载、启动、停止、重启或另一项数据操作会收到 `busy`。固件自主启动、外部伴侣和直接文件操作不参与应用级互斥。

## 监测和调试

| 命令后缀 | 来源和含义 |
|---|---|
| `status --details` | 固件版本、设备负载和内存池、原生任务负载和栈水位、偏好、设备实时时钟、宿主时间、QEMU 进程 RSS 与累计 CPU 时间，当前寄存器和历史故障记录 |
| `status --tasks` | 任务号、组、优先级、状态、CPU 和栈水位。缺项显示 `-`。任务可能在采样时退出 |
| `status --storage /data` | 该路径所在文件系统的 `statfs` 读数 |
| `shell` | 本次 `--debug` 下使用内置 NSH，逐行发送，`exit` 退出。另一个 CLI 可以同时传文件 |
| `shell "pwd"` | 单条命令，最多 1024 字节、15 秒和 1 MiB 输出。结束表示标准流已关闭，不能据此推定命令成功 |
| `logs --source quickapp --follow` | 持续读取，`--errors` 只保留错误和已识别异常。省略 `--follow` 只取一批，`--source system` 查看全系统 |
| `widget-tree --details --watch` | 观察活动层、控件状态、坐标和变化。此路径沿用宿主的 LVGL 观测，无需原生服务 |
| `logs --source navigation --follow` | 按固件日志顺序查看系统页面管理器、快应用状态、页面路由与可见性事件。保留事件原文、任务号和时间 |
| `widget-tree --at 96 198 --details` | 列出裁剪后矩形包含像素 (96, 198) 的节点及交互状态，不发送触摸 |

`status --details` 通过服务任务本身的 `/proc/self` 读取负载和栈，用 `StackBase` 与 `StackSize` 核对整个可用范围是否位于扩展 RAM。部分固件的任务创建接口不接收栈地址，栈由 NuttX 分配，读数为 `false` 属正常结果。`status --tasks` 会继续枚举其他任务，遍历也消耗设备 CPU，两个负载样本的时刻不同。栈水位是固件报告的历史使用量。

单次读取遇到尚未稳定的页面可能返回 `widget_pending`。`--watch` 会等到排版完成并取得有变化的稳定样本。熄屏、会话更换、无效地址和读取错误直接报告。

`--at` 的结果可能包含多层重叠控件。`Clickable` 是本地标志，`PressLock` 表示离开范围也能维持按压，`AdvancedHitTest` 表示可能有自定义命中区。几何筛选无法判断遮挡、圆角和事件是否真的被消费。设备响应需通过触摸后的 `Pressed`、文本或页面变化核对。

`navigation` 把原厂 `pagemanager` 和已识别的两种快应用页面日志放到同一时间线上，可与 `widget-tree --watch` 对照。系统视图编号随固件而变。事件可能延迟、被覆盖或根本没有输出。不能把最后一条创建记录当作当前前台应用。

指定日志分类后，运行中且已启用调试服务的实例读取实时日志，其余情况读取保存的日志。实时读取失败会直接报错。`--follow` 需要实时服务。部分固件通过独立游标读取 `/dev/kmsg`，其余固件首次读取活动文件末尾最多 256 KiB。这个窗口先于错误筛选生效。遇到轮转、断档或行数截断时查看提示。若上一条记录在下一批才收到异常或堆栈，会再显示一次补全后的记录。

固件关闭 INFO 时可在临时调试实例显式执行 `shell "setlogmask i"`，这会改变系统日志级别。终端每实例一个，未正常关闭且没有新请求时，约 30 秒虚拟时间后回收。启动中的子任务需要先确认取消，期间会报告 `EBUSY`。已经开始执行的命令可能在终端断开后继续运行。

`status --details` 中当前 CPU 的异常号来自 xPSR 的低 9 位。0 表示线程模式，2 是 NMI，3 是 HardFault，15 是 SysTick，16 起为外部中断。串口中的 NuttX 断言、panic 和 BES `### EXCEPTION ###` 是历史现场。固件保存的 xPSR 可能属于被打断的上下文，当前 CPU 也可能已复位。复位分类来自 QMP，不能单凭 `guest-reset` 判断根因。没有异常记录不能排除故障。

### 连接 Guest Tools 源码断点

```bash
./bin/velalab device lab9 gdb > .local/lab9.gdb
gdb-multiarch -x .local/lab9.gdb
```

在 GDB 中执行 `hbreak velalab_dispatch` 和 `continue`，另一终端运行 `velalab device lab9 status --challenge 938245`。该命令先查询状态，再发送指定的回显值，首次命中可能是状态查询。用 `vl-header` 查看请求头、`bt` 查看设备程序调用栈，再用 `detach` 放行。暂停过久会触发宿主超时。命令文件包含本次端口和实际加载地址，重启后重新生成。符号只覆盖本项目设备程序。

无需 Guest Tools 也可用 `status` 查看宿主状态和故障记录，用 `logs` 查看宿主收集的日志，或在调试启动后用 `shell --serial "uname -a"` 访问固件串口。停止走独立 QMP 通道，必要时 `stop --force` 按进程身份强制结束，有丢失未落盘写入的风险。所有调试端口仅供可信本机开发环境使用，不向网络转发。

## 通过 MCP 操作

使用 `emulator_instances` 创建实例，`emulator_config` 修改设置，`device_lifecycle` 启停。用 `device_status` 查询状态、任务和存储空间，`device_logs` 续读日志，`device_files` 管理文件，`device_shell` 执行单条命令。请求应用事件使用 `device_enable_app_events`。安装分别归入 `device_quickapp`、`device_watchface` 和 `device_canopus` 的 `install` 动作。具体请求见[模拟器 MCP](EMULATOR-MCP.md)。

## 调试会话的 NSH 命令清单

内部 `Session::nsh_commands()` 在已启用调试的会话中执行一次原厂 `help`，按解释器命令和 `Builtin Apps` 两组返回排序去重的名称。同名项可同时出现在两组。它不逐项试运行，也不读取 AP 中疑似命令的字符串。未知表头、明显诊断、未结束的行和通信失败返回错误。原厂帮助没有总数或校验码，完整换行处截断无法只靠文本排除。名称存在不保证当前权限可以执行。

沿用本文已启动的 lab9 和同一 `VELALAB_HOME`。

```sh
VELALAB_TEST_DEVICE=lab9 cargo test --locked -p velalab-emulator --lib stock_nsh_commands -- --ignored --nocapture
```

Linux x86_64 实测手环 9 的 3.1.32 返回 62 条解释器命令、35 个内置应用。另在 REDMI Watch 5 的 3.100.102 冷启后直接读取原厂帮助，得到 75 条命令、36 个内置应用。两台的帮助内容均以实际固件为准。[官方镜像](OFFICIAL.md)通过 ADB 独立读取，不共用 Guest Tools。
