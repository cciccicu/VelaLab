# 原生服务与固件适配

[操作说明](../../docs/GUEST_TOOLS.md) · [实测范围](../../docs/GUEST_RESULTS.md) · [按机型和固件登记的配置](../src/guest/profile/catalog.rs)

## 启动与撤销

在新建实例时加 `--debug-service enabled`，或对停机实例执行 `velalab emulator config 名称 --debug-service enabled`。需要自动初始化时另加 `--setup zh_CN`。停用、移除和本次调试启动的区别见[服务配置](../../docs/GUEST_TOOLS.md#分开选择服务和开发初始化)。

一次构建生成 `libexec/velalab-guest.elf`，用于所有已验证的 Cortex-M 目标。设备只执行 ELF 中可装载的代码。DWARF 符号留在宿主。原厂固件仍负责启动、调度、文件系统、属性、设备驱动和应用。

1. 宿主[持有实例和启动锁](../src/guest/install.rs)，按预设与版本精确查表，校验实例原厂 `vela_ap.bin` 的完整 SHA-256。找不到条目或校验失败则拒绝启用。普通实例走原来的启动路径。
2. [启动卷处理](../src/guest/romfs.rs)检查 `NSHInitVol` 或 `etc` 的 ROMFS 校验和与 `init.d/rcS`。在 `set +e` 后插入一次 NSH `exec`，参数为扩展 ROM 入口，最低位表示 Thumb。调整被移动的 ROMFS 引用与校验和，只使用原扇区内的零填充。不改 OTA、原厂 AP 文件长度、认证逻辑或运行中的指令。
3. 从持久 NOR 启动的配置只在停机时替换对应卷。首次空槽需填入原 AP。仅接受原始卷或可由同一原厂 AP 和入口地址逐字节重建的扩展卷，包括此前按文件顺序整体后移的布局。其他内容保留并报错。从 `-kernel` 重载的配置生成同目录 `guest-ap.bin`。关闭或移除时恢复原始启动卷或删除派生文件。配置文件与中断标记用于下一次启动前核对状态。
4. QEMU 按实例加载[虚拟设备](https://github.com/cciccicu/qemu-miwear/blob/velalab/hw/arm/velalab-tools.c)。原厂 NSH 调用[入口](main.rs)，校验头部后以固件自己的任务创建接口启动 `velalab`，随即将控制权交回 `rcS`。默认任务优先级 101，高于部分手表启动阶段长期占用 CPU 的优先级 100 FIFO 任务。调试终端低一级。部分型号要根据实测调高优先级。例如 `q63@4.101.020` 的 `miwear` 首次配对时为 102，该组服务使用 104。任务空闲时请求睡眠 80 ms，收到帧后至多连续十次用 1 ms 间隔轮询。实际唤醒由系统节拍和负载决定。
5. 启动管理进程使用只读请求检查原厂系统服务是否已就绪。[启动等待](../src/guest/startup.rs)只观察当次开机和已发布的偏好，不发起配对。[首次配对确认](../src/guest/setup.rs)由伴侣连接流程调用，受实例授权和当前虚拟对端状态约束。关闭蓝牙、没有应用、没有开发框架或启动画面尚未完成，都不构成原生任务的前置条件。故障时仍可用独立的诊断、GDB、QMP 停机或宿主进程控制。

有的程序直接从 XIP 地址读取版本信息。若启动卷根目录的 `.prop` 文件排在 `rcS` 后面，扩展时只重排连续、扁平的 `init.d` 目录。把自链接移到卷末的 32 字节空位，在脚本内插入注释和启动行，其他目录和属性文件留在原处。布局、链接或填充不符合要求时拒绝制备。原厂属性在前的卷继续使用 16 字节扩展。两种方式均重算目录项和卷校验和。

Linux 上核对了 85 份原厂 AP。43 份需要保留后方属性地址，另 42 份沿用原布局。逐文件对比确认所有属性偏移与内容不变、其他文件仅脚本内容改变。手环 11 的 4.100.230 在同一实例、同一开发表盘下，旧布局返回 `-201`，更换布局并按提示更新后，Supervisor 报告精确版本与错误码 0。

[系统就绪检查](../../docs/DEVELOPMENT_SETUP.md#系统启动与画面)与开发初始化分开。普通启动的服务仅获得就绪查询所需的队列操作和只读状态，不带配对、偏好写入或数据库连接地址。原厂系统通过自己的消息队列报告启动会话已释放。只有明确启用开发初始化的实例才执行[原生首启和确认](../../docs/DEVELOPMENT_SETUP.md)。QEMU 提供本机虚拟伴侣等待 Just Works 确认的只读状态。答复前复核当前连接和对端，一轮启动最多提交一次。原厂请求服务、蓝牙框架和原厂提示按适配表选择。`n62w`、`o62gl` 和 `o65m` 的已登记版本核对两处图形并单次按压。原生调用失败只报告原因，不追加按压。

## 资源与通信

| 区域 | 大小 | 用途 |
|---|---:|---|
| ROM | 16 KiB | 只读程序与常量，末尾 1 KiB 为 ABI、初始化参数和地址对 |
| RAM + 0 | 16 KiB | 单帧请求与应答，含 24 B 帧头 |
| RAM + 0x4000 | 16 B MMIO | 设备标记、占用整帧及回送长度、QEMU 虚拟时间 |
| RAM + 0x5000 | 8 KiB | 元数据工作区、终端握手、设置事件。自 +0x5800 起预留 6 KiB 栈，限可指定栈地址的任务 API |

RAM 两段合计 24 KiB。通常的 ROM/RAM 基址为 `0x0a000000` 与 `0x2a000000`，另有一组 `0x2f000000` 与 `0x3b000000`。QEMU 只接收已知地址对，显式检查现有映射冲突。额外内存不加入普通用户堆，不调整 MPU、主频、应用内存限制或调度器。TCB、VFS 和临时运行的 `sh` 仍消耗固件资源。未启用时没有对应的 QEMU 设备、映射、端口或任务。

[协议](wire.rs)为小端。每帧六个 u32 字段依次为总长度、`VLT2`、请求号、操作、带符号状态和参数。虚拟硬件仅处理帧边界、所有权和时钟，不解析路径、任务或命令。接收完整后，固件读取长度取得唯一所有权。写回应答长度交还，短写断开。连接已关闭的应答作废。复位断开连接并清空所有权。调试时读消息 RAM 即可，直接读取长度寄存器会改变所有权。

协议版本 13 新增 `Wake`，由界面线程调用原厂亮屏接口。详见[唤醒屏幕](../../docs/SYSTEM_SETTINGS.md#唤醒屏幕)。

协议版本 12 将[原厂提醒的核对与确认](../../docs/DEVELOPMENT_SETUP.md#如何确认一次配对)放在同一个 `SetupConfirmation` 回调，移除单独的待答查询。只在原厂提醒服务以成功帧明确返回 `NO_PAIR_REQUEST` 时保留本次开机的答复机会。蓝牙框架的同值状态、传输错误、地址不符、排队取消和超时都不能触发重新提交。此版本需配套重建宿主和 Guest Tools。

`AppPage` 和 `AppExit` 仅在启用调试服务时可按包名查询和请求[原厂应用退出](../../docs/APP_LIFECYCLE.md)。参数仅回报是否找到该包对应的页面，退出完成另查任务。包名常驻 RAM +0x5600，长度 1 至 255 字节，末尾另补零。

 `Preference` 成功响应在参数中携带固件运行值。数据区前 4 字节为独立的回读错误码，零表示成功，其后为已发布的属性内容。空内容表示尚未发布。宿主与 Guest Tools 需要从同一版本构建。

[宿主库](../src/guest.rs)先检查版本、构建标记、固件标识与挑战值。每个运行实例的[管理进程](../src/guest/mailbox.rs)持有 QEMU 的 Guest Tools 连接，客户端经管理接口在内存中排队。客户端断开时释放通道，未接收完整回复的底层连接随即丢弃。长文件在已确认块之间让出通道，排队期间沿用原操作的截止时间。终端每步释放通道。跨步操作检查运行会话和任务启动时的虚拟毫秒值，避免在同一 QEMU 复位后接着写。不能由缺少应答推断写入未执行。

- [文件](fs.rs)调用 NuttX VFS。临时文件与最终改名由[宿主](../src/guest/files.rs)安排。无裸分区并发写入。
- [系统设置](../../docs/SYSTEM_SETTINGS.md)在调试启动并且固件通过适配时可由内部测试调用。原生任务的完成状态在 RAM +0x5410，私有主题和订阅者在 +0x5440。事件仅引用这片常驻工作区，不能引用调用者的栈或可复用的请求帧。调试服务不会在每次开机重写用户设置。
- [调试终端](shell.rs)为当前启动按需创建独立 `sh`，单独文件表和 8 KiB 栈。以两个私有 FIFO 接到虚拟通道，不占用默认串口。打开握手与取消使用同一原子状态。终端关闭时若子任务尚未接好三个描述符，服务标记取消并保留 FIFO，直到子任务确认取消。期间新会话得到 `EBUSY`，迟到的任务不会执行命令或接入下一会话。启动时未授权调试，设备端也拒绝打开终端。
- [日志](kmsg.rs)仅在证实每次打开各有独立读游标时允许读内核缓冲区。其他固件从活动文件读取。仅前台返回路径可用原厂内置的 `offline_log sync` 促使生命周期事件落盘，按内置命令的优先级 100 和 4096 B 栈调度一次。不抢占交互终端。[宿主](../src/guest/logs.rs)在游标中记录文件位置、末尾摘要和末条记录的字节数。续读时核对重叠内容，将跨批的异常和调用栈拼回上一条记录，报告轮转、缺口和截断。
- 在默认关闭 INFO 且实测缺失快应用生命周期的构建上，`Logging.enable_info` 可登记原厂 `setlogmask(int)` 或内置命令入口。仅在已授权开发初始化且本次开机第一次显式调用 `enable_app_events`（CLI 的 `enable-app-events`，MCP 的 `device_enable_app_events`）时增加 INFO 位。原厂有的构建会在 `rcS` 之后重设日志，故不直接在 `rcS` 中处理。这里的 `setlogmask(0)` 会写入零，不能用作只读查询。有普通函数时使用交换返回的旧值保留其他位。仅有内置命令入口的 `o65@3.100.105` 固定传入 `setlogmask i` 的参数，系统级别设为 INFO。后续不干涉手工设定。没有通用命令入口，也不为此启动 NSH。
- [系统监测](../src/guest/diagnostics.rs)在宿主解析 `/proc`。快应用安装目录按已安装包的实际 VFS 结构解析，日志以组件、包名和事件格式解析。能力差异不分散到各条 CLI 和 MCP 命令。

## 上游参考与证据边界

Apache NuttX 的 [NSH 初始化](https://nuttx.apache.org/docs/10.3.0/applications/nsh/installation.html)和 [etc ROMFS](https://nuttx.apache.org/docs/12.7.0/guides/etcromfs.html) 说明了启动卷和 `rcS` 的通常用途。[任务控制](https://nuttx.apache.org/docs/latest/reference/user/01_task_control.html)和 [PROCFS](https://nuttx.apache.org/docs/latest/os/filesystem/procfs.html) 可用于理解调度和状态文件。各版原厂固件的配置、结构体和可用符号须单独核对。上游说明不证明注册表中的地址、布局、配对行为或应用支持。

## 加入预设或新版本

先按[模拟器接入说明](../../docs/DEVICES.md#加入另一款设备)让普通固件正常启动。下述改动仅针对 Guest Tools。没有匹配项时保留普通模拟能力。

1. 从新建实例的原始 `vela_ap.bin` 取完整摘要，并核实 AP 的代码装载基址。设备代码以偶数指令地址登记在 [catalog.rs](../src/guest/profile/catalog.rs)。导入顺序与调用约定由共用 [abi.rs](abi.rs) 定义，打包时统一设置 Thumb 位。构建标记用于发现混用的宿主与 ELF，不用于认证。
2. 若与已有条目的 AP 完全相同，仍需核对装载位置、NOR 槽或重载方式、结构布局、可用内存窗、日志行为、配对方式和设置表。确认都相同时按[固件目录](../src/firmware/catalog.rs)中的完整包登记。先由机型预设选中可用版本，再以 OTA 的 SHA-256 选择只读服务表，安装或读取服务信号前仍需核对实际 AP。不要按名称前缀或相似版本推断。
   - 同一个包供多块板使用时，只在各板的版本列表引用同一固件。例如 `n66` 与 `n66nfc` 的 3.1.32。不再按板名增加 Guest 分支。
   - 同一 AP 封装在不同 OTA 中时，在该 AP 的 `bind` 中并列登记完整包。例如手环 10 Pro 大陆版与 TC 的 3.101.028。包的来源、摘要和大小仍分别核对。
   - `each_installed_package_has_one_reviewed_ap` 检查包映射是否唯一、有没有未使用的记录。`shared_profiles_do_not_extend_a_boards_ota_list` 检查共享不会扩大板型支持范围。每个组合都需另行新建实例验证。
3. 若 AP 不同，为该固件登记独立摘要与导入表。选择已验证的数据布局和任务 API。`STAT24`、`STAT32` 表示 `struct stat` 的文件长度字段偏移。`NUTTX_12_7` 还调整实时时钟编号。有些 LTO 版本保留 `task_spawn` 而没有可用的普通 `nxthread_create`。还要从原厂调用方核对参数顺序。若链接时已消除固定为空的栈地址参数，第四个参数直接是栈大小，应选 `TaskApi::Allocated`。主任务和临时终端均由 NuttX 分配栈。三种任务 ABI 由同一导入表标记，不能在运行时逐个尝试。在显式关闭标准流会触发回溯的固件中，登记 `fcntl` 以在创建终端前使用 `FD_CLOEXEC`。
4. 通过固件的 NuttX 内置应用、命令表和相应公开实现核对参数、返回值、数据布局，尤其是 64 位文件偏移和时钟。离线比较工具只报告候选，不写配置、不启动实例。无唯一匹配、编译器改变了函数体或 API 不同，都需要单独复核。
5. 先按上文启用调试服务，启动后用 `velalab device 名称 status --challenge 314159` 核对回显，再核对挂载、文件、诊断、终端和复位。实测不同打开者读同一批日志是否互不消耗。未证实前用 `log: saved(None)`。固件命令表中已有 `offline_log` 且单独验证过 `sync` 时可登记它的入口。独立读游标验证通过后改用 `log: RING`。若不主动调整就能观察前台与页面事件，无须登记日志级别接口。自动初始化可独立从 `pairing: None` 开始，只有实际观察到本地配对画面并验证两个按钮的区域和图形后才登记。每个预设都需做全新实例测试。
6. 若确实新增底层 ABI 或内存窗，只在对应的共用边界增补支持和测试。已有 API、布局和配对方式可复用时，只需修改注册表。不要在应用、文件、日志解析、终端或客户端里按型号切换。

### 实例

下面比较已提取的两组原厂 AP，文件名为示例。末尾参数可省略，提供时会复核候选是否与已经登记的新目标冲突。

```bash
cargo run --release --locked -p velalab-emulator --example guest_port -- \
  n66@3.1.32 n66-32.ap 0x0c100000 n66-35.ap 0x0c100000 n66@3.1.35
cargo run --release --locked -p velalab-emulator --example guest_port -- \
  p62@4.103.055 p62.ap 0x101c0000 p62lte.ap 0x101c0000 p62lte@4.113.071
```

普通构建的 [27 个预设](../../docs/DEVICES.md)共使用 72 份不同的 AP。手环 9、10、11 的普通版和 NFC 版分别共用 3、5、8 个版本的 AP。相同的 AP 只登记一次服务地址。不同版本的 AP 分别按原始摘要核对，不能按板名套用相近版本的地址。用[目录导出和完整包核对](../../scripts/firmware/README.md)可统计当前构建的组合与 AP。

第一组 23 项里 21 项可得到唯一候选，`rmdir` 和 `mkfifo` 需单独核对。第二组的 Watch S5 46mm eSIM 为新增固件，22 项里 15 项有唯一候选。`p62lte@4.113.071` 的专属配置见 [p62.rs](../src/guest/profile/catalog/p62.rs)。登记 AP 摘要和 22 个不同的固件地址，复用 `NUTTX_12_7`、`ROUND_480`、内核日志读取和已有启动方式。该机型和一批适配在 `a59ddc4` 一同引入。这个提交也包含数款设备需要的共用内存窗和启动卷处理。复用现有组合无需再次修改这些机制。短前缀比较不能证明 ABI 匹配或可用，实际启动和在线文件传输是独立检查。

### 验证

```bash
bash scripts/test-guest-rom.sh
cargo test --locked -p velalab-emulator --lib
cargo test --locked -p velalab-emulator --lib foreign_volume_never_publishes_a_recovery_marker -- --ignored
cargo test --locked -p velalab-emulator --example guest_port
cargo run --release --locked -p velalab-emulator --example guest_matrix -- --unpaired n66@3.1.32
cargo run --release --locked -p velalab-emulator --example guest_matrix -- n66@3.1.32
```

`foreign_volume_never_publishes_a_recovery_marker` 需要设备端 ELF 和手环 9 的 3.1.32 全量 OTA。它在临时实例中修改启动卷的一个字节，确认安装被拒绝、没有写入待恢复状态且 NOR 原样保留，然后核对正常安装和移除可逆。

[全量验证程序](../examples/guest_matrix.rs)从当前目录查找已构建的 `bin/` 和 `libexec/`。用 `--all` 代替目标列表会依次建机、启动、采集证据、停机。`--unpaired` 在初次配对前验证单独启用服务。首轮基础检查成功才重启到非调试模式，要求会话更换，重新核对随机应答和跨会话保留的文件，最后停机移除服务。默认使用开发初始化，可加 `--rpk 文件` 验证应用。测试不会额外从终端改写日志级别。画面检查使用单次唤醒与有界帧订阅，保留非黑画面供目视核对。结果写到标准输出，每行一个 JSON。`errors` 与 `optional` 分开，退出码不替代逐项检查。截图保存在本地 `.local/guest-check/`。基础检查失败的实例保留在实例目录供排查。单个目标无法创建时记录 `errors.create`，继续验证后续目标。

已启动的独立测试实例可以另跑 `bash scripts/test-guest-terminal.sh 名称 --transfer` 和 `bash scripts/test-guest-tools.sh 名称 --restart`。先启用调试服务，再用 `velalab device 名称 start --debug` 启动。第二条会重启设备，不重新开启调试。两条脚本只在设备上使用临时测试文件，测试中断后按输出位置检查遗留文件。
