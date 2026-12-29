# VelaLab 命令行

按[构建说明](BUILD.md)准备程序。以下示例假设 `bin` 已加入 PATH。在 Windows 工作区根目录也可以用 `.\bin\velalab.exe`。任一层加 `--help` 查看参数。

## 快速开始

在已有工程目录执行 `velalab inspect`，或在准备好的空目录中初始化。以下示例以小米手环 9 Pro 为目标。

```sh
velalab init watchface --target xmb9p --id 921736407
velalab build
velalab inspect dist/watchface.face
velalab emulator create n67@3.1.190 lab9
velalab device lab9 start
velalab device lab9 screenshot screen.png
```

上面的普通实例首次配对时，查看截图并在设备上确认。无图形界面时可用 `velalab device lab9 tap X Y` 点击确认按钮。不同固件以实际画面为准。之后用同一名称操作这台设备。

```sh
velalab device lab9 status
velalab device lab9 install dist/watchface.face
velalab device lab9 watchface list
velalab device lab9 watchface set 921736407
velalab device lab9 set-time "2026-12-31 23:58:00"
velalab device lab9 wake
velalab device lab9 screenshot preview.png
velalab device lab9 stop
```

## 工程和构建

| 命令 | 用途 |
|---|---|
| `init quickapp` | 创建快应用。可用 `--id` 指定包名，用 `--version` 或 `--path` 指定 Toolkit |
| `init watchface` | 创建动态时钟，默认目标 `xmb10`。将表盘 ID 和目标记入 `velalab.json` |
| `init canopus` | 从已安装的 SDK 初始化模块。`--template` 可选 `c`、`rust`、`c-ui`、`rust-ui`，默认 `c` |
| `inspect [路径]` | 列出目录或工作区中的工程，也可直接检查 RPK、表盘或 Canopus 包。用 `--target` 核对 Canopus 固件目标 |
| `targets [watchface或canopus]` | 省略类型时从当前工程推断。指定类型时列出全部目标，加 `--project 路径` 可按工程筛选 |
| `build [路径]` | 构建指定工程。表盘和 Canopus 默认写入 `dist/`，快应用保留构建器的输出位置。可用 `-o 目录` 或 `--output 目录` 指定产物目录 |
| `unpack 文件 [-o 目录]` | 解包表盘的图片、脚本和清单。默认新建同名无扩展名目录 |

初始化只在当前目录写入模板，不创建外层目录，不覆盖同名文件。新工程在根目录的 `velalab.json` 声明 `type`，可选 `quickapp`、`watchface` 或 `canopus`。可直接用工程目录、`velalab.json` 或具体入口构建。已有官方工程无需补配置，打开时不会改写文件。构建、安装、启动彼此独立。

- 工程路径 优先使用检测返回的具体文件。目录或本地 `.code-workspace` 只在唯一候选时可直接使用。支持 JSONC 注释、多根、嵌套工程和同目录多个入口。跳过依赖、常见生成目录及目录符号链接。主表盘下的 `AOD` 息屏工程不单列为候选。检测不会执行 JS。构建时独占该工程，多个进程争用时会报错，检查仍可单独执行。
- 快应用默认构建调试版，加 `--release` 使用发布配置。表盘和 Canopus 直接构建发布版。
- 表盘默认使用内置 Rust 编译器。可用 `--id` 和 `--target` 覆盖项目设置。ID 为十进制字符串，保留前导零。传统 `.fprj` 可按 DeviceType 和画布筛选目标，`manifest.xml` 与 `wfDef.json` 需明确指定资源目标。资源目标与模拟器预设的对应关系见[设备清单](DEVICES.md)。
- 在 Windows 使用 EasyFace 时添加 `--compiler easyface --path C:\EasyFace\Compiler.exe`，仅适用于 `.fprj`。工具由用户合法取得。若同目录存在 `adb.exe` 会拒绝运行。将所选工程及其 AOD 子工程复制到临时目录，排除旧产物、其他表盘工程和 adb，清除子进程 PATH 后按 `Compiler.exe -b 工程文件 输出目录 输出文件名 ID` 调用。对已知头部布局使用用户给出的 1 到 10 位十进制 ID 并读回验证。工程引用的素材应位于入口目录内。

### 快应用工程

在准备好的空目录执行以下命令。首次安装共享工具需要 Node.js 和 npm，日常构建只需要 Node.js 和已安装的 Toolkit。

```sh
velalab toolchain install quickapp
velalab init quickapp --id com.example.clock
velalab build
velalab build --release --output ../packages
```

最后一条命令需要准备发布签名。官方默认在 `sign/release/` 下查找 `private.pem` 和 `certificate.pem`，也支持直接放在 `sign/` 下。

新工程只生成 `src/`、`.gitignore` 和内容为 `{"type":"quickapp"}` 的 `velalab.json`。应用包名、版本、设备类型、页面入口仍写在 `src/manifest.json`。需要 npm 依赖时可自行添加 `package.json` 并安装。添加依赖、脚本或本地 Toolkit 都不会改变默认构建方式。

- 默认用 Node.js 调用官方 `VelaUxBuilder`。所选清单决定源码目录，`--release` 决定编译模式。其余编译选项由官方 `quickapp.config.js` 管理。两种模式都沿用官方 JSC 默认值。显式启用字节码时可在该文件中写 `module.exports = { enableJsc: true }`。
- 官方默认将中间代码写入 `build/`，将本次 RPK 写入 `dist/`。两种模式都会整目录替换这两个输出目录。需要保留包时用 `--output` 导出到它们之外。自定义 `outputPath` 和 `releasePath` 应使用工程内相互独立的目录，避开源码和签名目录。构建成功后直接读取构建器返回的 RPK 路径。
- 同一工程有多个入口时可用 `velalab build extra/manifest.json` 选定入口。工程根目录的 `velalab.json` 或 `quickapp.config.js` 可让非标准入口共用工程设置。单独的上级 `package.json` 不会接管产物目录。构建会核对 RPK 根清单的包名和 `versionCode`。要完整检查包内容，请使用 `velalab inspect 文件.rpk`。

如果原工程需要 npm 脚本或其他构建程序，在 `velalab.json` 中按模式显式指定。下面展示两种写法。

```json
{
  "type": "quickapp",
  "build": {
    "debug": "npm run build",
    "release": {
      "command": "npm run release",
      "artifact": "out/clock.rpk"
    }
  }
}
```

命令在工程根目录执行，Windows 使用 `cmd.exe`，Linux 使用 `/bin/sh`。多入口脚本可以从环境变量 `VELALAB_ENTRY` 读取所选 `manifest.json` 的绝对路径。字符串写法要求 `dist/` 顶层有唯一新增或更新的 RPK。自定义位置或多个产物时用 `artifact` 指定文件。未配置的模式仍使用官方构建器。已配置命令的模式不能同时传入 `--path` 或 `--version`。自定义命令自行管理工具和依赖，执行失败或没有新包时直接报错。

## 工具链

```sh
velalab toolchain list
velalab toolchain check
velalab toolchain install quickapp@2.0.5
velalab toolchain check canopus --language rust
velalab toolchain install canopus --language c
velalab toolchain update quickapp
velalab toolchain remove quickapp@2.0.5
```

- `check`、`install`、`update` 省略类型时使用当前工程，也可用 `--project` 指定工程。类型后加 `@版本` 选择具体版本。用 `check easyface --path 路径` 检查外部编译器。内置表盘编译器随 VelaLab 更新。
- 共享 AIoT Toolkit 和 Canopus SDK 按版本独立存放。更新保留其他版本，移除只处理对应的受管版本。Canopus 的更新和移除不清理公用宿主编译器。存放位置见[程序与数据目录](BUILD.md#程序与数据目录)。
- 快应用首次默认安装 Toolkit 2.0.5 和 JSC 1.0.8。没有指定版本时使用已安装的最高受管版本。受管 JSC 只在启用时加载。外部 Toolkit 按自己的规则加载 JSC。VelaLab 不修改外部工具或向工程写入依赖。
- 在 `velalab.json` 用 `"toolkit": "2.0.5"` 固定版本，或用 `"toolkitPath": "node_modules/aiot-toolkit"` 选择外部包。Canopus 使用 `sdk`、`sdkPath` 和 `target`。配置文件中的路径相对于工程根目录。命令行显式指定的版本或路径会取代工程的工具选择。
- `toolchain check` 会实际加载构建器，并检查工程声明的依赖。如果调试和发布都使用自定义命令，且未另选工具，检查会说明依赖由命令管理，不执行脚本。安装共享工具和常规构建都不要求先装齐所有开发依赖。

## 模拟器与设备

| 命令 | 用途 |
|---|---|
| `emulator presets` | 列出预设、常用别名、[屏幕宽高、形状与圆角半径](DEVICES.md#屏幕形状与遮罩)及固件。R 的单位是像素，首个固件为默认版本 |
| `emulator list` | 列出已有实例、固件与运行状态 |
| `emulator create 预设 名称` | 从原厂全量 OTA 创建独立实例，不预装快应用。可指定 `n67@3.1.190`，或用 `xmb9p` 选标准版。可加 `--ota 文件` 使用本地原厂全量固件 |
| `emulator delete 名称` | 删除已停止的实例及其存档 |

仅创建时的预设参数接受 AstroBox 别名。设备操作始终指定实例名。更多创建选项见[构建说明](BUILD.md)。

创建时加 `--tools` 表示启用[原生 Guest Tools](GUEST_TOOLS.md)并授权自动确认本实例的首次虚拟配对和开发初始化，默认初始语言 `zh_CN`，已配对的设备保留现有语言。已有实例可停机后只启用服务，保留原来的初始化流程。

下面每行都加 `velalab device 名称` 前缀。

| 操作 | 说明 |
|---|---|
| `start`、`stop`、`restart` | 默认等待固件启动就绪，启动或重启可加 `--no-wait` 提前返回、加 `--debug` 在本次启动开放本机 GDB 和串口。停止或重启可加 `--force` 处理无响应实例 |
| `status`、`logs [-n 数量]` | 查看运行状态或串口、模拟器、蓝牙输出。每类默认 40 行 |
| `logs --source quickapp`、`logs --source system` | 快应用 Console 与 JS 调用栈，或全部系统日志。按文件顺序取最后 1 至 500 条，默认 40 条。加 `--errors` 时先筛出异常 |
| `faults` | 当前 CPU 寄存器、本次运行最后一次 QMP 复位和串口中的异常。独立于原生服务 |
| `tools status`、`tools enable [--setup [语言]]`、`tools disable`、`tools remove` | 查看本地设置或在停机时切换服务。`--setup` 的授权与创建时的 `--tools` 相同 |
| `tools info [整数]`、`tools diag`、`tools tasks`、`tools storage 路径` | 在线回显、时钟与内存池、任务与栈、指定挂载点空间 |
| `tools ls [路径]`、`tools stat 路径`、`tools mkdir 路径`、`tools mv 路径 新路径`、`tools rm 路径` | 运行中的设备目录、属性和文件操作。删除目录要求为空 |
| `tools get 设备路径 本地文件`、`tools put 本地文件 设备路径 [--replace]` | 分帧读写，下载到新文件，上传显式指定替换才允许覆盖 |
| `tools shell [命令]`、`tools gdb` | 本次以 `--debug` 启动时可用。交互终端或单条命令，生成会话专用的 GDB 命令文件 |
| `logs --source quickapp --online` | 在线日志，页面切换用 `navigation`，全部系统日志用 `system`。`--follow` 持续读取，`--errors` 筛选异常 |
| `widget-tree [--details] [--watch] [--at X Y]` | 查看交互状态和裁剪前坐标。`--at` 只显示矩形覆盖坐标的节点，`--watch` 随整页变化更新。三个选项可单独使用 |
| `nsh "uname -a"` | 使用本次调试启动的串口。只在收到实时 NSH 提示符后发送命令 |
| `sensor`、`sensor 子命令` | 查看或设置模拟硬件输入，具体机型和单位见[传感器](SENSORS.md) |
| `screenshot [文件]`、`widget-tree` | 保存实时 PNG 或查看当前控件层次。省略文件时写入实例目录的 `screenshot.png`。`--raw` 保留完整矩形画布 |
| `wake`、`tap X Y`、`swipe X Y X2 Y2` | 亮屏、点按或滑动。后两者可加 `--duration 毫秒` 指定时长，或加 `--raw` 放开屏幕轮廓限制 |
| `button 按键`、`crown 步数` | 按实体键或旋转表冠。按键可加 `--duration 毫秒`，表冠可用负数 |
| `set-time 时间` | 本地时间如 `09:30`、`"2026-12-31 23:58:00"` 或带偏移的 RFC 3339。仅给时分时使用电脑当天日期 |
| `install 文件` | 自动识别 RPK、表盘和 Canopus。仅此操作可用逗号分隔多个实例，如 `velalab device lab9,lab10 install demo.rpk` |
| `install 文件 --if-changed` | 在线核对 RPK 或表盘内容，相同则跳过安装，安装后复核 |
| `quickapp status`、`quickapp stop 包名`、`quickapp restart 包名 [--page 页面]` | 核对任务、状态和页面，确认前台后正常退出，重启后返回新任务号 |
| `quickapp data 包名` | 查看实际程序和数据位置。应用退出后可追加 `export 文件` 导出备份、`import 文件` 导入同包名的 ZIP，或 `clear` 清理数据 |
| `canopus status` | 在线检查 Manager 资源、注册表大小、收件箱和运行节点 |
| `quickapp list`、`quickapp launch 包名 [--page 页面]`、`quickapp remove 包名` | 查询、启动和卸载快应用 |
| `watchface list`、`watchface set ID`、`watchface remove ID` | 查询、切换和卸载表盘 |
| `canopus info`、`canopus list` | 查询设备报告的固件目标、框架和已装模块 |
| `canopus enable ID`、`canopus disable ID`、`canopus activate ID` | 启用、禁用和激活模块 |
| `canopus rollback ID [--cancel-pending]`、`canopus remove ID` | 回退、取消待生效的切换或移除模块 |

每次开机后，模拟器在后台连接并自动校时一次。普通启动返回后，首次使用仍可能等待屏幕上的配对确认。此时可以截图、点按和查询状态。启用 Guest Tools 时，默认启动会核对原生应答。若授权开发初始化，还会等待发送校时、读取固件保存的语言和时区。`--no-wait` 可提前返回。`start --timeout 120` 和 `restart --timeout 120` 将本次等待上限设为 120 秒。超时会结束这次等待，后台继续启动、连接和校时。可用 `status` 或 `logs` 查看进度。手动设时会等开机校时结束，所有时间按宿主机时区显示。后续重连不再校时。模拟器退出时释放连接，保留配对。

`status` 显示最近发送的时间和开机校时错误。设备没有提供校时完成回执，核对实际显示请查看表盘。CLI 正常输出文本或表格，失败向标准错误输出原因并返回非零。多台安装按设备报告结果，任一失败则整体返回非零。

### 截图与触控范围

截图按[机型屏幕轮廓](DEVICES.md#屏幕形状与遮罩)裁剪，外侧像素完全透明。图片保留设备的原始宽高和坐标，左上角为 `(0, 0)`。点按和长按检查触点，直线滑动仅在按下前检查起点和终点。任一端点越界，整次滑动都不会发送。

例如手环 10 的屏幕为 212×520，最上方一行仅能点击 x 为 94 至 117 的位置。调试屏幕边缘时可在单次命令中加 `--raw`。

```powershell
velalab device band10 screenshot visible.png
velalab device band10 screenshot full.png --raw
velalab device band10 tap 0 0 --raw
velalab device band10 swipe 0 0 106 260 --raw
```

设备离线时截图会直接报错。`--raw` 允许在矩形画布内操作，坐标仍须满足 `0 ≤ x < 宽度`、`0 ≤ y < 高度`。

### 从快应用日志定位错误

```powershell
velalab device lab9 logs --source quickapp -n 80
velalab device lab9 logs --source navigation -n 40
velalab device lab9 logs --source system -n 20
```

`quickapp` 包含应用输出、生命周期、JS 引擎错误及固件记录的堆栈。手环 9 Pro 与手环 10 上 `console.log` 和 `console.info` 都记为 INFO。行号来自设备执行的代码。不同应用共用固件日志，时间按固件原文显示，校时前后可能跳变。

宿主只读解析实例镜像内当前日志文件，运行中或停机后均可用。固件落盘有延迟，文件可能包含上一次开机记录。日志轮换后不会拼接历史压缩包。查不到日志文件时会报出具体路径。排查早期开机故障时省略 `--source` 查看串口和宿主输出。

### 调试固件

普通启动不开调试端口。需要 NSH 时在已关机的实例上连续执行下面两行，已开机则显式使用 `restart`。手环 9 Pro 的 NSH 只在启动早期响应。

```powershell
velalab device lab9 start --debug --no-wait
velalab device lab9 nsh "uname -a"
```

`start` 和 `status` 会列出本次启动的两个本机地址。用支持 ARM 的 GDB 执行输出中的 `target remote 127.0.0.1:端口`、`info registers pc`、`detach`。调试器暂停 CPU 期间设备服务也会暂停。串口同时保存到本次运行日志，可用 TCP 终端直接连接。NSH 的命令输出可能与启动消息交错。未出现提示符时不发送命令。下次普通开机恢复为纯日志串口。

详见[开发实例操作与常见失败](GUEST_TOOLS.md)。在线操作要求该固件具备相应能力，见[实测表](GUEST_RESULTS.md)。

## Canopus

工程入口为 `Canopus.toml`，同目录的 `Canopus.<变体>.toml` 可按文件选择。直接指定该工程目录时优先使用主清单。从工作区根目录可运行以下示例。

```sh
app=examples/canopus/hydration
target=xiaomi-band-11-4.100.179
velalab toolchain check --project "$app"
velalab targets canopus --project "$app"
velalab build "$app" --target "$target" -o out
velalab inspect "out/lab_water-1.0.0-$target.canopus" --target "$target"
```

构建库固定为 Canopus 0.2.1。宿主直接调用 Rust 库、Clang 和 LLD。Rust 模块还使用 Cargo、rustc、llvm-ar 和 `thumbv8m.main-none-eabi`。Windows x64 和 Linux 共用构建逻辑。检查或构建不会安装主机工具。Cargo 按工程配置解析依赖并执行构建脚本，构建前请确认信任工程及其依赖。离线环境应提前准备依赖缓存。

- Canopus SDK 的选择顺序为 `--path`、环境变量 `CANOPUS_ROOT`、VelaLab 受管版本。前两项应指向含 `sdk/c` 与 `targets` 的 SDK 根目录，路径无效时直接报错。工具路径优先显式 `CC`、`LD`、`AR`、`CARGO`、`RUSTC`，再查受管工具和 PATH。
- 默认受管 SDK 为 `0.2.1+cc4eb43`。检查或安装指定版本时使用 `canopus@0.2.1+e311190`，初始化、目标查询或构建时使用 `--version 0.2.1+e311190`。也可通过 `--path` 指定相同的本地 SDK。
- 只有一个可选固件时可直接构建。有多项时应从 `targets` 选择完整的固件目标。部署到指定实例前，先核对 `device 名称 canopus info` 报告的目标。逗号分隔多个完整目标可构建多目标包，安装时只选择与设备完全一致的一项。
- `inspect` 无需 SDK。它读取原生 TAR，包括上游的多目标包，检查 CMI2、哈希、ARM ELF、模块描述符、有效资源和翻译。指定目标时仅对选中的 ELF 和生效资源附加详细解析。CLI 显示模块 ID、可用的版本信息和固件目标。设备更新以 CMI2 里的整数版本码为准。
- 四个编号含义不同。`target_pack_revision` 对应 SDK 目标包，`module_abi` 为其目标接口，`canopus_abi` 为公共模块 ABI，`framework_revision` 来自正在运行的 Supervisor。安装前先匹配完整 `target_id`。设备未向 CQD1 提供固件哈希，CMI2 中的固件哈希由设备在暂存时核对。
- Rust 的 `CanopusInfo.locale_or_scan_summary` 原样保留 CQD1 偏移 32 的数值。b12b70d 的 Supervisor 在此写扫描摘要，e311190 与 cc4eb43 写语言编号，无法仅凭相同的框架修订号认定其含义。

Windows 准备、Aeris、资源、启动管理器及设备复验见 [Canopus 开发指南](CANOPUS.md)。

## 回执与故障

CLI 区分已确认、已接收但还未确认、需要重启和失败。下表列出模拟器 MCP 的结构化字段，便于自动化核对实际设备状态。

| 可见结果 | 如何判断 |
|---|---|
| `quickapp_launch` 的 `sent=true` 或 `device_set_time` 的 `time_sent` | 已发出请求。用截图或控件树核对实际效果 |
| 错误对象有 `error`，没有 `accepted`，批量结果中也没有该设备的 `result` | 没有可用的成功回执。可能是输入或配对问题、传输中断、对端拒绝或不支持。超时后需先查询设备 |
| `accepted=false, confirmed=false` | 已收到明确的 CPC2 失败或拒绝回执，见 `result` 及设备诊断 |
| `accepted=true, confirmed=false` | 已收到回执。请求可能仍在排队，或读到的是旧版本、待生效状态、缺失版本等。需结合 `error` 和 `reboot_required` 判断 |
| `accepted=true, confirmed=true` | 读到了本次操作对应的目标状态。启用配置与实际运行分别确认 |
| `reboot_required=true` | Supervisor 明确要求重启。可与已确认的启用或禁用配置同时出现。模拟器不会代为重启 |
| `reboot_required=null` | 没有足够信息判断重启需求。`Completed` 回执对应 `false` |

CLI 的 `device 名称 install` 和模拟器 MCP 的 `device_install` 先检查文件并保留同一份字节，再逐个安装到指定实例。重复实例和无效产物在发送前拒绝，单台失败不阻止后续设备。每台设备的安装和读回均在同一管理请求及蓝牙会话锁内执行。快应用安装后要读到唯一匹配包名和版本的应用。同名多条会报错，旧版本或未列出返回 `confirmed=false`。

表盘安装必须读回指定 ID，有版本时也必须匹配。设备省略版本时仍返回真实条目，无法确认更新已替换旧版本。`Device::install_watchface` 和 `Device::watchfaces` 使用同一个 `Watchface` 类型，`version_code` 来自设备。若未报告唯一的当前表盘，列表的 `current` 为 `null`。切换必须读回选中，卸载必须读回目标已消失。固件可能自行选中新安装的表盘，模拟器不追加切换命令。

Canopus 通过 CPC2 分块传输。安装前须取得 Supervisor 的完整 `target_id` 并在包内精确匹配。查询失败、目标缺失或不匹配时停止，不从机型推断。若 Supervisor 报告 `safe_mode=true`，在传输任何原生包数据前拒绝安装。其他管理操作仍由 Supervisor 分别裁决。模块请求返回 `Rejected`、`Disallowed`、`Failed` 时，CLI 报错，模拟器 MCP 的 `structuredContent` 保留 `accepted=false`、`confirmed=false` 和小写 `result`。`supervisor` 为可选的 CQD1 快照，其 `error_code` 是 Supervisor 最近错误码。`Failed` 时还尝试查询 `observed`，其中 `activation_error` 为模块自己的有符号错误码。诊断中断不抹掉原回执，纯通信超时不推断设备拒绝。原生安装保留 AstroBox 的分块校验、逐块确认与失败清理。安装和管理命令的最终请求都保留原始回执。`result` 为 `accepted`、`queued` 或 `running` 时不依据旧记录确认成功，`reboot_required=null`。只有 `completed` 和 `reboot_required` 进入成功确认。正常回执的 `observed` 是实际模块记录，尚未回读或已移除时为 `null`。

- 安装核对 `target_id`、模块 ID、`requested_version` 和安装状态。明确要求重启或有待切换标志时，旧代记录不能确认新包。版本码相同的内容变更无法通过列表识别，发布更新应递增版本码。
- 回滚和取消共用 Supervisor 的切换命令。模拟器先在同一连接锁下查询待切换标志。已排期时再次请求回滚会报错。要取消待生效的更新或回滚，CLI 在 `rollback` 后加 `--cancel-pending`，模拟器 MCP 调用 `canopus_manage` 并指定 `action="cancel_pending"`。排期后须重启并复查版本。取消要求版本未变且待切换标志清零。
- 启用只认已启用、就绪、活跃或启动常驻状态，禁用只认已禁用。单独的“已安装”状态不能区分启动意图，`enabled` 保留 `null`。禁用待重启与待移除不能作为最终状态。
- 激活须读到活跃或启动常驻、无激活错误、无待切换标志，并且该次激活没有被延迟到重启后。移除需要在完整列表中确认目标消失。模拟器不为安装或启用附加激活请求。

如果管理进程已经收到成功回执，但随后查询中断，模拟器 MCP 的 `structuredContent` 会保留回执。例如以下为一次启用请求的字段示例，省略了错误消息中的具体路径和原因。

```json
{"instance":"dev1","id":"ui_demo","accepted":true,"confirmed":false,"reboot_required":true,"error":"readback_failed","message":"启用模块 ui_demo 后读回查询中断"}
```

批量部署发生同样情况时，该设备同时有 `result`、`error` 和 `message`。Rust 客户端可从 `anyhow::Error` 用 `downcast_ref::<velalab_emulator::install::ReadbackFailure>()` 读取 ID、重启要求和原因。若管理连接中断导致调用端收不到回执，结果只报告错误。请先查询列表再决定是否重试。

## 接入模拟器 MCP

将客户端的命令设为 `libexec/velalab-emulator-mcp` 的绝对路径，Windows 上加 `.exe`。默认使用 stdio。附加参数 `--http 17867` 可在 `http://127.0.0.1:17867/mcp` 提供本地 Streamable HTTP。完整工具和参数见 [模拟器 MCP 工具目录](EMULATOR-MCP.md)。

在终端运行 `velalab build /work/app` 构建快应用。将输出的 RPK 路径传给模拟器 MCP 的 `device_install`。实例应已启动并配对，安装到单台时 `instances` 也使用数组。以下是 `tools/call` 的 `params`。

```json
{"name":"device_install","arguments":{"path":"/work/app/dist/org.vela.keytrial.debug.1.0.rpk","instances":["dev1","dev2"]}}
```

读取 `structuredContent.devices` 核对每台设备的回执。部分安装失败时 `isError` 为 `true`，`failed` 给出失败台数，已完成的设备结果仍保留。

需要直接嵌入应用时，请参考 [Rust 库调用示例](RUST.md#从工程到产物)。
