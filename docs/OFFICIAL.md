# 官方 Vela 模拟器

**不建议使用官方模拟器进行日常调试，优先选择真机固件模拟器。** 官方模拟器仅支持快应用，运行的是通用 SDK 开发镜像。即使把屏幕尺寸和 DPI 设成与目标机型相同，系统接口、传感器和其他外设的行为仍可能不同。需要用 Inspector 查看快应用组件树或内存时，可以单独使用官方镜像，再回到目标固件验证。

[官方 SDK 模块](../emulator/official/index.mjs) 在独立数据目录中管理开发镜像。原厂实例、Rust 模拟器和 MCP 不会隐式选择这些镜像。

## 命令行和图形端入口

需要 Node.js 24 和 `aiot-toolkit` 2.0.5。默认使用 VelaLab 管理的工具链和用户数据下的 `official` 目录。可用 `--toolkit` 指定 npm 包目录，`--root` 指定独立数据目录。`discover` 只读查看 AIoT IDE 的 SDK。`create` 会下载缺少的组件。

```sh
velalab toolchain install quickapp
velalab official catalog
velalab official create lab50 vela-watch-5.0@20261106 --shape rect --width 336 --height 480 --density 340 --flavor band
velalab official start lab50 --window
```

### 从界面创建

在 VelaLab Emulator UI 或 VS Code 中点「新建设备 → 官方模拟器（不建议使用）」。选镜像和日期，再设定屏幕与名称。确认后按需下载运行时、镜像和调制解调器，显示组件、下载量和速度。可用 `velalab official list` 查询自动分配的名称，如 `sdk-1`。原厂固件设备继续由 `velalab emulator list` 管理。

- 运行时默认按镜像选择。20250716 的两款 5.0 镜像使用 0.1.0，其余当前镜像使用 0.2.0。可以用 `--runtime` 或界面选项手动指定。手动组合的实测范围见[镜像矩阵](OFFICIAL-MATRIX.md)。
- 通用镜像可选手环或手表，宽高为 101 至 799 像素。圆屏等宽高，胶囊屏用 `pill-shaped`，矩形用 `rect` 并可指定 `--radius`。Miwear 和 4.0 Release 固定 466 × 466 圆屏手表。`--density` 使用 SDK 支持的 DPI 值。
- 开机后可直接预览、缩放、触摸、截图、暂停、继续、查看日志和使用 NSH。官方镜像可能在快应用启动前显示黑屏。Desktop 在「应用与资源」安装 RPK，在「控件树」用包名调试启动。VS Code 用运行中设备旁的「官方模拟器 · 快应用与调试」。组件树来自 Inspector，需要可调试的快应用。4.0 PRE 不提供停止单个应用。
- 使用默认目录时，图形端、[MCP](EMULATOR-MCP.md#官方模拟器) 和 [Python](../sdk/python/README.md#官方模拟器) 可以连接同一次运行。关闭预览不会关机。终端的 `--root` 指向另一个目录时，那里的实例不会列在默认设备栏中。

### 使用交互终端

`velalab official console` 打开独立终端。输入 `list` 或 `start lab50 --window`。默认无独立窗口。Windows x64 已用 SDK 0.2.0 启动 [5.0 独立窗口](OFFICIAL-MATRIX.md#windows-x64)。

等待设备就绪后，用 `install 完整路径.rpk` 安装，用 `run 包名` 或 `inspect 包名` 启动。调试启动后可用 `tree`、`heap` 和 `detach`。5.0 下 `detach` 只退出当前调试，保持快应用和本次开机的 MQTT 通道。对仍在运行的同一应用再次执行 `inspect 包名` 即可继续调试。应用进程结束后，重新启动可能无法再连上 Inspector。从交互终端启动 4.0 镜像时加 `--debug` 才能调试，图形端和自动化接口会自动开启。`status`、`logs` 和 `kill` 不依赖客户机就绪，正常关机用 `stop`。`help` 显示当前命令。

[Node.js 入口](../emulator/official/index.mjs) 导出 SDK 发现、安装、虚拟设备、会话、输入画面、应用和增量构建。调试功能单独从 [Inspector 入口](../emulator/official/inspector/index.mjs) 导入。Windows 安装包包含 Inspector 依赖。从源码构建后使用 CLI 调试时，在仓库根目录执行 `npm ci --prefix libexec/official/inspector --ignore-scripts`。直接运行源码则按下文准备依赖。

## 验证入口

- 选择开发镜像前先看[实测矩阵](OFFICIAL-MATRIX.md)。表中的 APILevel 来自实际运行的开发包。
- 启动后可单独测试[画面、截图和暂停](OFFICIAL-CONTROL.md)、[触摸与按键](OFFICIAL-INPUT.md)。NSH、日志和故障停止只需要本页的会话模块。
- 按镜像选择[应用管理](OFFICIAL-APPS.md)，再接入[增量构建、差异部署和热更新](OFFICIAL-WATCH.md)。运行时调试的环境准备、连接时机和功能差异见 [Inspector](OFFICIAL-INSPECTOR.md)。
- 准备接入原厂模拟器时，先核对[两个环境间可共用的能力及原厂实测](OFFICIAL-PORTABILITY.md)。

在仓库根目录用 Node.js 24 安装独立的测试依赖，运行不依赖 SDK 镜像的测试。Linux 上部分测试用临时子进程模拟宿主和 ADB 时序，不能替代真实镜像验证。

```sh
npm ci --ignore-scripts --no-fund --no-audit --prefix emulator/official/inspector
node --test --test-concurrency=2 emulator/official/test/*.test.mjs emulator/official/inspector/*.test.mjs
```

## 版本与来源

[AIoT Toolkit 说明](https://iot.mi.com/vela/quickapp/zh/tools/toolkit/start.html)把工程构建和模拟器控制都列为 Toolkit 功能。实际要区分三种版本。npm 包 `aiot-toolkit` 提供构建器，`@aiot-toolkit/emulator` 提供宿主控制逻辑，另需按宿主平台下载 SDK 运行程序、按设备选择系统镜像。例中使用 Node.js 24。

| 上游控制逻辑 | SDK 运行程序 | 可选镜像与构建日期 |
|---|---|---|
| `@aiot-toolkit/emulator@2.0.5` | 0.1.0 | `vela-watch-5.0` 与 `vela-miwear-watch-5.0` 均为 20250716 |
| `@aiot-toolkit/emulator@2.0.6-beta.29` | 0.2.0 | 同名两款 5.0 均为 20261106 |
| 两版控制模块 | 同上，按所选版本使用 | `vela-watch-4.0` 的下载 ID 为 `vela-pre-4.0`，日期 20250225。`vela-miwear-watch-4.0` 对应 `vela-release-4.0`，日期 20250526 |
| `velajs-mcp@0.0.13` 打包的控制层 | 0.2.0 | 实验镜像 `vela-miwear-watch-5.0-beta` 20260717，单独选择 |

[固定资源清单](../emulator/official/catalog.mjs)依据上述发布包的 `emulatorutil/constants`、`typing/Vvd` 以及 MCP worker 核对。使用小米公开 FDS 源站，字节数和 SHA-256 由本轮下载核对。在线 `versions.json` 仍返回 `emulator=0.0.1`、`system-images=0.0.2`，不能用它推断某个镜像日期。IDE 本地 `versions.json` 也可能只记录一个全局日期。发现结果保留原始声明，单个镜像的未知版本留空。

Linux x86_64 的 0.1.0 和 0.2.0 在 `source.properties` 都写有 `Pkg.Revision=32.1.15`，对应 BuildId 分别为 20241222、20250819。Windows x64 已在 0.2.0 启动下文的 5.0 镜像。0.1.0 的 Linux ARM64、macOS ARM64 和 x64 下载地址也返回 HTTP 200，原型没有适配这些平台。

[宿主适配](../emulator/official/host.mjs)集中选择 SDK 可执行文件名、私有 ADB 路径、解压工具、磁盘复制方式、注册文件路径规则与强制结束命令。目录发现可读取其他系统的 SDK 记录，创建和启动需使用本机支持的程序。Windows 上使用独立的设备数据目录。官方启动器按真实用户目录发现设备，所以运行期间会在 `~/.vela/vvd` 下临时注册 `velalab-<设备 ID>.ini`，进程退出后移除。启动时单独分配控制、ADB 和 gRPC 端口，避开 Windows 预留的默认端口段。

[运行程序适配](../emulator/official/runtime.mjs)在创建设备和启动时核对宿主及 SDK 版本。0.1.0 保留模板默认的 CPU 配置，0.2.0 会同时写入 VVD 的 `hw.cpu.ncore=2` 和启动参数 `-smp 2`。系统镜像日期不决定 CPU 参数。

### 实验版 Miwear

`velajs-mcp@0.0.13` 的 `cli-debug-worker.js` 将 `vela-miwear-watch-5.0-beta` 标为 2026 openvela AI 硬件开发者大赛的实验镜像，提示部分 API 仍在实验中。该版本控制代码的 `VelaMiwear5Beta` 继承 `VelaMiwear5`，仅另设镜像 ID，启动仍等待 XMS。这里保留独立的下载路径、日期、校验值及 `experimental` 标记。即使普通版尚未安装，也不会自动选用实验版。

Linux 上使用 2.0.5 控制模块的 `VvdManager` 读回了原型创建的设备，ID 保持为 `vela-miwear-watch-5.0-beta`。这只验证了 VVD 描述可被识别。实际启动由单独选择的 SDK 0.2.0 完成。框架和应用结果见[镜像矩阵](OFFICIAL-MATRIX.md)。

## 发现和按需安装

下文代码在仓库根目录用 `node --input-type=module` 执行。使用独立根目录，勿指向 IDE 数据。下载使用 Node.js 内置 fetch，解压用 Linux unzip 或 Windows 自带 tar.exe。联网只发生在显式安装缺少的版本时。传入 `{ archive: '/path/to/file.zip' }` 作为第四个参数可使用本地原始 ZIP。

```js
import { resolve } from 'node:path'
import { catalog } from './emulator/official/catalog.mjs'
import { host } from './emulator/official/host.mjs'
import { discoverSdk, installPart, installedParts } from './emulator/official/sdk.mjs'

const root = resolve('.local/official-lab')
console.log(await discoverSdk()) // 只读 ~/.vela/sdk，也可传入绝对路径
console.table(catalog)
const runtime = await installPart(root, host().id, '0.1.0')
const image = await installPart(root, 'vela-watch-5.0', '20250716')
const modem = await installPart(root, 'modem_simulator', '0.0.3')
console.log(runtime.source, image.source, modem.source, await installedParts(root))
```

`source` 区分 `download`、`archive` 和 `cache`。每个版本有独立目录，安装在临时目录核对 ZIP 长度与 SHA-256、解压并检查文件后才发布。缓存命中只检查来源记录与必要文件是否存在且非空。已有包损坏会报错，保留现场。不会更改 IDE 的版本、升级已有设备、改写或删除用户提供的 ZIP。

## 选择 npm 控制模块

复用 [VelaLab 受管工具链](BUILD.md#程序与数据目录)的 `toolchains/quickapp/2.0.5/node_modules/aiot-toolkit`，也可在独立目录用 `npm install --save-exact aiot-toolkit@2.0.5` 准备。传入的是 npm 包目录。分别检查构建器、控制模块的版本，从后者解析它依赖的 ADB，避免误选系统 PATH 或上层工程的另一个 ADB。

```js
import { loadToolkit } from './emulator/official/toolkit.mjs'
const kit = loadToolkit('/absolute/path/to/node_modules/aiot-toolkit')
console.log(kit.version, kit.controllerVersion, kit.adb)
```

无需 SDK 或网络的小测试可用 `node --test emulator/official/test/sdk.test.mjs` 执行。

## 虚拟设备

沿用前两段的 `root`、`kit` 与三项安装回执。

```js
import { listIdeVvds, VvdStore } from './emulator/official/vvd.mjs'

console.log(await listIdeVvds(kit)) // 只读 ~/.vela/vvd，也可传目录
const store = new VvdStore(kit, root)
const device = await store.create('lab50', {
  runtime: runtime.part, image: image.part, modem: modem.part,
  screen: { width: 336, height: 480, shape: 'rect', density: 340, flavor: 'band', radius: 40 }
})
console.log(await store.list(), await store.get('lab50'))
// 确认关机且要删除该实例时执行 await store.remove(device)
```

IDE 设备可能使用 `image.sysdir.1` 自定义镜像或从 `skin.path/layout` 取得尺寸。枚举时逐项报告读取错误。原型只管理独立目录下主动创建的设备，每台有独立 HOME、序列化的 SDK 选择和可写数据副本。删除只接受创建或重新枚举的名称与 UUID 组合。创建、运行和删除互斥，进程异常退出遗留锁时应先检查宿主进程，禁止自动接管。没有从 IDE 导入设备存储、重置或静默升级的逻辑。

[多屏适配说明](https://iot.mi.com/vela/quickapp/zh/tools/debug/multi-screens.html)与官方 skins 0.0.10 可用于核对屏幕参数。默认用 Xiaomi Watch 的 466×466 圆屏、320 DPI。Miwear 手表按官方 466×466 限制处理，实验版先沿用此限制。其余两款手表开发镜像允许矩形、圆形、胶囊形，矩形可配置 IDE 圆角。无界面画面由 SDK 提供原始帧，未添加皮肤遮罩。

Linux 上用 2.0.5 的 `VvdManager` 创建了带 `xiaomi_band_pro` 皮肤的描述，读回 336×480、340 DPI、半径 40。上游可枚举原型创建的同尺寸设备。实测 0.1.0 + `vela-watch-5.0` 20250716 gRPC 报告 336×480、rect、340 DPI。另建 212×520 胶囊形临时设备后删除，保留原实例。可运行 `node --test emulator/official/test/vvd.test.mjs` 检查尺寸、损坏描述、身份与锁。

## 启停、日志和终端

接续前文创建的设备，也可用 `const device = await store.get('lab50')` 选择已创建的实例。

```js
import { launch } from './emulator/official/session.mjs'
const session = await launch(store, device)
console.log(session.status()) // 只读宿主记录，不等待客户机
console.log(await session.ready({ timeout: 120000 }))
const before = session.log.cursor
console.log(await session.shell('uname -a'))
console.log(session.log.read(before))
console.log(await session.poweroff()) // 在其前执行下文需要运行实例的例子
```

交互终端 `const term = session.terminal()` 返回仅连接该设备的 `adb shell` 子进程。读写 Node 的 `stdout`、`stderr`、`stdin`，例如 `term.stdin.end('help\nexit\n')`。单次命令的返回值保留两个输出流，客户机命令的失败信息也可能在 stdout。传文件用 `session.push(本机路径, 设备路径)` 与 `session.pull(设备路径, 本机路径)`。终端与命令仅供可信开发者操作自己的设备。

- 按会话选择空闲端口，运行控制模块自带的独立 ADB 前台服务，关闭 mDNS 与已有模拟器端口扫描，限定设备序列号。只读本次进程发布且指向所选 VVD 的注册描述。不会停止系统 ADB 服务。会话日志保留最近 16,384 行宿主输出与内核日志。`log.read(游标)` 返回 `entries`、`cursor` 和已丢失行数 `missed`，`log.wait(谓词, { after, timeout, signal })` 可等待新证据。
- 启动就绪需 SDK 注册、ADB online、对应镜像的启动事件以及 NSH 实际返回系统版本。不据此宣称画面或快应用已可用。启动异常后查看 `session.status()` 与 `session.log.read()`。保留错误，不自动重启。显式 `session.kill()` 只强制停止该会话的子进程，可能丢失设备数据。任意路径退出都可等待 `session.completed` 获得退出码、信号和清理错误。
- Miwear 的 `Boot completed` 与快应用安装服务出现的时间不同。`session.ready()` 先确认可以连接和查询系统版本，`session.status().installerMarker` 单独记录 XMS 安装器的就绪日志。只有应用管理依赖后一个信号。Linux 0.1.0、Miwear 5.0 20250716 的一次启动记录中，前者约 37 秒，后者约 67 秒。另一次高负载启动已收到前者，120 秒内仍未收到后者。主机侧状态查询和停止不依赖两者。
- Linux 0.1.0 + `vela-watch-5.0` 20250716 无窗口启动，`Boot completed` 后两种终端均读到 NuttX 12.3.0 463897d2c31 ARMv7-A，交互式 `help` 返回内置命令。系统尝试启动首页失败，空闲画面为黑屏。NSH `poweroff` 后 SDK 以 SIGUSR1 退出，原样报告信号。另测把等待限为 5 ms，实例仍在，宿主侧强制停止得到 SIGKILL。两次退出均释放设备锁与专用 ADB。
- Windows x64 上，运行时 0.2.0 和 `vela-watch-5.0@20261106` 以 466 × 466、320 DPI 无窗口启动。通过源码管理入口实测，收到 `Boot completed`，NSH 返回 `NuttX 0.0.0 c8100a0276-dirty`，获取了 466 × 466 PNG，强制关机后临时入口已移除。此镜像启动默认首页时报告 `Startup home app failure`，空闲时可能黑屏，可从「应用与资源」启动快应用。

**4.0 调试转发**。仅在个人开发环境调试自有快应用时，使用 `await launch(store, selected, { legacyInspector: true })`。SDK 启动时按 2.0.5 控制模块的方式，把动态选择的本机 127.0.0.1 端口转发到客户机 10.0.2.15 的 101 端口。启动时选择的端口和 SDK 注册文件一致后，`session.ready()` 的结果才包含可用的 `legacyPort`。端口从选取到 SDK 绑定之间可能产生冲突，仍需通过调试通道核对应用身份。该转发会随实例保留到关机，不能隔离同一主机上的其他用户。常规启动不添加此项，5.0 设备也拒绝该选项。

SDK 0.1.0 实测还有一次 `poweroff` 先断开 ADB，宿主随后以 SIGUSR1 退出。该路径也只发送一次关机命令，继续在原时限内等实际进程退出。回执的 `transportError` 记录 `error: closed`，进程未退出仍会超时。延后写入注册文件与提前断开终端的时序回归测试在 Linux 上运行。

Miwear 5.0 20250716 在一次堆快照超时后，停止应用时发生系统断言，同一个 SDK 进程内出现 `cpu_soft_reset(assert)` 和第二次 `Boot completed`。宿主没有发出重启命令。会话在识别到系统断言或连接后的软复位时保留 `status().guestFailure`，中断该次系统的 ADB 操作并关闭交互终端。使用 `waitForGuest(session, predicate, options)` 等待依赖本次系统运行的日志，防止误用复位后的回执。原始 `session.log` 仍可读取或等待。此时可由调用方显式关机，设备无响应时使用宿主停止。未覆盖所有固件的故障格式，未见上述标记也不能证明设备健康。

SDK 0.2.0、Miwear 5.0 20261106 的冷启动实测在约 1.3 秒时输出 `[12/30 15:21:59] [ 7] [ap] no formatting: cpu_soft_reset(reboot)`，这是首次连接之前的启动记录。就绪后的软复位检查同时识别这种带系统前缀的格式和旧版无前缀的格式。用测试进程分别回放连接后的复位及快应用打印的相同文本，后者带 `[quickapp]` 标识，不会中断会话。未在新镜像上主动制造系统崩溃。

### 查询本机 NSH 命令

```js
import { enumerateCommands } from './emulator/official/nsh.mjs'

const { commands, apps } = await enumerateCommands(session)
console.log(commands.length, apps.length, apps.includes('pm'))
```

对指定会话执行一次 `help`，通过下述 `readListing` 取回列表。按 NSH 解释器命令与 Builtin Apps 分栏保留名称，各组内去重，不展开别名，不执行列出的程序。20250716 裸 5.0 实测一次 `adb shell help` 输出截在第 2816 字节，看似正常但只解析到 68 个内置应用。文件通道得到 77 个命令、76 个内置应用，与交互终端一致，含 `am`、`pm`、`unzip`。命令出现只能说明该镜像列出了入口，不能代替实际功能验证。

PRE 4.0 20250225 实测 `adb shell ps` 偶尔只返回 2560 字节，最后一行截在任务号 82 的中间，进程名缺失。相邻两次完整结果均为 2745 字节，都能看到仍在退出的同一任务。判断应用是否存在时可用 `nsh.mjs` 的 `readListing(session, 'ps')`。它将命令的一次输出重定向到客户机 `/data` 下的随机临时文件，走 ADB 文件通道拉取，检查行尾并清理两侧暂存。也支持两种已知应用目录的 `ls`。需要设备分区可写，写入或清理失败会报告错误。普通 `session.shell()` 与交互终端仍返回原始输出。

## 新建设备时的磁盘占用

Linux 下复制 `coredump.core` 和 `vela_data.bin` 时按 1 MiB 检查全零块，跳过这些写入并恢复文件逻辑长度。每台设备保留独立文件，修改设备不影响模板。系统镜像继续使用普通复制。Windows 仍用原生文件复制，没有在 Windows 上验证稀疏文件效果。

同一台 Linux x86_64 主机、同一目录、同一个 `vela-miwear-watch-5.0` 20250716 模板，分别用 Node.js 的 `copyFile` 和 [copyDisk](../emulator/official/disk.mjs) 复制到临时目录，以 `stat.blocks × 512` 统计创建时的实际分配字节。两种复制结果分别与源文件的 SHA-256 一致。

| 模板文件 | 逻辑长度 | 普通分配 | 跳过零块后分配 |
| --- | ---: | ---: | ---: |
| coredump.core | 209715200 | 209719296 | 0 |
| vela_data.bin | 268435456 | 268439552 | 200278016 |

本次每台设备少分配约 265 MiB。实际效果取决于宿主文件系统和模板内容，运行后会随设备写入改变。两项复制总用时一次为 4640 ms 和 3244 ms，其中单独复制 coredump 的时间从 771 ms 到 844 ms。共享主机负载波动，此处只确认磁盘占用变化，未测得可推广的启动提速。
