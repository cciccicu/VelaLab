# 官方 Vela 镜像实测

运行程序和系统镜像按[固定资源清单](OFFICIAL.md#版本与来源)分别选择。下表为 Linux x86_64 无窗口实测，运行程序版本指小米官方 SDK，控制逻辑基线为 `@aiot-toolkit/emulator` 2.0.5。设备型号来自模拟器自报，不能作为真实穿戴产品的支持承诺。

## Windows x64

SDK 0.2.0、`vela-watch-5.0@20261106`、矩形 336×480、340 DPI。使用独立窗口启动，通过会话接口读取截图、两个组件和堆内存。执行 `detach` 后对同一运行中的应用再次 `inspect`，未重启应用，仍能读取上述数据。此前关闭 MQTT 连接会触发 `vappxms` 崩溃。这里只验证窗口模式下的程序接口，未手动操作窗口。

另测脚本热更新，`PulsePad / 1` 变为 `HotPad / 1`，保留计数，点击后按新逻辑变为 `HotPad / 3`。如果先停止应用进程，再在同次开机内启动，应用能进入前台，但 Inspector 等待 30 秒仍未连接。[Linux 同版本也有此现象](OFFICIAL-WATCH.md)。

## 框架和显示信息

[官方 APILevel 说明](https://iot.mi.com/vela/quickapp/zh/guide/version/)将其定义为框架接口标准集合。这里用实际开发快应用调用 [device.getInfo](https://iot.mi.com/vela/quickapp/zh/features/basic/device.html)，保留当前镜像报告的值。未返回的字段记为未知。不要用 OS 版本、SDK 版本、清单要求的最低版本或安装成功来反推 APILevel。

| 系统镜像 | 日期 | 运行程序 | APILevel | platformVersionCode | 设备报告的显示与类型 |
| --- | --- | --- | ---: | ---: | --- |
| `vela-pre-4.0` | 20250225 | 0.1.0、0.2.0 | 2 | 1200 | 336×480，rect，screenDensity 2.1，band |
| `vela-release-4.0` | 20250526 | 0.1.0、0.2.0 | 2 | 1200 | 466×466，circle，screenDensity 2，watch |
| `vela-watch-5.0` | 20250716 | 0.1.0、0.2.0 | 2 | 1200 | 336×480，rect，screenDensity 2.1，band |
| `vela-miwear-watch-5.0` | 20250716 | 0.1.0、0.2.0 | 2 | 1200 | 466×466，circle，screenDensity 2，watch |
| `vela-watch-5.0` | 20261106 | 0.2.0 | 2 | 1200 | 336×480，rect，screenDensity 2.09999990463257，band |
| `vela-miwear-watch-5.0` | 20261106 | 0.2.0 | 2 | 1200 | 466×466，circle，screenDensity 2，watch |
| `vela-miwear-watch-5.0-beta` | 20260717 | 0.2.0 | 2 | 1200 | 466×466，circle，screenDensity 2，watch |

两版裸 5.0 均配置 340 DPI，页面实测显示 PulsePad / 0、API 2。新版内核自报 `NuttX 0.0.0 c8100a0276-dirty`，NSH 枚举 78 个命令与 74 个内置应用，gRPC 报告运行程序 32.1.15-20250819。两版均在默认首页启动失败时显示黑屏。20261106 的普通启动曾遇到 [AMS 超时](OFFICIAL-APPS.md#linux-020-与-20261106)，上表该行来自显式开启 Inspector 的另一次会话。

Miwear 20261106 在 320 DPI 的圆屏实测自报 Xiaomi Watch S4，`NuttX 0.0.0 3202418efa`。NSH 枚举 79 个命令与 69 个内置应用。首次启动时 SDK 的 Boot completed 约在第 20 秒，`quickapp_rpk_installer_init: rpk installer init done` 约在第 47 秒。只有后者完整出现才视为安装器已就绪，函数名本身可能出现在其他诊断中。此时截图仍是黑屏。应用启动 PID 365，达到前台，页面显示 PulsePad / 0、API 2，随后停止并卸载。

显式选择的 [Miwear 实验版](OFFICIAL.md#实验版-miwear) 20260717 同样报告 Xiaomi Watch S4，内核为 `NuttX 0.0.0 65ea92e535`。NSH 枚举 79 个命令与 70 个内置应用。与 20261106 相比，内置应用列表中多了 `health_mock_publisher`，本轮未运行该程序或验证实验性 API。首次启动 Boot completed 为 12.58 秒，宿主在启动后约 47.7 秒观察到安装器就绪。XMS 在 `/data/app` 安装测试包，PID 340 进入前台并输出上表信息，随后正常停止、卸载、关机。首次收到 Page show 后的截图仍为黑屏，调试页面就绪与完整画面需要分别验证。

另一次启动在 Page show 后继续订阅画面，序号 1 取得 PulsePad / 0、API 2 首页。静止状态下核对了[三种帧大小](OFFICIAL-CONTROL.md#同一页面的帧大小)。

官方文档把 `screenDensity` 标在 3+，而上表中的 20250716 Miwear 在报告 APILevel 2 时也给出了该字段。它是屏幕密度比，设备配置使用 320 DPI。需要某个具体接口时应另测其行为，不宜将单项结果外推到整级 API。

目录取决于具体镜像。已测 4.0 的应用根目录为 `/data/quickapp/app`，已测 5.0 为 `/data/app`。Miwear 4.0 和 5.0 实验版中这两个目录同时存在。通过安装器实际回执确定快应用目录。[镜像配置](../emulator/official/profile.mjs)集中选择启动标记、应用管理方式、安装目录和 Inspector 通道，不能通过某个目录存在或 APILevel 相同推断部署方式。

## 应用与调试结果

表中“裸 5.0”对应 `vela-watch-5.0`，“Miwear 4.0”对应 `vela-release-4.0`。以下使用仓库 PulsePad 开发包或临时测试副本。列中的“联调”包括[组件树、计算样式、Console、Network、Source Map、断点、单步、调用栈和变量](OFFICIAL-INSPECTOR.md)。快照列单独记录首页与 Stats 的完整堆快照，单纯堆用量另标。各结果可以来自不同的显式测试会话。应用停卸以[对应管理器](OFFICIAL-APPS.md)的实际回执为准。

| 镜像与日期 | 安装、启动、停止、卸载 | 联调及完整堆快照 | [差异重载与当前页热更新](OFFICIAL-WATCH.md) |
| --- | --- | --- | --- |
| PRE 4.0 20250225 | 安装、启动成功。应用退出后 vapp 残留，另开会话卸载 | 直连，联调及两页快照通过 | [应用停止后差异部署](OFFICIAL-WATCH.md#40-的操作边界)已测。无自动重载、热更新 |
| Miwear 4.0 20250526 | XMS 全流程通过 | 直连，联调及两页快照通过 | 差异重载与[重新直连调试](OFFICIAL-WATCH.md#miwear-40-差异部署后重新调试)通过，未验证当前页热更新 |
| 裸 5.0 20250716 | 单包全流程通过，[同时打开第二包遇到系统断言](OFFICIAL-APPS.md#切回仍驻留的应用)。另测 [0.2.0 普通冷启动](OFFICIAL-APPS.md#同一快应用的三种构建) | MQTT，0.1.0、[0.2.0](OFFICIAL-INSPECTOR.md#先编译联调包再开机) 联调及两页快照通过 | 重载后可热更新，两种页面状态均已验证 |
| Miwear 5.0 20250716 | XMS 全流程通过，另测[查询时自行退出](OFFICIAL-APPS.md#查询进程时应用自行退出) | MQTT 联调、堆用量与[独立小页面快照](OFFICIAL-INSPECTOR.md#20250716-的小页面快照)通过。SDK 0.2.0 取得[原包两页快照](OFFICIAL-INSPECTOR.md#20250716-的跨页快照复测)，另在[显式请求 GC 的联调](OFFICIAL-INSPECTOR.md#20250716-联调时显式请求垃圾回收)中取得两页快照。仍有[心跳超时](OFFICIAL-INSPECTOR.md#20250716-联调时的堆快照传输) | 重载后可热更新，另测应用主动保留状态 |
| 裸 5.0 20261106 | [调试、发布和 JSC 包](OFFICIAL-APPS.md#同一快应用的三种构建)显式调试启动通过，普通首次启动均超时。[切回驻留应用](OFFICIAL-APPS.md#切回仍驻留的应用)通过 | MQTT，联调及两页快照通过 | 重载后 Inspector 未重连。首次启动和[另开会话后](OFFICIAL-WATCH.md#裸-50-关机后继续调试差异包)热更新通过 |
| Miwear 5.0 20261106 | XMS 全流程通过 | MQTT，联调及两页快照通过 | 重载后可热更新，另测应用主动保留状态 |
| Miwear 5.0 实验版 20260717 | XMS 全流程通过 | MQTT，联调及两页快照通过 | 重载后可热更新，另测应用主动保留状态 |

从官方开发包观察的组件树是 JS 组件，和[原厂固件中的控件树及部署回执](OFFICIAL-PORTABILITY.md)分开。当前页热更新会重建页面，普通页面变量重置。状态保留依赖应用显式把测试值存入应用级内存并恢复。

## 复现框架查询

在已建立的[官方会话](OFFICIAL.md#启停日志和终端)内执行。以下代码用于支持安装、停止、卸载的镜像。`apps` 是[选定镜像的应用管理器](OFFICIAL-APPS.md)。测试包由本仓库 PulsePad 的临时副本构建，追加 `system.device`。只读取框架及显示相关字段。示例拒绝覆盖已安装的同名应用。

```js
import { mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { buildDeviceProbe, readDeviceInfo } from './emulator/official/verify/device.mjs'

const { target, bytes } = await buildDeviceProbe(session.kit)
if (await apps.info(target)) throw new Error('请改用空白测试设备')
const output = await mkdtemp(join(tmpdir(), 'vela-sdkinfo-'))
try {
  const file = join(output, 'sdkinfo.rpk')
  await writeFile(file, bytes)
  await apps.install(file)
  try {
    const after = session.log.cursor
    await apps.start(target)
    console.log(await readDeviceInfo(session, { after }))
  } finally {
    await apps.stop(target)
    await apps.uninstall(target)
  }
} finally {
  await rm(output, { recursive: true, force: true })
}
```

日志需包含本次应用输出的 `VelaLabSDKInfo` 记录。读不到记录、收到不完整 JSON、设备未返回可验证的宽高时会报错，不能作为 API 不存在的依据。

复现裸 5.0 20261106 的调试启动时，先安装 [Inspector 依赖](OFFICIAL-INSPECTOR.md#环境)。在上例确认同名包不存在后、调用 `apps.install` 前执行 `const inspector = await prepareInspector(session, target)`。从 `emulator/official/inspector/broker.mjs` 导入该函数，最后在 `finally` 中执行 `await inspector.close()`。

### PRE 4.0 的退出验证

使用 [PRE 管理器](OFFICIAL-APPS.md#vela-pre-40) 时需要保留完整包，直到确认 vapp 已退出。以下示例的 `file` 为新的本机输出文件，`touch` 是对当前 336×480 设备建立的 [输入控制器](OFFICIAL-INPUT.md)。只在一次性测试设备上执行。

```js
const { target, bytes } = await buildDeviceProbe(session.kit, { exitButton: true })
await writeFile(file, bytes, { flag: 'wx' })
await apps.install(file)
const after = session.log.cursor
await apps.start(target)
console.log(await readDeviceInfo(session, { after }))
await touch.tap({ x: 66, y: 164 }, { duration: 300 })
await session.log.wait(({ text }) => text.includes('VelaLabPressed 1'), { after })
const result = await apps.requestExit(target,
  () => touch.tap({ x: 166, y: 365 }, { duration: 350 }))
console.log(result)
if (result.status === 'exited') await apps.uninstall(file)
```

此选项只在测试包副本中增加 `system.app` 和调用 `app.terminate()` 的按钮。实测 `org.velalab.exitprobe` 首页为 ExitProbe / 0、API 2。按 1 后截图显示 ExitProbe / 1、API 21，末位 1 是按键追加的输入，不改变接口等级。按 Exit 后返回 `wrapper-remains`。此时不能继续启动其他 PRE 快应用。实测显式关机后另开会话，`await preApps(session).uninstall(file)` 成功。

另用 Linux 0.2.0、20250225、相同屏幕配置重复上述普通启动，设备仍报告 APILevel 2、platformVersionCode 1200。按 1 后收到 `VelaLabPressed 1`，点击 Exit 后应用线程 111 结束，主任务 110 残留。正常关机后再开同一设备，核对完整包 8 个文件一致，卸载成功。[4.0 直连调试](OFFICIAL-INSPECTOR.md#复现-40-两页联合验证)下也观察到这一限制。
