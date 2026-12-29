# Guest Tools

在一个原厂固件实例里启动独立的 NuttX 任务。宿主通过专用虚拟设备提交请求。文件、时钟、任务和终端由运行中的固件提供。**不需要 Canopus、特定表盘、已安装的快应用、桌面或 GDB。**

- [按机型和固件查实测结果](GUEST_RESULTS.md)
- [启动、通信与新固件适配](../emulator/guest/README.md)
- [Rust 接口](RUST.md) · [模拟器 MCP](EMULATOR-MCP.md) · [命令行](CLI.md)

## 先启动一台

按[构建说明](BUILD.md)同时构建 QEMU、宿主和设备程序。Linux x86_64 可从仓库根目录执行以下命令。没有本地固件缓存时，创建实例会读取预设指定的原厂全量 OTA，也可用 `--ota 路径` 指定本地文件。

```bash
rustup target add thumbv7m-none-eabi
bash scripts/build-linux.sh --release --guest --fetch
v=./bin/velalab
"$v" emulator create n66@3.1.32 lab9 --tools
"$v" device lab9 start --debug
"$v" device lab9 tools info 314159
"$v" device lab9 tools diag
"$v" device lab9 tools shell "uname -a"
"$v" device lab9 screenshot
```

Windows PowerShell 使用 `.\scripts\build.ps1 -Guest`，另按[构建说明](BUILD.md#windows-qemu)生成包含虚拟设备的 QEMU。下文以 `velalab` 代表 `.\bin\velalab.exe` 或 `./bin/velalab`。示例设备名为 `lab9`，已占用时另取名字。

`tools info` 要求设备返回给定的 u32。另传一个数，核对回显、累计请求数、固件运行时间和 QEMU 虚拟时间。`tools tasks` 可看到名为 `velalab` 的原生任务。`tools status` 仅读本地设置，不能证明服务活着。

### 分开选择服务和开发初始化

| 需要的行为 | 做法 |
|---|---|
| 保留普通实例的原厂流程 | 创建时省略 `--tools`。无需构建设备程序 |
| 只启用原生服务 | 对已停止的实例执行 `velalab device lab9 tools enable`。首次配对仍手动确认 |
| 授权本实例的开发初始化 | 创建时加 `--tools [语言]`，或停机后执行 `velalab device lab9 tools enable --setup [语言]`。省略语言时使用 `zh_CN` |
| 启用本次调试 | `start --debug` 或 `restart --debug`。每次启动单独选择。只使用文件和监测时可省略 |
| 关闭 | `velalab device lab9 stop` 后执行 `velalab device lab9 tools disable`，恢复启动卷，保留停用的设置 |
| 移除 | 停机后执行 `velalab device lab9 tools remove`，同时移除设置。无须先关闭 |
| 再启用 | 重新执行 `tools enable`，要继续自动初始化则明确加 `--setup` |

启用后冷启动和固件复位都由原厂启动脚本创建任务。宿主不会替卡住的实例重启。关闭或移除不回滚已完成的配对、偏好、安装内容和用户文件。要从首次开机流程开始，请另建实例。

开发初始化包含两段独立操作。

1. 原生任务在首次缺少对应值时通过固件属性服务将新手引导设为已完成，并预填宿主时区名。不改固件认证和配对记录。
2. 宿主在本机虚拟蓝牙的首次配对期间，核对实例、会话和配对框的两处图形，以当前虚拟时钟的推进速度估计一次按压所需的时间。再次核对画面和本机虚拟伴侣后才提交一次确认。时钟停滞、对端变化或无法确认画面都会报错。其余配对、绑定和设置同步都走原厂与模拟伴侣的协议。授权只适用于本实例。没有识别中文文字、切换表盘或用界面启动原生服务的步骤。

等待式 `start` 会核对原生应答。授权开发初始化后，伴侣只在首次虚拟配对时发送初始语言。已配对的设备保留用户选择的语言，每次开机仍按宿主时区校时。固件可能会把请求的语言映射到其他区域，实际结果以 `tools diag` 读到的偏好为准。`persist.system_tz_offset` 是固件原值，不能直接当作秒数。

启动时，管理进程独立观察启动、连接和校时。客户端等待两次相隔至少 300 ms 虚拟时间且内容相同的完整语言和时区读数。`start` 和 `restart` 可用 `--timeout 秒数` 限制本次等待，或用 `--no-wait` 提前返回。等待超时不影响后台初始化，也不会重新发送配对或校时请求。

## 在线文件

以下修改只发生在运行实例的文件系统。路径从设备根目录开始，大小写、只读挂载、权限和可用空间由固件决定。按实例操作，避免在运行时另行挂载或写入底层镜像。

```text
velalab device lab9 tools ls /
velalab device lab9 tools storage /data
velalab device lab9 tools mkdir /data/example
velalab device lab9 tools put README.md "/data/example/中文 1.md"
velalab device lab9 tools stat "/data/example/中文 1.md"
velalab device lab9 tools mv "/data/example/中文 1.md" /data/example/check.md
velalab device lab9 tools get /data/example/check.md downloaded.md
velalab device lab9 tools rm /data/example/check.md
velalab device lab9 tools rm /data/example
```

- 使用 UTF-8 绝对路径，最长 255 字节。省去末尾斜线、`.`、`..` 和重复分隔符。`ls` 可浏览挂载点。普通文件操作不写 `/dev` 或 `/proc`，也不把设备节点当作普通文件复制。动态 `/proc` 报告只支持单帧快照。
- `get` 创建新的宿主文件。`put` 允许空文件，按帧写同一目录下独占创建的 `.vlt-*` 暂存文件，长度核对后改名。默认不覆盖，确实需要替换时加 `--replace`。`mv` 只能在同一文件系统内移动，不覆盖。`rm` 删除单个文件或空目录。
- `ENOENT`、`EACCES`、`ENOSPC` 等保留固件错误。某些文件系统写满时返回 `EINVAL`，检查同时报告的可用字节。通信中断时结果可能未知，先查目标和提示的暂存路径，确认后再处理。没有后台重放。元数据检查不能保证多个并发写者之间的快照一致性。

## 快应用和表盘

```text
velalab device lab9 install ./app.rpk --if-changed
velalab device lab9 quickapp list
velalab device lab9 quickapp restart com.example.demo
velalab device lab9 quickapp status
velalab device lab9 quickapp data com.example.demo
velalab device lab9 quickapp stop com.example.demo
velalab device lab9 quickapp data com.example.demo export demo.zip
velalab device lab9 quickapp data com.example.demo clear
velalab device lab9 quickapp data com.example.demo import demo.zip
velalab device lab9 quickapp remove com.example.demo
```

将路径和包名换成实际工程。导入导出和清理只针对已安装、已退出的应用。先运行应用以产生数据。`clear` 会删除数据，需要备份时先确认导出成功。导入校验完整 ZIP、包名、目录层次、相对路径和解压总量，拒绝覆盖同包已有文件。多文件操作不具备整体回滚能力，中断后按报错位置检查。备份不含程序和全局安装索引。

- 安装、卸载、列表和 `quickapp launch` 复用模拟伴侣，需配对并有对应固件服务。`--if-changed` 是可选的在线核对。先看列表，再核对 RPK 文件集合和各文件内容，或核对已安装表盘资源。完全相同才跳过。其余情况仍交给原有安装器，安装后读回验证。保留原厂版本限制，改变文件内容可能需要提高版本。该选项不用于 Canopus 模块。
- `quickapp status` 组合设备安装列表、精确包名对应的任务号和最近的生命周期记录。运行中以任务为据。最后状态、页面路径和显示或隐藏事件来自固件日志，可能延迟、轮转或缺失。页面事件未知时显示 `-`。`restart` 先安全退出已有任务，再启动并等到任务出现。进程存在早于首帧显示。
- `p67@3.101.043` 和 `o65m@3.110.078`、`3.110.075`、`3.110.029` 的原厂默认日志缺少应用事件。授权开发初始化后，第一次用 `quickapp restart` 启动应用前，服务会为本次开机的系统日志增加 INFO，之后手工修改级别仍然有效。`o65@3.100.105` 只有内置命令入口，同样场景下将本次开机的系统日志级别设为 INFO，可能覆盖更早手工设置的 DEBUG。这些操作都可能改变日志量。仅启用服务、查看状态或使用独立的 `quickapp launch` 都不会修改日志级别。
- 快应用是共享系统进程内的任务。`stop` 先核对任务、前台状态与当前任务的页面，再发送正常返回手势。遇到采用缓冲日志的固件时，服务可请求原厂 `offline_log sync`。只把实际读到的页面事件作为证据。返回手势的时长参考虚拟时钟推进速度。仅有当前任务的页面显示事件、没有页面创建记录时，保留未知的路径，只能返回一次。多层页面须观察到页面销毁和父页面显示才会继续。应用拦截返回、日志不可用或前台无法确认时可能失败。不会终止整个系统进程。`restart` 会在请求启动前唤醒屏幕，避免 Home 键退出刚打开的应用。
- `watchface list`、`watchface set ID` 和 `watchface remove ID` 仍走原有协议。表盘通过切换管理，先切回其他可用表盘再移除。`canopus status` 可用在线文件检查 [Manager 资源与运行节点](CANOPUS.md#在模拟器上验证)。

## 监测和调试

| 命令后缀 | 来源和含义 |
|---|---|
| `tools diag` | 固件版本、设备负载和内存池、原生任务负载和栈水位、偏好、设备实时时钟、宿主时间、QEMU 进程 RSS 与累计 CPU 时间 |
| `tools tasks` | 任务号、组、优先级、状态、CPU 和栈水位。缺项显示 `-`。任务可能在采样时退出 |
| `tools storage /data` | 该路径所在文件系统的 `statfs` 读数 |
| `tools shell` | 本次 `--debug` 下使用内置 NSH，逐行发送，`exit` 退出。另一个 CLI 可以同时传文件 |
| `tools shell "pwd"` | 单条命令，最多 1024 字节、15 秒和 1 MiB 输出。结束表示标准流已关闭，不能据此推定命令成功 |
| `logs --source quickapp --follow` | 持续读取，`--errors` 只保留错误和已识别异常。`--online` 只取一批，`--source system` 查看全系统 |
| `widget-tree --details --watch` | 观察活动层、控件状态、坐标和变化。此路径沿用宿主的 LVGL 观测，无需原生服务 |
| `logs --source navigation --follow` | 按固件日志顺序查看系统页面管理器、快应用状态、页面路由与可见性事件。保留事件原文、任务号和时间 |
| `widget-tree --at 96 198 --details` | 列出裁剪后矩形包含像素 (96, 198) 的节点及交互状态，不发送触摸 |
| `faults` | 宿主直接读取当前 CPU 控制寄存器、本次运行最后一次 QMP 复位和串口末尾 128 KiB 的至多八条已识别异常。停机后仍可查复位与串口记录 |

`tools diag` 通过服务任务本身的 `/proc/self` 读取负载和栈，用 `StackBase` 与 `StackSize` 核对整个可用范围是否位于扩展 RAM。`tools tasks` 会继续枚举其他任务，遍历也消耗设备 CPU，两个负载样本的时刻不同。栈水位是固件报告的历史使用量。

单次读取遇到尚未稳定的页面可能返回 `widget_pending`。`--watch` 会等到排版完成并取得有变化的稳定样本。熄屏、会话更换、无效地址和读取错误直接报告。

`--at` 的结果可能包含多层重叠控件。`Clickable` 是本地标志，`PressLock` 表示离开范围也能维持按压，`AdvancedHitTest` 表示可能有自定义命中区。几何筛选无法判断遮挡、圆角和事件是否真的被消费。设备响应需通过触摸后的 `Pressed`、文本或页面变化核对。

`navigation` 把原厂 `pagemanager` 和已识别的两种快应用页面日志放到同一时间线上，可与 `widget-tree --watch` 对照。系统视图编号随固件而变。事件可能延迟、被覆盖或根本没有输出。不能把最后一条创建记录当作当前前台应用。

仅在经验证的独立读游标固件上读 `/dev/kmsg`，其他固件读取系统保存的活动日志。两者都可能丢失历史。关注轮转、断档和行数截断提示。固件关闭 INFO 时可在临时调试实例显式执行 `tools shell "setlogmask i"`，这会改变系统日志级别。终端每实例一个，未正常关闭且没有新请求时，约 30 秒虚拟时间后回收。启动中的子任务需要先确认取消，期间会报告 `EBUSY`。已经开始执行的命令可能在终端断开后继续运行。

`faults` 中当前 CPU 的异常号来自 xPSR 的低 9 位。0 表示线程模式，2 是 NMI，3 是 HardFault，15 是 SysTick，16 起为外部中断。串口中的 NuttX 断言、panic 和 BES `### EXCEPTION ###` 是历史现场。固件保存的 xPSR 可能属于被打断的上下文，当前 CPU 也可能已复位。复位分类来自 QMP，不能单凭 `guest-reset` 判断根因。没有异常记录不能排除故障。

### 连接 Guest Tools 源码断点

```bash
./bin/velalab device lab9 tools gdb > .local/lab9.gdb
gdb-multiarch -x .local/lab9.gdb
```

在 GDB 中执行 `hbreak velalab_dispatch` 和 `continue`，另一终端运行 `tools info 938245`。命中后用 `vl-header` 查看请求头、`bt` 查看设备程序调用栈，再用 `detach` 放行。暂停过久会触发宿主超时。命令文件包含本次端口和实际加载地址，重启后重新生成。符号只覆盖本项目设备程序。

`status`、`logs`、`faults`、`stop` 和原有串口 `nsh` 不依赖 Guest Tools。停止走独立 QMP 通道，必要时 `stop --force` 按进程身份强制结束，有丢失未落盘写入的风险。所有调试端口仅供可信本机开发环境使用，不向网络转发。
