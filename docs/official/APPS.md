[文档](../README.md) / [官方模拟器](../OFFICIAL.md)

# 官方快应用管理

使用[独立会话](../OFFICIAL.md#启停日志和终端)中已经 `ready()` 的 `session`。按目标镜像显式选择管理器。示例用 `tests/fixtures/quickapp/pulsepad` 的 development RPK，构建器为 aiot-toolkit 2.0.5。

## vela-watch-5.0

```js
import { watchApps } from './emulator/official/apps.mjs'
const apps = await watchApps(session)
const installed = await apps.install('/absolute/path/to/org.velalab.pulsepad.debug.1.0.rpk')
const { target } = installed
console.log(await apps.info(target))
console.log(await apps.start(target), await apps.task(target))
console.log(await apps.reload(target))
console.log(await apps.stop(target))
console.log(await apps.uninstall(target))
```

- 开发镜像使用 Vela PMS、AMS。Linux 0.1.0 + 20250716 测得 `Boot completed` 后，过早执行 `pm install` 得到空输出，`am start` 返回 `Command execution error`。原型另等 AMS 启动系统 Activity 的日志，再以 `am dump` 验证任务服务。一次 `ready()` 用时 18.95 s，应用管理器在第 51.71 s 就绪。不会因首次命令失败自动重发。
- 安装读取单份 RPK，从 manifest 确定包名，上传已检查的同一份字节。开发镜像卸载不会删除原始 RPK，因此使用一次性暂存文件，命令返回后清理自己的文件。安装要求本包的 `onInstallResult` 成功，另查 `pm get` 核对版本。卸载要求本包的 `onUninstallResult` 成功，再检查该包已查不到。
- 同一设备上的修改操作应串行调用。已有前台任务重复启动返回 `changed: false`。安装、卸载前应先停止该应用。重载显式执行 stop 和 start，不重新安装。退出期间实测会再次收到 resumed，需等本包自身的 destroyed。启动要等本包的 resumed。两者都再查任务表，独立服务不算活动页面。返回时应用画面仍可能在初始化。
- Linux 实测 20250716 安装 PulsePad 1.0、启动、进入 Stats，重载后看到 `pages/index`，任务为 `org.velalab.pulsepad/QuickActivity [resumed]`。再次停止、重复停止、卸载并确认包已消失。另一次正常关机后冷启动仍可查到上一次安装的包及版本。此结论只覆盖该 SDK 镜像，原厂固件和 Miwear 另测。

### 切回仍驻留的应用

仅适用于使用 AMS 的 `vela-watch-5.0`。用同一台空白测试机，在首次打开应用前[显式准备 Inspector](INSPECTOR.md#连接与退出)，指定 PulsePad。安装 PulsePad 和[设备信息测试包](MATRIX.md#复现框架查询)后按下面的顺序操作。每次取组件或点击前确认对应页面已显示，最后分别停止、卸载。

```js
const pad = 'org.velalab.pulsepad'
const info = 'org.velalab.sdkinfo'
await apps.start(pad)       // 首页按 1
await apps.start(info)
console.log(await apps.task(pad))
console.log(await apps.resume(pad))  // 检查输入，再按 1
console.log(await apps.resume(pad))  // 已在前台，changed 为 false
await apps.resume(info)
await apps.resume(pad)     // 再查输入和调试连接
```

这里的 `stoped` 是 AMS 任务表中仍有 Activity 的后台状态。首次启动和切回已有任务分别调用 `start` 和 `resume`。后者先核对已安装快应用的入口、唯一 Activity 和对应的 AMS Tag，仅对后台任务发送一次 `am start`。观察同包同入口的 `resumed`，复查任务状态和原 Tag。没有活动时拒绝发送。查询与发命令之间设备仍可能回收任务，若观察到创建、销毁或 Tag 变化则报错，此时命令可能已经生效。调用方可用 `task` 核对现状。Tag 仅用于本次会话，不能据此断言页面数据已保留。

Linux 0.2.0 和 20261106 实测，PulsePad 的 Tag 为 127，SDKInfo 为 178。两次从 SDKInfo 切回后，原 Inspector 连接均存活，116 个组件中读到的输入值依次为 `1`、`11`。第三次按 1 变为 `PulsePad / 3` 和 `111`。两包均正常移除。此操作未重载代码，也未向 Miwear 或原厂设备推断相同的后台能力。

调试对象的顺序有影响。另一次在同版空白设备上为 PulsePad 准备 Inspector，却先启动 SDKInfo。调试通道报告包名不匹配。两次分别打开 PulsePad 都显示了首页，SDKInfo 都仍驻留，但各等待 12 秒均未收到 PulsePad 的调试连接。每次停止 PulsePad，SDKInfo 自行回到前台。最后两包正常卸载。应先打开选作调试目标的应用，切回其他包时不要沿用原对象或把另一包的页面当作目标页。

**请勿在 20250716 上按此流程同时启动两包。** 同一运行程序与尺寸，换用旧镜像。首次设备启动曾遇到一次 NSH 版本查询返回空值。之后在两个独立会话中分别使用调试和普通启动，均在 PulsePad 按 1 后请求打开 SDKInfo，分别在客户机 11.919 秒、27.439 秒收到 `vappxms` 系统断言。两次均未到切回步骤。宿主中断了会话，显式停止并删除了两台临时设备，未在故障会话继续发命令。旧版只按单应用结果验收。

### Linux 0.2.0 与 20261106

实测一次普通启动 `org.velalab.sdkinfo` 时，AMS 在客户机时间 24.29 秒进入 creating，34.30 秒报告 `reporting timeout!`，39.08 秒仍收到应用打印的 API 信息，43.43 秒任务 destroyed。该次启动失败。现在同时保留对应 Activity 的创建超时及后续事件，不能以迟到的日志判断成功。即使迟到的事件是 resumed，也先向调用方报告失败，由调用方查看任务决定下一步操作，不自动重启。

修正诊断后再次以相同的开发包冷启动，客户机 35.45 秒的 AMS 创建超时与 42.40 秒的 destroyed 均在返回的错误中。日志显示调试通道在 26.76 秒开始初始化，36.81 秒报告 `inspector server is not work`。后续检查任务已消失，卸载成功。两次均未尝试自动重启应用。

另一次在独立会话中显式启用 [Inspector](INSPECTOR.md#连接与退出)，同包安装、启动、回读 resumed、截图、停止、卸载成功。使用此镜像调试开发包时，建议在首次启动该包前调用 `prepareInspector(session, target)`。此对照没有排除主机负载差异，不能据此认定启动必须启用调试。

### 同一快应用的三种构建

在同一台 336×480 测试设备上复核普通构建、发布构建和预编译。使用仓库 PulsePad 的临时工程、相同的测试签名和 aiot-toolkit 2.0.5，包名 `org.velalab.pulsepad`，版本 1.0。预编译用工程内的 `@aiot-toolkit/jsc` 1.0.7。分别运行下表命令，每次构建后另存完整 RPK，核实后缀为 `.js` 或 `.jsc` 的入口及两页脚本。发布测试包仅在本机使用。

每个文件用上文流程测两次独立冷启动，第二组在安装前调用 `prepareInspector`。设备每次正常关机，未保留同名应用。下列时间取自客户机日志，每行重新计时，单位为秒。普通启动列依次为 AMS 创建、超时、同线程报告 Inspector 不可用和销毁时间。调试启动列为 AMS 创建、resumed 和首页显示时间。

| 命令 | RPK 字节 | 普通启动 | 显式准备 Inspector |
| --- | ---: | --- | --- |
| `aiot build` | 11,432 | 22.02 → 32.03 → 32.77 → 34.86 | 14.60 → 22.22 → 24.36 |
| `aiot release` | 9,730 | 24.12 → 34.12 → 36.11 → 39.11 | 18.33 → 25.19 → 26.86 |
| `aiot release --enable-jsc` | 10,846 | 14.66 → 24.67 → 26.74 → 31.65 | 13.30 → 15.18 → 17.28 |

三次普通启动均在约 10 秒后失败，任务消失，卸载成功。三次调试启动都经 `am dump` 确认 resumed，等到 `pages/index` 和 Inspector 附加后读到 116 个组件，336×480 PNG 逐字节一致，显示 PulsePad / 0、Type。停止、卸载均成功。这一组没有验证发布包或 JSC 的源码级调试。

另建同为 336×480、340 DPI 的设备，保留 Linux SDK 0.2.0，将镜像换为 20250716。使用上表同一份 11,432 字节的普通构建，首次冷启动未准备 Inspector。AMS 在 41.32 秒创建 Activity，52.95 秒进入 resumed，55.05 秒显示首页。任务经 `am dump` 确认，截图与上表调试启动逐字节一致。58.21 秒报告 destroyed，卸载和关机成功。两次测试的宿主负载未经控制，只能确认这一版组合能完成普通启动。没有在旧镜像重测发布包和 JSC 包。

应用管理器只在本次目标 Activity 已有 AMS 创建超时，且 `scheduleLaunchActivity` 的线程号与 `addApp` 的警告一致时，将 `inspector server is not work` 附到错误。缺失线程号、其他包的警告不参与判定。独立警告不会把正常启动变成失败。是否开启调试仍由调用方选择。

对 20261106 再做两组独立对照，使用上表的普通构建。第一次普通启动失败后，先核对任务已消失，由测试者另行发起第二次启动。一组保持无调试，另一组在第二次启动前才调用 `prepareInspector`。第二次分别在客户机 36.122、35.179 秒收到 AMS 创建超时，都没有看到新进程读取调试地址，最终任务消失。两组均卸载并正常关机。未在应用管理器内增加重试或自动开启调试。

## vela-miwear-watch-5.0

```js
import { miwearApps } from './emulator/official/miwear.mjs'

const apps = await miwearApps(session, { timeout: 180000 })
const { target } = await apps.install('/absolute/path/to/org.velalab.pulsepad.debug.1.0.rpk')
console.log(await apps.start(target))
console.log(await apps.task(target))
console.log(await apps.reload(target))
console.log(await apps.stop(target))
console.log(await apps.uninstall(target))
```

- 在 `ready()` 之后独立等待本次会话的 XMS 安装器信号。此镜像的 `pm` 只有 install 和 uninstall，`am` 只有 start 和 stop。实测 `pm get`、`am dump` 只给出用法，不能沿用开发镜像的状态判断。
- 每个实例串行执行应用变更。按官方控制模块约定上传 `/data/app/包名.rpk`。已有同名待处理包时拒绝覆盖。等到安装器确认本次路径，再读设备上解压后的 manifest 核对包名、versionName、versionCode。卸载需本包的 `uninstalled app` 事件和安装目录消失。不要把命令返回、进度消息或无包名的成功提示作为完成依据。
- 启停按完整包名匹配 `quickapp_state_trans`，再核对 NSH 的 `ps` 进程号。此版本将 foreground 拼作 `forground`，结构化结果规范为 foreground，证据保留原文。重复启动已有前台应用返回 `changed: false`，重载则明确等待 stopped 后再启动。
- 安装服务异步工作。一次实测安装小包时，`pm install` 在启动后 73.09 秒返回，98.63 秒才收到本包的成功回执。另一次首次试验过早发出启动命令，服务反复报告安装仍在进行，后续操作超时，由宿主强制结束。原型不会自动重发。若超时，先检查服务日志、进程和暂存文件。

Linux 0.1.0、20250716、466×466 圆屏 320 DPI，NSH 报告 Xiaomi Watch S4、NuttX 12.3.0 463897d2c31。冷启动可见白色指针表盘。PulsePad 1.0 安装后启动 PID 311，触摸 1 的截图为 `PulsePad / 1` 和 `1`，点击 Stats 收到对应 Page show。此时立即截图仍是上一帧。显式重载后 PID 439，日志回到首页，停止、卸载和关机成功。不能把 JS 的页面事件直接当作显示器已经刷新。

Miwear 5.0 另一次开发包安装确认时，NSH 的 `cat` 只返回 manifest 前 512 字节，没有独立错误输出。此时包已安装，读取失败不能等价为安装失败。现通过 ADB 文件通道把完整清单拉取到私有临时目录，解析并核对包名，最后清理该目录。同一实例冷启动后已成功读取之前的完整清单，未再次安装。

### 查询进程时应用自行退出

SDK 0.2.0、Miwear 20250716 的一次 Inspector 联调中，MQTT 心跳超时后应用自行结束。串口先在 19:22:42 对本包报告 `[closing]-->[stopped]`，19:22:44 才收到 `am_main: stop`。旧逻辑只在发命令后等待退出事件，等满 180 秒，也没有继续卸载。本次保留了调试与清理的两个错误。

现在从停止操作第一次查询 `ps` 之前记录游标。如果同一会话中的目标包在这次查询期间报告退出，就在退出后再读一次完整进程表。确认无本包进程才返回 `changed: false`，不再发送 `am stop`。遇到新启动、退出后的新状态、日志覆盖、设备复位、读取失败或仍有本包进程均报错。不会依据旧日志或另一个包的退出消息推断目标状态，也不会用相同 PID 证明是原来的进程。这只能处理已观测到的状态变化，不能保证设备执行在途命令期间不会再次切换。

实测在同一 SDK 和镜像上安装 [ExitProbe](MATRIX.md#pre-40-的退出验证)，测试包在 `app.terminate()` 前另输出 `VelaLabRequestedExit`。重新开机后核对同一 VVD、8 个应用文件和由该次安装生成并注册的 112 字节图标。应用报告 APILevel 2、platformVersionCode 1200、466×466、circle、watch、screenDensity 2。截图确认首页 ExitProbe / 0、API 2 和底部的 Exit。

为复现时序，在测试程序中让首次 `ps` 文件实际传回后暂不交给调用方。此时列表中本包 PID 为 210。使用 [Miwear 输入](INPUT.md#等待-miwear-触摸驱动)点击首页的 (233,408)，按下确认后保持 180 ms，收到应用退出日志和本包 stopped，再将第一次列表原样交给调用方。第二次真实列表中已无目标。本次操作只有两次 `ps` 与各自的临时文件清理，返回 `changed: false, task: null`。此前只等 Page show 就触摸、保持 350 ms 的一次实验虽有触摸回执，却没有触发该退出回调。两次渲染和输入时序不同。

同一会话显式再次启动该包，PID 365。确认首页后调用 `apps.stop`，这次有一条 `am_main: stop`，返回 `changed: true`。卸载后查无此包，系统正常关机。可用 `node --test emulator/official/test/miwear-stop.test.mjs` 复现退出、同 PID 重新启动、其他包退出、日志覆盖与二次读表失败等分支。

## vela-pre-4.0

官方 2.0.5 的 PRE 实例将 RPK 解压到 `/data/quickapp/app`，由 `vapp` 直接运行。单独使用 `preApps(session)`，不要根据 `help` 中出现的 `pm` 和 `am` 选择 5.0 流程。

```js
import { preApps } from './emulator/official/pre.mjs'

const apps = preApps(session)
const { target } = await apps.install(file)
console.log(await apps.info(target), await apps.start(target))
console.log(await apps.task(target))
```

- `file` 为自有测试包的完整路径。安装前拒绝已有目录，安装后回读所有文件并与原包逐一核对。没有安装器事务，失败时可能留有暂存包或不完整的目录。选用独立测试设备。
- 启动验证 `vapp` 回报的任务号、本包的 Launching App、该 JS 线程的 `wait show_event_sem_ OK` 和完整进程表。重复对运行中的同一快应用调用启动返回 `changed: false`，发现另一个 vapp 时拒绝并行占用。
- 仅当应用本身有退出操作时，使用 `apps.requestExit(target, 退出操作)`。传入无参异步函数，例如点击该应用的退出按钮。只调用一次。要求对应 JS 线程发出 `App Closed`，再核对进程表。返回 `wrapper-remains` 表示 JS 线程消失但主任务仍在，`exited` 才表示两者均已退出。若一开始两者都不存在，返回 `not-running`，不会点击。
- 卸载使用 `await apps.uninstall(file)`，参数仍为原始完整 RPK。主任务仍在、目录包含未知文件、内容与原包不符时均拒绝。若主任务持续存在，调用方可显式关机，另开一次会话确认无任务后卸载。保留原包直到该步骤完成。使用过[差异部署](WATCH.md#40-的操作边界)时保留完整构建回执和两份包，调用 `apps.uninstallBuild(next)` 核对本轮差异包的证书。
- Linux 0.1.0、20250225，NuttX 0.0.0 e0c65f1fdd，`vapp --version` 报 v1.2.0。冷启动后 NSH 可用，空闲画面黑屏。实测 `am stop` 空返回，10 秒后进程与应用线程仍在。控制模块 2.0.5 的 PRE `closeApp` 调用 `reboot`，所以这里不提供通用 `stop` 或 `reload`。测试应用的 [app.terminate()](https://iot.mi.com/vela/quickapp/zh/features/basic/app.html) 发出了 `App Closed`，一次观察中主任务随后仍保留约 30 秒，日志停在 `Waiting App stop...`。另一次显式关机后启动，回读原包 8 个文件并成功卸载，再次安装启动获得 PID 99 和线程 107。重复启动、触摸、应用退出和主任务残留时拒绝卸载均符合上述结果。

## vela-release-4.0

选择 Miwear 4.0 的下载 ID `vela-release-4.0`。使用和 Miwear 5.0 相同的 `await miwearApps(session)`，由镜像选择应用目录。4.0 虽然也有 `/data/app`，实测快应用实际部署在 `/data/quickapp/app`。两个 Miwear 分支均以 ADB 文件通道读取 NSH 的进程与目录列表，避免截断后误判为空。

Linux SDK 0.1.0、20250526，设备自报 Xiaomi Watch S3、NuttX 0.0.0 9aec7d0ff1。466×466 圆屏，实测空闲时显示黑底指针表盘。一次冷启动中，`ready()` 在 38.51 秒返回，安装器在 63.76 秒才完成初始化。安装 PulsePad 1.0 后，`executeInstall` 回报完整路径和包名，应用线程号为 150，系统报告 `forground`。点击 1 后截图为 PulsePad / 1、1，点击 Stats 后截图为 Keys entered 1、Last ten 1。重载后线程号为 215，收到应用显示回执。停止、卸载、目录回读确认和关机均成功。

该版本页面显示事件为 `wait show_event_sem_ OK`，要结合任务号、页面初始化日志及画面判断具体页面。卸载时先出现 `page uninstalled`，随后才有 `uninstalled app`，管理器等待后者并核对目标目录。另一次测试与 PRE 4.0 同时运行，分别使用 `emulator-5554` 和 `emulator-5556`，两台设备的 NSH 版本、应用和启动日志可独立读取。

### Miwear 4.0 调试启动

仅对已在 `launch` 显式启用 `legacyInspector` 的官方测试实例使用。控制模块 2.0.5 在快应用启动时传入 `debugger_ip.cfg`。内部 `apps.start(target, { debug: true })` 在应用管理锁内核对控制模块地址与本机转发约定，确认 `/data/debugger_ip.cfg` 不存在后才上传。保持当前测试会话独占，避免从其他终端同时启动应用或编辑配置。

加载配置后检查本次地址记录、该包前台线程、同一线程的 CDP 服务和页面显示事件。配置文件只保留到本次启动检查结束。清理前回读字节，已被替换的文件保留并报错。强制退出或 ADB 中断可能留下文件，下次调试会拒绝覆盖。普通应用启动不主动清除用户的配置。

Linux 0.1.0、20250526 对 ExitProbe 实测，安装器进程 29、应用线程 139，确认 `Set debugger ip` 与 `start cdp server success`。启动返回后回读 `/data` 确认临时文件消失，随后停止、卸载和关机成功。需要操作页面时应由 Inspector 负责整次启动，避免重复运行应用。
