[文档](../README.md) / [官方模拟器](../OFFICIAL.md)

# 官方快应用 Inspector

[独立模块](../../emulator/official/inspector/)面向受控的个人快应用调试。仅用于主动选定的 SDK 测试实例。这里的 DOM 和 CSS 来自 JS 运行时。[原厂固件控件检查](../../emulator/src/inspection.rs)有自己的对象、元素编号、能力与限制，两者的元素编号不能混用。

## 环境

构建和控制模块均为 2.0.5，另参考 `@aiot-toolkit/emulator@2.0.6-beta.29` 的 MQTT/TLS 连接方式。Inspector 使用独立 npm 锁文件。5.0 消息通道固定为 aedes 0.51.3 与 selfsigned 3.0.1，4.0 直连单独使用 ws 8.23.4。npm 提示间接依赖的 uuid 8、10 已弃用。组件仅在此开发原型中使用，未加入主项目安装流程。

```sh
npm ci --ignore-scripts --no-fund --no-audit --prefix emulator/official/inspector
node --test emulator/official/test/protocol.test.mjs emulator/official/inspector/*.test.mjs
```

## 连接与退出

先按[官方会话说明](../OFFICIAL.md)启动一台 `vela-watch-5.0` 20250716 设备，取得 `session`，准备已构建的 development RPK。在仓库根目录的 Node.js 24 模块中执行以下代码。

```js
import { watchApps } from './emulator/official/apps.mjs'
import { prepareInspector } from './emulator/official/inspector/broker.mjs'

const apps = await watchApps(session)
const { target } = await apps.install('/absolute/path/to/org.velalab.pulsepad.debug.1.0.rpk')
const inspector = await prepareInspector(session, target)
try {
  await apps.start(target)
  await inspector.attached({ timeout: 60000 })
  console.log(await inspector.request('Runtime.getHeapUsage'))
  // 在这里调用其他观察方法，结束后显式停止测试应用。
  await apps.stop(target)
} finally {
  await inspector.close()
}
```

- 会话提前启动 TLS 服务并写入测试设备的 `/tmp/quickapp_debug_cfg.json`。只监听 127.0.0.1 的临时端口，SDK 内使用宿主别名 10.0.2.2。证书只在内存中。仅接收本次设备 ID 的调试主题。通过[完整的 NSH 列表](../OFFICIAL.md#查询本机-nsh-命令)检查 `/tmp`，拒绝覆盖已有配置或在列表不完整时继续。关闭时只删除仍与本次写入完全一致的配置。没有对外提供调试服务。
- `attached()` 等待设备订阅以及指定包的 `App.started`，只收到 MQTT 连接不算已附加。按 CDP 请求 ID 匹配回复。调用超时、协议错误、实例退出、设备断开或应用结束都会显式报告，未完成的请求不会重发。应用主动重启时应再次等 `attached()`，重新取得脚本、节点等运行时对象。
- 若同一批次先收到回复或匹配事件，随后应用结束并立即重启，宿主恢复处理时可能已是同包的新进程。等待附加、请求、Console、网络与断点等待在交付成功结果前核对原应用是否还在运行，先前已经发生的协议或观察错误原样返回。单向通知发送期间原应用结束时，同样不能向新进程报告成功或自动重发。此前已发出的消息是否生效仍需单独观测。可用 `node --test emulator/official/test/inspector-lifetime.test.mjs` 复现模拟消息顺序和并发场景。
- 如果编译或安装期间调试连接已经断开，首次 `attached()` 保留错误，直到真实的新订阅到来。Miwear 20250716 的一次实测中，配置读取成功，安装结束前设备报告 `MQTT_ERROR_SOCKET_ERROR`，应用能显示首页，旧逻辑在 90 秒后才报告等待超时。应在能提前编译时先准备好初始包，并分别检查配置读取、通道状态、应用进程和页面。
- `inspector.changes` 记录连接变化，`inspector.events` 保留最近 1024 条调试通知。通过 `read(游标)` 读取并检查 `missed`，或 `wait(谓词, { after, timeout, signal })` 等待。在提交报告前处理可能含应用数据的日志，勿直接上传原始抓取内容。

## 实测范围

Linux x86_64、SDK 0.1.0、`vela-watch-5.0` 20250716、NuttX 12.3.0 463897d2c31。调试对象为 PulsePad 开发副本，另加测试日志和向自己的本地 HTTP 服务发起的请求。应用可以在连接后正常进入首页，返回 `Runtime.getHeapUsage` 的 usedSize、totalSize。IDE 界面、Windows 运行、原厂穿戴固件的 Inspector 连接均未在这里验证。

另测同一个 Inspector 先打开应用、进入 Stats、正常停止，再显式启动同一个包。SDK 会在 AMS 已报告 destroyed 后才断开旧的 MQTT 连接。此时旧请求已失效，迟到的断连不影响下一次显式连接。两次启动均接收到本包事件并可查询组件，退出后 `/tmp` 无本次配置残留。

## 组件与计算样式

```js
import { components } from './emulator/official/inspector/components.mjs'
const tree = await components(inspector)
const counter = tree.elements.find(node => node.attributes.some(([k,v]) => k === 'class' && v === 'counter'))
if (counter) console.log(counter.value, await tree.style(counter.id))
```

`DOM.getDocument` 返回的完整树见 `tree.root`。可选元素列表排除了多个编号都为 0 的 `#text` 叶子。实测 PulsePad 首页有 116 个元素，计数器为 `text`、`class=counter`、`PulsePad / 0`。节点编号一次为 4，另一次为 124，不能跨页面硬编码。`CSS.getComputedStyleForNode` 返回 `color=#68d6c4` 与 `fontSize=19px`，还先后出现 30px 和 21px 两条 height，按原顺序保留。点击 Stats 后读取到 6 个元素和文本 Keys entered、Last ten、Back。旧页面的样式查询会要求重新获取组件树。

## 复现完整调试过程

选择专用的空白测试设备，`vela-watch-5.0`、336×480 矩形、340 DPI。启动并取得 `session` 后执行以下代码。此例需要安装 Inspector 的独立依赖和 2.0.5 工具链，使用[增量构建模块](WATCH.md)准备开发包。

```js
import { watchApps } from './emulator/official/apps.mjs'
import { verifyInspector } from './emulator/official/verify/inspector.mjs'

const apps = await watchApps(session, { timeout: 180000 })
console.log(await verifyInspector(apps))
```

验证程序只修改临时 PulsePad 副本。在 `press` 中输出参数并用 `@system.fetch` 访问本次宿主回环 HTTP 服务。它检查设备上没有同名快应用，安装、启动、读取组件、样式和脚本、设置断点、点击、检查变量、单步、继续、检查请求、抓堆快照，进入 Stats 再抓一次，最后停止并卸载本次安装的测试包。测试失败时也应检查设备状态。

验证程序在安装前后检查调试连接。如果连接在安装期间失效，跳过启动并清理本次安装。如果故障发生在启动中，先等应用管理器返回，再停止和卸载，避免与启动命令并发。停止失败时不继续卸载。验证和清理同时失败时，`AggregateError.cause` 保存原始错误，`errors` 包含两个错误。

### 先编译联调包再开机

Miwear 只在启动阶段读取调试地址。对已开机的设备运行 `verifyInspector` 会先准备调试通道，再启动编译。若首次编译较慢，可在开机前用同一测试工程生成完整包。以下示例使用[已选版本和自建设备](../OFFICIAL.md#虚拟设备)的 `kit`、`store` 和 `device`，由调用方在编译成功后显式开机。

```js
import { launch } from './emulator/official/session.mjs'
import { miwearApps } from './emulator/official/miwear.mjs'
import { withInspectorProbe } from './emulator/official/verify/inspector.mjs'

await withInspectorProbe(kit, device, async check => {
  const session = await launch(store, device)
  try {
    await session.ready({ timeout: 240000 })
    const apps = await miwearApps(session, { timeout: 240000 })
    console.log(await check(apps))
  } finally {
    const status = session.status()
    if (status.serial && !status.exit) console.log(await session.poweroff())
    else if (!status.exit) console.log(await session.kill())
  }
}, { snapshots: false })
```

此例只用于一次性测试设备，若还未连接上设备就出错，最后会从宿主结束本次启动的进程。`snapshots: false` 明确选择仅测堆用量。省略此项会请求两次完整快照。启动、安装或调试失败时不会另选镜像、切换工作负载或重试。

联调包的本机 HTTP 服务从编译前持续到验证结束。验证函数只允许在本次回调内执行一次，核对设备 ID、镜像、工具链和原始完整包回执，拒绝覆盖已安装的同名应用。退出时关闭调试、回收 HTTP 服务和临时工程。

Linux SDK 0.2.0、Miwear 20250716、466×466 的一次测试，构建 5.18 秒，开机后约 40.1 秒安装服务就绪，42.7 秒观察到 MQTT 启动。两页 116、6 个元素，脚本 201:28 对应首页 UX 35:4，变量 key 为字符串 1，单步到 202。Console 收到 Pressed、1 和计数 1。唯一的本机 GET 请求返回 200 和 16 字节。堆用量分别为 220935/427280 和 274571/501612。第二次调用同一验证函数被拒绝。应用已停止、卸载并确认包不存在，正常关机。

同一 SDK 搭配裸 5.0 20250716、336×480 时，从 `apps.mjs` 导入 `watchApps` 替换示例中的 `miwearApps`，省略最后的 `{ snapshots: false }`。这次编译用时 26.52 秒，完成后再开机。两页元素数量、断点映射、变量、单步、日志和网络结果同上。首页堆快照有 2144 个节点、2542 条边、45135 自身字节，Stats 有 2272 个节点、2715 条边、52287 自身字节。再次调用被拒绝，确认测试包已卸载。两组时间来自不同负载的实测，只说明可以把编译耗时移出启动窗口。

### 日志和网络

```js
import { observeConsole } from './emulator/official/inspector/console.mjs'
import { observeNetwork } from './emulator/official/inspector/network.mjs'

const js = await observeConsole(inspector)
const network = await observeNetwork(inspector)
// 此时点击首页的 1。
const pressed = await js.wait(e => e.params?.args?.[0]?.value === 'Pressed')
console.log(pressed.value.params.args)
const { transfer, cursor } = await network.finished({ timeout: 30000 })
console.log(transfer.request.method, transfer.response?.status, transfer.received)
```

20250716 实测 `Runtime.consoleAPICalled` 返回字符串 Pressed、字符串 1、数字 1。运行时将第三个参数标成 number，传回的值仍为字符串。该事件的 callFrames 为空，不能由此推断源文件位置。读取时保留原始类型和值，也保留运行时异常通知。

HTTP 服务实际收到一次 `GET /pulse?id=1`。按 requestId 关联 `requestWillBeSent`、`responseReceived`、`dataReceived`、`loadingFinished`，得 200、16 字节。失败分支保留 `loadingFailed` 的错误信息。用 `network.read()` 查看未完成的请求和丢失事件数，或 `network.finished({ after: cursor })` 等下一次终态。这是运行时的网络事件，不覆盖设备全部流量。

接入时请求可能已经发出。没有观察到起始事件的响应仍可记录，后续同编号的新请求从零计数。重定向信息只更新尚未结束的请求。单测覆盖了这两种编号复用、数值编号 0、缺失编号和额外的头部通知。以下联调中实际收到的编号各不相同。

#### 同一请求在不同镜像上的结果

Linux、SDK 0.2.0。临时工程使用上面的 PulsePad 测试方式，把本机服务的第 2 至 4 次响应改为下表内容。每次点 1，分别看服务端路径、Network 通知和 JS 回调。三台新设备都读到 116 个组件。

| 本机服务 | `vela-watch-5.0` 20261106 | `vela-watch-5.0` 与 `vela-miwear-watch-5.0` 20250716 |
|---|---|---|
| 200，16 字节 JSON | 收到 16 字节，传输完成，JS 成功 | 两者相同 |
| 404，正文 `missing` | 收到 7 字节，传输完成，JS 成功回调给出 404 | 两者的 JS 均报 404。只有请求和额外头部通知，保持 pending。裸版另一次等待 18 秒也没有终态 |
| 302 到 `/done`，随后 200 | 只报告最终 200、16 字节，JS 报 300，响应类型不匹配 | 两者都收到 `loadingFailed`，错误为 `other`，JS 报 300 |
| 204，无正文 | 传输完成，received 为 0，encoded 为 1，JS 成功 | 裸版收到第四次请求后客户机中断，未收到结果。Miwear 只测前三次 |

三者的服务端都看到跳转后的 `/done`。不要根据 Network 终态推断业务成功，也不从 Console 文本推算缺失的网络事件。20261106 与 Miwear 均已核对卸载和关机。旧裸版中断后宿主报告会话结束和应用清理失败，已停机并删除一次性设备。同轮另有两次在测试应用安装前中止，分别为宿主磁盘空间不足和开机后 NSH 未返回版本。

### 源文件、断点和单步

```js
import { observeDebugger } from './emulator/official/inspector/debugger.mjs'

const debug = await observeDebugger(inspector)
const script = debug.sources.scripts().find(s => s.url === 'file://pages/index/index.js')
const page = await debug.sources.source(script.scriptId)
const lineNumber = page.scriptSource.split('\n').findIndex(line => line.includes("console.log('Pressed"))
const columnNumber = page.scriptSource.split('\n')[lineNumber].indexOf("console.log('Pressed")
console.log(page.original({ lineNumber, columnNumber }))
```

仅需脚本和映射时可单独调用 `sources.mjs` 的 `observeSources(inspector)`。脚本从 `Debugger.getScriptSource` 获取，实测与开发包内 JS 完全一致。解析脚本内嵌的 Source Map v3，不根据设备提供的路径读取宿主文件，也不下载外部映射。缺少映射或生成行未覆盖时返回 null。模块的行列从 0 起。以下实测描述用编辑器习惯的 1 起。

- 加入日志和网络调用的测试副本中，生成的 `pages/index/index.js` 第 202 行第 29 列，对应 `src/pages/index/index.ux` 第 36 行第 5 列的 console。
- `debug.breakpoint({ scriptId, lineNumber, columnNumber })` 使用 `Debugger.setBreakpointByUrl`。记录事件游标，点击 1 后 `debug.paused({ after })` 返回调用帧，栈顶为 press，下层为 click。用 `await active.variables()` 可读到局部变量 `key="1"`。
- `active = await active.stepOver()` 进入生成脚本下一行，旧调用帧立即失效。运行时此次没有回传列。用 `await active.resume()` 继续，再用 `await debug.remove(breakpointId)` 删除本次断点。后续 HTTP 请求收到响应。完整的清理顺序见[验证程序](../../emulator/official/verify/inspector.mjs)。
- 断点能力属于探索项。此旧运行时在一次查询可断点位置时发生断言，未把该查询纳入模块。当前只使用已知的代码位置，不能假设桌面浏览器的 CDP 方法都可用。

### 裸 5.0 的 20261106 脚本名

Linux SDK 0.2.0、336×480。初次连接时 `Debugger.scriptParsed` 分别报告脚本 1 和 2，URL 同为 `file://app.js`。在首页执行 `Debugger.enable` 只重新报告脚本 2。读取已不在当前清单中的 1 曾超时。读取当前脚本 2 得到的内容与本地开发包里的 `pages/index/index.js` 完全一致。不能仅用 URL 认定页面。

使用本次构建的 `bundle`（[读取开发包](../../emulator/official/rpk.mjs)），将前例按 URL 选脚本的两行替换为下列代码。

```js
import { readPageSource } from './emulator/official/inspector/sources.mjs'

const file = 'pages/index/index.js'
const page = await readPageSource(debug.sources, 'file://' + file, bundle.files.get(file).getData())
const script = page.script
```

优先匹配唯一页面 URL。只有当前会话只报告一个 `file://app.js`，且请求的是 `file://pages/` 下的页面时，才将其列为候选。两种情况都要逐字节核对，保留 CDP 实际报告的 URL 和 scriptId。

在同一版裸 5.0 的完整验证中，首页和 Stats 分别返回 116、6 个 JS 元素。断点命中生成脚本 202 行 29 列，映射到首页 `.ux` 36 行 5 列。取得 press、click 两帧和局部变量 `key="1"`，单步到 203 行。本机收到 GET `/pulse?id=1`，设备报告 200、16 字节。两次完整堆快照的节点数为 2172、2304。结束后正常停止并卸载。

### 堆分析

```js
import { observeHeap, compareHeaps } from './emulator/official/inspector/heap.mjs'

const heap = await observeHeap(inspector)
console.log(await heap.usage())
const before = await heap.snapshot()
// 进入 Stats 后再抓取一份。
const after = await heap.snapshot()
console.log(compareHeaps(before, after).slice(0, 10))
console.log(after.pathTo(after.largest[0].index))
```

20250716 的一次独立实验在首页、Stats 和返回首页后分别抓取数据。结果受调试器开关、页面历史和垃圾回收时机影响。验证程序另外在点击和断点调试后采样，数值会有差异。

| 页面 | usedSize | totalSize | 节点 | 引用边 | 节点自身大小之和 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 首页 | 219938 | 238200 | 2114 | 2508 | 44666 |
| Stats | 273556 | 293460 | 2242 | 2681 | 51800 |
| 返回首页 | 267807 | 286692 | 2139 | 2551 | 48226 |

`reportHeapSnapshotProgress.finished` 实测早于第一个数据分片。一份记录中 `done`、`total` 均为 17136，随后才收到 74379 字节的 JSON，不能把进度值当成传输字节数。必须等到同一应用会话内的成功回复，按事件顺序拼接字符串分片，并校验节点、边和偏移。分片字段缺失、类型有误、未收到分片或事件丢失均直接报错。调试通道断开时保留原始错误，即使已有部分数据可以解析，也不返回快照。

`groups` 与 `compareHeaps` 按类型、名称汇总自身大小。`pathTo` 从合成根查找一条不含弱引用的最短路径，不表示对象独占的全部内存。几次采样不能证明泄漏。堆快照可能含业务数据，验证程序只输出统计摘要。

### 按需计算保留大小

小对象也可能独占一组大数组。对一份已验证的快照显式调用 `retention()`，可以算出移除某个节点后会一起失去强引用路径的节点总大小。默认采集和分组不会执行此分析。示例沿用上面的 `before`，也可以在宿主对本地快照运行 `analyzeHeap(raw).retention()`。

```js
const result = before.retention()
console.log(result.reachableCount, result.ignoredWeakEdges, result.unreachableBytes)
for (const node of result.largest) {
  console.log(node.index, node.type, node.selfBytes, node.retainedBytes, node.immediateDominator)
}
```

- 以索引 0 的合成根为起点，沿快照中除 `weak` 外的边遍历，包含 `internal` 和 `shortcut`。按逆后序计算直接支配节点，再沿支配树自底向上累加自身字节数。环、重复引用和多条路径不会重复计算同一节点。没有可识别的合成根或遇到缺失的边类型时报告错误。
- `nodes[i].immediateDominator` 是所有根到该节点的强引用路径上离它最近的必经节点索引。根和不可达节点此值为 `null`。不可达节点保留 `selfBytes`，标为 `reachable: false`，`retainedBytes` 为 `null`。其自身大小只计入 `unreachableBytes`。`ignoredWeakEdges` 只统计从可达节点出发而跳过的弱引用。
- `largest` 按保留大小列出根以外的前 20 个可达节点。父节点已包含被它支配的子节点，不能把榜单各项相加。节点索引只适用于本次快照。结果取决于引擎导出的图和边类型，不能预测下次垃圾回收会实际释放多少内存。

Linux 0.1.0、裸 5.0 20250716 的一次独立 PulsePad 首页快照有 2129 个节点、2525 条边，全部可达，未遇到弱引用，根保留 44974 字节。对象 175 自身 56 字节，保留 5739 字节。数组 1218 自身也为 56 字节，保留 3744 字节，直接支配节点为 175。在宿主逐个移除这 2129 个节点，分别重算可达性，逐项复核保留大小和直接支配节点一致。

可用 `node --test emulator/official/test/retention.test.mjs` 在本地复现小图对照。覆盖全部 512 种含自环选择的三节点有向图，另测弱引用、不可达节点、多入口环和 16000 层深链。
