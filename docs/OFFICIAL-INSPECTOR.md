# 官方快应用 Inspector

[独立模块](../emulator/official/inspector/)面向受控的个人快应用调试。仅用于主动选定的 SDK 测试实例。这里的 DOM 和 CSS 来自 JS 运行时。[原厂固件控件检查](../emulator/src/inspection.rs)有自己的对象、元素编号、能力与限制，两者的元素编号不能混用。

## 环境

构建和控制模块均为 2.0.5，另参考 `@aiot-toolkit/emulator@2.0.6-beta.29` 的 MQTT/TLS 连接方式。Inspector 使用独立 npm 锁文件。5.0 消息通道固定为 aedes 0.51.3 与 selfsigned 3.0.1，4.0 直连单独使用 ws 8.23.4。npm 提示间接依赖的 uuid 8、10 已弃用。组件仅在此开发原型中使用，未加入主项目安装流程。

```sh
npm ci --ignore-scripts --no-fund --no-audit --prefix emulator/official/inspector
node --test emulator/official/test/protocol.test.mjs emulator/official/inspector/*.test.mjs
```

## 连接与退出

先按[官方会话说明](OFFICIAL.md)启动一台 `vela-watch-5.0` 20250716 设备，取得 `session`，准备已构建的 development RPK。在仓库根目录的 Node.js 24 模块中执行以下代码。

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

- 会话提前启动 TLS 服务并写入测试设备的 `/tmp/quickapp_debug_cfg.json`。只监听 127.0.0.1 的临时端口，SDK 内使用宿主别名 10.0.2.2。证书只在内存中。仅接收本次设备 ID 的调试主题。通过[完整的 NSH 列表](OFFICIAL.md#查询本机-nsh-命令)检查 `/tmp`，拒绝覆盖已有配置或在列表不完整时继续。关闭时只删除仍与本次写入完全一致的配置。没有对外提供调试服务。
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

选择专用的空白测试设备，`vela-watch-5.0`、336×480 矩形、340 DPI。启动并取得 `session` 后执行以下代码。此例需要安装 Inspector 的独立依赖和 2.0.5 工具链，使用[增量构建模块](OFFICIAL-WATCH.md)准备开发包。

```js
import { watchApps } from './emulator/official/apps.mjs'
import { verifyInspector } from './emulator/official/verify/inspector.mjs'

const apps = await watchApps(session, { timeout: 180000 })
console.log(await verifyInspector(apps))
```

验证程序只修改临时 PulsePad 副本。在 `press` 中输出参数并用 `@system.fetch` 访问本次宿主回环 HTTP 服务。它检查设备上没有同名快应用，安装、启动、读取组件、样式和脚本、设置断点、点击、检查变量、单步、继续、检查请求、抓堆快照，进入 Stats 再抓一次，最后停止并卸载本次安装的测试包。测试失败时也应检查设备状态。

验证程序在安装前后检查调试连接。如果连接在安装期间失效，跳过启动并清理本次安装。如果故障发生在启动中，先等应用管理器返回，再停止和卸载，避免与启动命令并发。停止失败时不继续卸载。验证和清理同时失败时，`AggregateError.cause` 保存原始错误，`errors` 包含两个错误。

### 先编译联调包再开机

Miwear 只在启动阶段读取调试地址。对已开机的设备运行 `verifyInspector` 会先准备调试通道，再启动编译。若首次编译较慢，可在开机前用同一测试工程生成完整包。以下示例使用[已选版本和自建设备](OFFICIAL.md#虚拟设备)的 `kit`、`store` 和 `device`，由调用方在编译成功后显式开机。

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
- `active = await active.stepOver()` 进入生成脚本下一行，旧调用帧立即失效。运行时此次没有回传列。用 `await active.resume()` 继续，再用 `await debug.remove(breakpointId)` 删除本次断点。后续 HTTP 请求收到响应。完整的清理顺序见[验证程序](../emulator/official/verify/inspector.mjs)。
- 断点能力属于探索项。此旧运行时在一次查询可断点位置时发生断言，未把该查询纳入模块。当前只使用已知的代码位置，不能假设桌面浏览器的 CDP 方法都可用。

### 裸 5.0 的 20261106 脚本名

Linux SDK 0.2.0、336×480。初次连接时 `Debugger.scriptParsed` 分别报告脚本 1 和 2，URL 同为 `file://app.js`。在首页执行 `Debugger.enable` 只重新报告脚本 2。读取已不在当前清单中的 1 曾超时。读取当前脚本 2 得到的内容与本地开发包里的 `pages/index/index.js` 完全一致。不能仅用 URL 认定页面。

使用本次构建的 `bundle`（[读取开发包](../emulator/official/rpk.mjs)），将前例按 URL 选脚本的两行替换为下列代码。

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

## Miwear 5.0

Linux SDK 0.1.0、`vela-miwear-watch-5.0` 20250716、466×466 圆屏。该镜像在系统启动时读取调试配置。实测 `getMqttAddrFromFile` 在 XMS 就绪附近每秒查一次，约 10 秒后报告 `open /tmp/quickapp_debug_cfg.json failed`，后续启动应用时没有再读取。一次延迟设置的实验虽然收到首页的 Page show，但未连接 Inspector，随后停止应用时设备断言，由宿主强制结束。不要在启动后先运行其他测试，再尝试接入调试。

在新会话 `ready()` 后尽早准备 Inspector，再按[应用管理](OFFICIAL-APPS.md)安装并启动自己的开发包。准备阶段会等待设备确认读取本次调试地址，并检查启动日志有无覆盖或读取结束的记录。错过时机后直接报告，不会自动重启或再次写入。不要把这个确认当成应用已连接，仍需等待 `attached()`。实测使用同一个本机 TLS 通道和 `/tmp/quickapp_debug_cfg.json`，未改动 `/data/debugger_ip.cfg`。Miwear 的 XMS 结束事件也会令本包对应的旧请求失效。

SDK 0.2.0、Miwear 20250716 的一次运行中，串口在 `[getMqttAddrFromFile:37] ide` 后插入带时间戳的 AfterSale 等线程日志。同一 stdout 稍后才输出 ` path ` 和完整配置，紧接着是 `ide connector start`。旧读取逻辑等满 180 秒，未启动应用。另一次插入点在设备名 `vela_emu` 之后，万年历线程输出多条日志才接上剩余设备名和 JSON 结尾。这次也在调试应用启动前失败。

读取时只将本次写入的完整字符串作为预期值。遇到上述带时间戳的插入，先比对前缀，再要求同一 stdout 的第一条无时间戳行精确匹配剩余部分。额外的普通行、跨流片段、错误端口或设备名、再一次读取和已越过连接器启动时机的记录均无法通过。回放上述两份及另外 33 份 Miwear 日志，均能确认各自的地址，替换设备名后均拒绝。另开会话实测约 42.3 秒确认配置，随后安装并连接了 PulsePad。

```js
import { miwearApps } from './emulator/official/miwear.mjs'
import { prepareInspector } from './emulator/official/inspector/broker.mjs'

const target = 'org.velalab.pulsepad'
const inspector = await prepareInspector(session, target)
try {
  const apps = await miwearApps(session)
  if (await apps.info(target)) throw new Error('请使用空白测试设备')
  await apps.install('/absolute/path/to/org.velalab.pulsepad.debug.1.0.rpk')
  await apps.start(target)
  await inspector.attached({ timeout: 90000 })
  console.log(await inspector.request('Runtime.getHeapUsage'))
  await apps.stop(target)
  await apps.uninstall(target)
} finally {
  await inspector.close()
}
```

实测开发版 PulsePad 首页有 116 个 JS 元素，计数器为 PulsePad / 0、颜色 #68d6c4，堆用量 usedSize 219938、totalSize 424488，脚本映射指向首页 UX 第 36 行第 5 列。收到 Miwear 的 stopped 后 `inspector.ready` 为 false。

### 圆屏调试验证

在另一台刚启动的空白设备中使用以下代码。此例只读取堆用量，省略快照和增长分组。默认仍会请求两份完整堆快照，失败时不会自动改成只读用量。不要在同一个会话中先运行上面的手动示例。

```js
import { miwearApps } from './emulator/official/miwear.mjs'
import { verifyInspector } from './emulator/official/verify/inspector.mjs'

const apps = await miwearApps(session, { timeout: 240000 })
console.log(await verifyInspector(apps, { snapshots: false }))
```

Linux SDK 0.1.0、20250716 的本轮验证在 XMS 就绪约 4 秒后确认设备读到调试地址。首页和 Stats 分别为 116 和 6 个 JS 元素。首页计数器颜色 #68d6c4、字号 19px，两条 height 分别为 30px、29px。触摸 1，命中 press、click 调用栈，局部变量 key 为字符串 1。生成脚本 202 行 29 列对应首页 UX 第 36 行第 5 列，单步到下一行并继续。Console 收到 Pressed 1 1。本机 HTTP 服务收到一次 GET，Inspector 确认 200、16 字节。两页的 usedSize / totalSize 分别为 220935 / 426816、274571 / 501036。最终 stopped、卸载后查无此包、系统正常关机，宿主退出信号 SIGUSR1。

这台旧版 Miwear 在同时使用断点、Console 与网络观测的联合验证中未能取到完整堆快照。该次实测已确认本机请求、断点和单步，`Runtime.getHeapUsage` 正常返回。`HeapProfiler.takeHeapSnapshot` 约 15 秒后报告 MQTT keep alive timeout。随后停止应用时出现系统断言和系统自行复位，宿主按显式关机请求退出。无法确认快照完整性。该结果不能外推到其他镜像，也不把已读到的堆用量算作快照。

### 20250716 的小页面快照

另做一次对照。复制 PulsePad 工程到临时目录，保留 UX 文件不变。在副本的 `src/manifest.json` 只改以下三项，然后用[完整首包构建](OFFICIAL-WATCH.md#监听工程)得到独立的开发包。先完成编译，再启动空白的 20250716 Miwear 测试设备。

| 字段 | 取值 |
| --- | --- |
| package | `org.velalab.statsprobe` |
| name | `StatsProbe` |
| router.entry | `pages/stats` |

在 XMS 就绪后立即为这个包准备 Inspector，确认读到本次调试地址，安装并启动开发包。等本包 `attached()` 和 `Page show page_info:name:pages/stats`，由 `components(inspector)` 确认直接显示 Stats 页面，只有 6 个 JS 元素。本次不启用断点、Console 和网络观测。使用[堆分析](#堆分析)的 `observeHeap(inspector)`，依次读取 `usage()` 和一次 `snapshot()`。

实测 PID 274，组件树可见 Keys entered、Last ten、Empty、Back。堆用量为 usedSize 159595、totalSize 312244。`HeapProfiler.takeHeapSnapshot` 用时约 2.56 秒，收到 1821 个节点、2034 条边，节点自身字节总和 31741。退出应用、卸载、关机均成功。这次改变了启动页面和同时启用的调试模块，无法据此断定首次超时的原因。

在另一个会话中使用未改动的 PulsePad，仍只查询组件树、堆用量和快照。首页 116 个元素，显示 PulsePad / 0、Type，usedSize 213010、totalSize 412872。请求快照后约 15.4 秒报告 `keep alive timeout`。这次直接用宿主结束自建的一次性实例，未向失去调试连接的应用发送停止命令。由此可见，仅关闭额外的调试观测不能确保大页面取到快照。各次执行的主机负载也不同，不能推出固定的元素数量上限。

第三次采用独立开发包 `org.velalab.keyprobe`，仍让 `pages/index` 为入口，只把 `index.ux` 初始数据中 `keys` 的值改成 `['1']`，保留原来的屏幕布局、脚本和 Stats 页。同样只观察组件和堆。首页 11 个元素，usedSize 206304、totalSize 376596，14.1 秒收到完整快照，1925 个节点、2171 条边、自身字节总和 36907。点击 (314,408) 后确认进入 Stats，6 个元素，Keys entered 为 0、Last ten 为 Empty。堆用量此时为 259922、450864，第二次快照约 15.1 秒后仍因 keep alive timeout 失败，由宿主结束实例。直接以 Stats 启动和从首页进入 Stats 的快照结果不同。

### 20250716 搭配 Linux SDK 0.2.0

使用同一份未改动的 PulsePad 完整开发包，在新的 466×466 圆屏设备测 `vela-miwear-watch-5.0` 20250716 和 SDK 0.2.0。系统仍报告 Xiaomi Watch S4、`NuttX 12.3.0 463897d2c31`。这是手动选择的交叉组合。主机负载也有变化，不能将结果差异只归因于 SDK 版本。

按上面的小页面快照流程，换回 PulsePad 原包。只观察组件和堆。PID 295 的首页显示 PulsePad / 0、Type，共 116 个元素。堆用量 213010/413168，约 2.8 秒收到完整快照，2100 个节点、2486 条边，自身大小之和 43950 字节。对这份快照也运行了[保留大小分析](#按需计算保留大小)，所有节点可达，逐节点移除复核一致。

使用 [Miwear 触摸](OFFICIAL-INPUT.md#等待-miwear-触摸驱动)点击 (314,408)，等待 Stats 的 `Page show`，6 个元素，Keys entered 为 0，Last ten 为 Empty。堆用量 266628/487260，第二次抓取约 15.2 秒后 MQTT 报告 `keep alive timeout`。

另一次独立冷启动对照，核对同一 VVD 与先前的安装和图标生成记录，回读 8 个应用文件和 112 字节的缓存。PID 246 启动后确认原首页 116 个元素，跳过首页堆查询，进入 Stats 后才首次启用 HeapProfiler。此时堆用量 266628/487340，首次快照仍在约 15.1 秒后断连。两次 Stats 日志均到达 `CDP_sacn_heap_in_memory number is 797`。不能把失败归因于连续调用了两次快照。两次断连后均从宿主显式结束自建进程，没有向失联的应用发起清理或重试。

### 20250716 的跨页快照复测

另建 466×466、320 DPI 测试设备，仍用 SDK 0.2.0 和 Miwear 20250716。以下两次独立会话均使用未改动的 PulsePad 开发包，从首页点击 (314,408) 进入 Stats，确认 116 → 6 个元素，Stats 为 0、Empty。仅观察组件、堆用量与快照。在宿主测试程序中记录本次调试通道的字节计数和完整 MQTT 消息长度，不读取额外的数据流，不改动心跳或请求期限。

PID 416 到达 Stats 后才启用 HeapProfiler。按 2.0.5 DevTools 的 `panels/profiler/HeapSnapshotView.js` 默认选项，调用一次 `HeapProfiler.takeHeapSnapshot`，传入 `{ reportProgress: true, captureNumericValue: false, exposeInternals: false }`。按[堆分析](#堆分析)的规则核对回复和分片。用量 266628/487236，约 3.51 秒成功。

PID 301 使用本项目现有的 `heap.snapshot()`，首页和 Stats 各一次。默认仍取数值，并明确传递 `treatGlobalObjectsAsRoots: true`。两页分别记录到扫描数量 717、797。两份快照可达节点数均等于节点总数，未遇到弱引用。

| 页面 | usedSize / totalSize | 耗时 | 分片数 | JSON 字节 | 节点 | 边 | 自身字节 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 首页 | 213010 / 412936 | 3.02 秒 | 1 | 73354 | 2100 | 2486 | 43950 |
| Stats | 266628 / 487084 | 4.50 秒 | 1 | 78262 | 2228 | 2659 | 51084 |

两次 Stats 的分片数、JSON 长度和所有类型与名称分组的计数及自身大小均相同。第二次会话中，Stats 出现进度消息后约 49 ms 收到长度为 84811 字节的 MQTT 负载及成功回复，分片中的 JSON 为 78262 字节。对比同会话的两页，`bytecode` 增加 15 个、2760 字节。两次均已停止并卸载，关闭调试通道后设备各记录一次 `MQTT_ERROR_SOCKET_ERROR`，已在调试结束之后。系统正常关机，宿主退出信号 SIGUSR1。

再开会话用[预编译联调包](#先编译联调包再开机)同时观测断点、Console、网络和堆，保留默认的两次快照。编译 4.685 秒，XMS 约在第 45.8 秒就绪。PID 441 首页按键 1 和本机 GET 200 均完成，随后出现 `CDP_sacn_heap_in_memory number is 740`，串口约 20 秒没有新行。第一次快照报告 `keep alive timeout`。本次验证程序仍确认应用已停止和卸载，未出现系统断言，测试宿主显式结束本进程。

这些结果说明同一镜像可以完成跨页采集。不同会话间宿主负载也有变化，无法判定旧的心跳超时由请求参数或分片接收引起。没有增加自动重试或按版本切换参数。

### 20250716 联调时的堆快照传输

继续在 SDK 0.2.0 上使用预编译联调包。暂停派发其他固件的测试任务后，已有的两台模拟器仍在执行，主机没有独占。PID 481 在首页完成按键和本机请求，仍在扫描 740 时出现 MQTT 心跳超时。清理中还观察到[读取进程表期间应用自行退出](OFFICIAL-APPS.md#查询进程时应用自行退出)。这次控制了新任务的派发，不能由此推断设备在空闲主机上的表现。

再建同版本 466×466 设备。在独立会话中依次完成原先的样式、源码断点、单步和局部变量断言，确认 Console 消息、本机网络 200 和 16 字节。随后显式请求 `Debugger.disable` 和 `Network.disable`，均返回成功。只对这次实验关闭两项观测，没有修改默认验证过程。

PID 451 首页 `usedSize` 为 220935、`totalSize` 为 427016，仍扫描 740。快照请求后约 135 ms，宿主在本机调试连接上采到的累计接收计数为 81502 字节，随后每 250 ms 采样直至断开，计数未再变化。15.008 秒后请求失败。事件记录没有覆盖，未收到进度通知、快照分片或成功回复。没有证据指向宿主拼接 JSON 分片失败。此次设备报告应用自行退出，串口未见另一次 `am_main: stop`，随后卸载成功，原始的 `keep alive timeout` 仍然上报。

### 20250716 联调时显式请求垃圾回收

在[先编译再开机示例](#先编译联调包再开机)中将最后的选项改为 `{ collectBeforeSnapshot: true }`，或在已开机的空白设备使用 `verifyInspector(apps, { collectBeforeSnapshot: true })`。每页读取一次用量、请求一次 `HeapProfiler.collectGarbage`、再读用量，最后按原参数取完整快照。此命令来自 2.0.5 DevTools 的 `core/sdk/HeapProfilerModel.js`。每项 `samples` 中 `beforeCollection` 为请求前的用量，外层用量为请求后的值。

这个选项只用于内部联调验证，默认关闭，不与 `snapshots: false` 同用。请求可能改变被观察的堆和时序，失败时保留原始错误，不会因心跳超时自动请求垃圾回收、重试、切换镜像或更改期限。

首次在独立实验中保留所有观测器，按上述顺序请求。SDK 0.2.0、Miwear 20250716、PID 294，首页与 Stats 为 116 和 6 个元素，计算样式 #68d6c4、19px，两条 height 为 30px 和 29px。触摸 1 后在 press、click 调用栈中读到字符串 `key="1"`。从 0 起的脚本位置 201:28 映射到首页 UX 35:4，单步至 202。Console 参数为 Pressed、1、1。唯一的本机 GET 返回 200、16 字节。两次 GC 请求都收到 `{}`，每页请求前后的用量均相同。

| 页面 | usedSize / totalSize | 快照耗时 | 节点 | 边 | 自身字节 |
| --- | --- | ---: | ---: | ---: | ---: |
| 首页 | 220935 / 427280 | 3.66 秒 | 2144 | 2542 | 45135 |
| Stats | 274571 / 501556 | 4.77 秒 | 2272 | 2715 | 52287 |

两页各一份进度通知和一个数据分片，事件无丢失，扫描数量分别为 740 和 820。停止、卸载、查无此包和关机均成功。关闭调试连接后设备另有一次 `MQTT_ERROR_SOCKET_ERROR`。不能据协议回执断言实际释放了内存，也不能把不同会话的结果差异归因于 GC 请求。

改用内部 `withInspectorProbe` 和 `collectBeforeSnapshot: true` 再启动一次，编译 6.555 秒，PID 264。首页完成按键和本机请求，进入快照扫描 740 后，下一行串口输出已是约 28 秒后。此次仍然报告 `keep alive timeout`，随后系统确认本包已停止和卸载。显式请求 GC 不能保证旧镜像每次都返回快照。

另一次冷启动使用 `verifyInspector` 的同一选项。XMS 在第 26.2 秒就绪，随后准备调试并编译，PID 295。首页完成按键、网络请求与完整快照，进入 Stats，第二份快照在扫描 820 后断连，约 17 秒后设备报告 MQTT 错误。该次应用仍已停止、卸载，没有输出不完整的双页比较。两次失败后测试程序均从宿主结束了自己的实例。

最后在同一个 VVD 上降低并发，显式用 `withInspectorProbe` 和 `{ collectBeforeSnapshot: true }` 复核。仍用同一镜像与默认超时。开机前构建 15.247 秒，冷启动后 24.42 秒 XMS 就绪，约 26.7 秒启动 MQTT。本包 PID 273，首页和 Stats 分别为 116 和 6 个元素，样式、调用栈、源码映射、单步、Console、网络断言及两页的节点数、边数、自身字节数均与上表一致。用量分别为 220935/426784 和 274571/501148，两个 `beforeCollection` 均与请求后相同。`bytecode` 增加 15 项、2760 字节。拒绝了对同一验证函数的第二次调用，确认应用已停止、已卸载，进程表与包记录均无目标。调试通道关闭后有一次设备端 `MQTT_ERROR_SOCKET_ERROR`，正常关机，宿主退出信号 SIGUSR1。该结果验证了完整流程，旧版心跳超时仍可能复现。

### 既有安装的调试验证

复测 StatsProbe 时另遇到安装器耗时较长的情况。XMS 约 48 秒才完成安装，调试通道在安装结束前已超时。此时继续等到本次安装返回，未向应用发送启动命令，随后从宿主结束了这台一次性模拟器。

显式开启新会话，在启动阶段准备 Inspector。先核对同一个 VVD、包记录和原始开发包，使用 [verifyInstalled](../emulator/official/rpk.mjs) 对照完整包回读 8 个文件。该包由本次测试安装，已记录同一 VVD、同一路径的 XMS 图标生成和注册日志，另有 112 字节的 `common/logo.bin`。仅在这些条件已核对后直接启动该开发包，未再次安装。实测 PID 288，6 个元素，usedSize 159595、totalSize 312420，13.67 秒取得 1821 个节点、2034 条边、自身字节总和 31741。停止、卸载、关机均确认。

复现时可先在独立测试会话安装并正常关机，保留安装和图标证据，再显式开始调试会话。这里验证的是已安装自有开发包能否调试，没有放宽差异部署所需的同会话证据，也没有在超时后自动重启设备。

### Miwear 5.0 的 20261106 启动时序

Linux SDK 0.2.0 实测该版也在系统启动期间读取调试配置。没有准备 Inspector 时，先看到 `qemu channel start`，随后报告读取超时与 `open /tmp/quickapp_debug_cfg.json failed`。另开会话按上例显式选择 `snapshots: false`，XMS 约在第 45 秒就绪，第 49 秒确认读到本次调试地址。启动确认现在同时覆盖新旧两版 Miwear，不会在读取已结束后继续写入无效配置。

实测首页 116 个 JS 元素，Stats 为 6 个，计数器颜色 #68d6c4，字号 19px。源码断点在首页 `.ux` 第 36 行第 5 列命中，调用栈 press、click，变量 `key="1"`，单步后继续。Console 返回 Pressed、1、1，本机 GET `/pulse?id=1` 收到 200、16 字节。两页 `usedSize` 分别为 228227、282263。XMS 停止和卸载均确认，关闭 Inspector 后设备输出了一次 `MQTT_ERROR_SOCKET_ERROR`，发生在本次调试已结束之后。

20261106 的一次差异重载中，MQTT 保持原订阅，依次发出本包的 `App.started`、`App.closed`、`App.started` 和 `App.closed`。协议层也识别带本包名称的 `App.closed`。即使未收到进程退出日志，也会立即使上一轮对象和未完成请求失效。新的 `App.started` 必须再次核对包名。其他包的关闭事件与缺少包名的 `App.closed` 不作为本包退出依据。

另在 20261106 新会话省略 `snapshots`，使用[带驱动确认的点击](OFFICIAL-INPUT.md#等待-miwear-触摸驱动)，再次验证同一断点、本机网络请求和两页组件。这次取到了两个完整堆快照，停机前应用停止和卸载成功，未发生系统复位。

| 页面 | usedSize | totalSize | 节点 | 边 | 节点自身字节总和 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 首页 | 228227 | 307748 | 2172 | 2573 | 46258 |
| Stats | 282263 | 370248 | 2304 | 2751 | 53615 |

两次快照分组相减，bytecode 增加 15 项、2760 字节，Array 增加 16 项、896 字节，Object 增加 14 项、784 字节。这里测量了不同页面，不能据此判断内存泄漏。此结果也没有消除 20250716 的快照故障。

### Miwear 5.0 实验版 20260717

Linux SDK 0.2.0 实测该版在启动时同样只读一次调试地址。未准备 Inspector 的会话中，系统输出 `open /tmp/quickapp_debug_cfg.json failed`。另开测试会话，按[圆屏调试验证](#圆屏调试验证)显式关闭快照。第 62 秒 XMS 就绪，第 66 秒设备日志确认读到本次调试地址。只对已选定的 Miwear 5.0 配置执行这项确认。4.0 使用单独的直连方式。

本次测试包进程为 248，首页与 Stats 分别有 116、6 个 JS 元素。首页计数器颜色 #68d6c4，字号 19px。点击 1 后命中 `press`、`click`，局部变量 `key="1"`。生成脚本第 202 行第 29 列对应 `src/pages/index/index.ux` 第 36 行第 5 列，单步至下一行后继续。Console 返回 Pressed 1 1，本机 GET `/pulse?id=1` 返回 200、16 字节。两页 `usedSize` 分别为 227964、282000。收到本包 `App.closed`，停卸后确认包已消失。关闭 Inspector 之后设备输出一次 `MQTT_ERROR_SOCKET_ERROR`。

另开会话用 `await verifyInspector(apps)` 重测，同样的两页联调通过。两次 `HeapProfiler.takeHeapSnapshot` 均成功，随后正常停止、卸载、关机。

| 页面 | usedSize | totalSize | 节点 | 边 | 节点自身字节总和 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 首页 | 227964 | 307344 | 2171 | 2571 | 46257 |
| Stats | 282000 | 369868 | 2303 | 2749 | 53614 |

按类型和名称分组，两页之间 bytecode 增加 15 项、2760 字节，Array 增加 16 项、896 字节，Object 增加 14 项、784 字节。三项差值与 20261106 实测相同，绝对节点数和边数不同。仅凭这两页的差值无法区分页面内容变化与内存泄漏。

## PRE 4.0 直连

按[官方会话说明](OFFICIAL.md)启动 `vela-pre-4.0`，显式设置 `{ legacyInspector: true }`。按[框架查询示例](OFFICIAL-MATRIX.md#pre-40-的退出验证)构建并安装 ExitProbe，先不要启动它。在同一会话调用以下代码。

```js
import { startPreInspector } from './emulator/official/inspector/legacy.mjs'
import { components } from './emulator/official/inspector/components.mjs'

const { inspector, launch } = await startPreInspector(session, 'org.velalab.exitprobe')
try {
  const tree = await components(inspector)
  const counter = tree.elements.find(e =>
    e.attributes.some(([k, v]) => k === 'value' && v === 'ExitProbe / 0'))
  console.log(launch.task, tree.elements.length, await tree.style(counter.id))
  console.log(await inspector.request('Runtime.getHeapUsage'))
} finally {
  await inspector.close()
}
```

`startPreInspector` 会启动这一个应用，使用 2.0.5 控制模块的 `vapp --jsdebugger=10.0.2.15:101` 参数。已有 vapp 任务时拒绝。首先确认启动、JS 线程和同一线程的 CDP 服务成功日志，再连接本机转发端口。连接后等待该包目录下完整的 `app.js` 脚本地址，确认前不发送调试命令。4.0 的直连通道没有 5.0 的 MQTT 生命周期通知。应用关闭、进程退出或连接中断会终止观察。连接失败时应用可能已经运行，关闭 Inspector 也不会自动退出应用。退出与卸载参照 [PRE 应用管理](OFFICIAL-APPS.md#vela-pre-40)。

Linux 0.1.0、20250225，实测 PID 52、线程 53，首页返回 80 个 JS 元素。计数器 `nodeId=4`，其 `value` 为 `ExitProbe / 0`，未返回 class。计算样式为 height 30px、fontSize 19px、color #68d6c4。该次堆用量 usedSize 573573、totalSize 805308。收到入口、首页和 Stats 三个脚本地址，前缀为 `file:///data/quickapp/app/org.velalab.exitprobe/`。点击退出时先收到 WebSocket 1006，随后应用报告 App Closed。不能把断线单独当作成功停止。Node 24 自带的 WebSocket 客户端在此镜像连接阶段返回 1006，独立的 ws 客户端实测可用。

### PRE 的 Console

在上述 `try` 中调用 `const js = await observeConsole(inspector)`，然后点击 ExitProbe 的 1 键。实测得到 `Runtime.consoleAPICalled`，两个参数的类型均为 string，值分别为 `VelaLabPressed`、`1`。4.0 直连发送带编号的 `Runtime.enable` 后会收到控制台事件，未观察到对应请求编号的回复。此路径只要求独立的 `Console.enable` 回复，输出内容仍需通过 `js.wait` 或 `js.read` 实际核对。

另有两次 20250225 测试在建立 WebSocket 时遇到 `Invalid Sec-WebSocket-Accept header`，在调用观察方法前中断。保留校验和错误，不自动重连。重新启动的独立测试设备能正常连接。

### PRE 的源文件映射

4.0 直连在 `Debugger.enable` 之前已经发出脚本清单，启用后不会重发。连接仅服务一次应用启动，因此 `observeSources` 可从本次连接的起点读取通知。历史已被覆盖时会报错。5.0 通道跨应用重启时仍从本次启用的游标开始。以下代码按实际安装路径选择脚本。

```js
const sources = await observeSources(inspector)
const url = 'file:///data/quickapp/app/org.velalab.exitprobe/pages/index/index.js'
const { scriptId } = sources.scripts().find(script => script.url === url)
const page = await sources.source(scriptId)
console.log(page.original({ scriptId, lineNumber: 225, columnNumber: 28 }))
```

本轮开发包首页的 `scriptId` 为 2，取回的脚本文本长度 25751，逐字与安装 RPK 中的首页脚本相同。上例为该次构建中 `console.log('VelaLabPressed', key)` 的生成位置，按从 0 开始的行列映射到 `webpack://velalab-pulsepad/src/pages/index/index.ux` 的第 53 行第 4 列，名称 `console`。构建变化时应先在当前脚本中重新定位该调用。

### PRE 的断点、单步和堆快照

使用上述 ExitProbe 的首页脚本定位 `console.log('VelaLabPressed', key)`。可用 `await observeDebugger(inspector)` 的 `breakpoint` 设置该生成位置，触摸 1 后等待 `paused`。实测 20250225 第 225 行第 28 列命中，调用栈为 `press`、`(native)`、`<anonymous>`、`click`，当前帧的局部变量 key 是字符串 1。单步越过后到第 227 行，设备未给出列号。随后成功继续并删除本次断点。

4.0 直连的 `Debugger.stepOver` 实测没有带编号的回复。直接等待回复会超时，此时新的暂停可能已发生。当前按真实事件顺序检查本次 `Debugger.resumed` 和其后的 `Debugger.paused`。继续时也要求收到 `Debugger.resumed`。旧暂停帧不可复用。相同会话中，`observeHeap` 在触摸前报告 usedSize 573573、totalSize 805100，继续后完整堆快照为 4219 个节点、5481 条边、节点自身合计 524026 字节。

## Miwear 4.0 直连

在干净的 `vela-release-4.0` 20250526 设备启用 `legacyInspector`。使用[调试启动](OFFICIAL-APPS.md#miwear-40-调试启动)的地址和应用启动校验。需要安装上述独立 Inspector 依赖。下例的 `file` 是[自行构建的 ExitProbe](OFFICIAL-MATRIX.md#pre-40-的退出验证) 完整包。

```js
import { miwearApps } from './emulator/official/miwear.mjs'
import { startReleaseInspector } from './emulator/official/inspector/legacy.mjs'
import { components } from './emulator/official/inspector/components.mjs'

const apps = await miwearApps(session)
if (await apps.info('org.velalab.exitprobe')) throw new Error('存在同名测试包')
const { target } = await apps.install(file)
let attached
try {
  attached = await startReleaseInspector(session, target)
  const { inspector, launch } = attached
  console.log(launch.task, (await components(inspector)).elements.length)
  console.log(await inspector.request('Runtime.getHeapUsage'))
} finally {
  await attached?.inspector.close()
  await apps.stop(target)
  await apps.uninstall(target)
}
```

此运行时会主动通知其他已安装应用的脚本地址，不能仅凭列表中有目标名称确认当前应用。模块先检查本包前台任务以及同一线程的启动、CDP 和页面显示回执。只接收目标应用目录中的脚本，再请求文档核对 `Page.frameNavigated` 中的 `hap://包名`。其他应用的脚本通知直接丢弃，不读取其内容。所选应用切出前台时立即中止该观察会话。

Linux SDK 0.1.0 实测自有 ExitProbe PID 139，收到本包三项脚本，首页 80 个 JS 元素。计数器文字为 ExitProbe / 0，样式 30px、19px、#68d6c4。堆用量 571594/802232。取回首页源码与 RPK 逐字匹配，在 225:28 断下，映射到首页 UX 的 53:4。实测调用栈含 press 与 click，局部 key 为字符串 1，单步到第 227 行，继续后收到 VelaLabPressed、1。停止时调试观察终止，应用停止、卸载和设备关机各自得到成功回执。

### 4.0 静态文本

PRE 的 Stats 实测有 6 个 JS 元素。动态数字可带 `value` 属性，静态按钮却可能只有直接子文本节点。测试中的 Exit 按钮元素编号为 126，父容器编号为 127。元素自身的 nodeValue 为空，属性列表为空，画面和编号为 0 的子文本节点均显示 Exit。现在 `elements` 的 value 在元素值缺失时读取直接子文本，不把子控件的文字累加到父容器。原始 `root` 仍保留设备返回的所有节点与字段。

## 复现 4.0 两页联合验证

使用两台独立空白测试设备，启动时均显式启用 `legacyInspector`。这里用的是本仓库 PulsePad 的临时副本，与上面的独立 ExitProbe 源码行号不同。在各自的 `session.ready()` 后调用。

```js
import { verifyInspector } from './emulator/official/verify/inspector.mjs'
import { preApps } from './emulator/official/pre.mjs'
import { miwearApps } from './emulator/official/miwear.mjs'

// 对 466×466 Miwear 4.0 会话执行，完成或失败后会尝试停止并卸载。
console.log(await verifyInspector(await miwearApps(releaseSession)))

// 对 336×480 PRE 4.0 会话执行，preFile 必须指向尚不存在的本机文件。
const preFile = '/absolute/path/to/keep-for-uninstall.rpk'
console.log(await verifyInspector(preApps(preSession), { preFile }))
```

PRE 没有经验证的通用停止操作。脚本保留完整 RPK，并将测试副本 Stats 页的 Back 按钮改为 Exit。测试失败也保留该文件。若会话留下主任务，请显式关机后在原设备新建会话，然后执行 `await preApps(newSession).uninstall(preFile)`。如失败发生在应用启动前，先检查 `info` 和 `task`。不要直接删除设备目录。

Linux 0.1.0 实测，两者在首页和 Stats 均为 80、6 个 JS 元素。按 1 后命中 `press`，当前帧 201:28 映射到首页 UX 的 35:4，局部变量 key 为字符串 1，单步到 202。Console 记录 Pressed、1 和计数 1。向宿主本机服务发起的唯一请求为 `GET /pulse?id=1`，Network 与服务端均观察到，状态 200、接收 16 字节。以下记录两次完整堆快照。

| 镜像 | 首页节点 / 边 / 自身字节数 | Stats 节点 / 边 / 自身字节数 |
| --- | --- | --- |
| PRE 20250225 | 4229 / 5486 / 523356 | 4392 / 5699 / 535915 |
| Miwear 20250526 | 4209 / 5460 / 522010 | 4372 / 5673 / 534569 |

两组的 Object 类均增加 20 个，合计增加 7808 字节。快照时 UI 不同，此处没有提供内存泄漏证据。Miwear 测试完成后停止和卸载成功。PRE 点击 Exit 后线程 111 结束、主任务 110 残留，结果明确返回 `wrapper-remains`。另开会话后原包的 8 个文件回读匹配，卸载成功。

Linux 0.2.0 另建 Miwear 20250526 设备，实测同一联合验证通过。首页和 Stats 仍为 80、6 个元素。断点映射、单步、Console 和 Network 结果同上，两次完整堆快照的节点、边和自身字节数分别与表中 Miwear 行一致。堆用量分别为 566480/796740、620197/859692。已停止、卸载和正常关机。另一次开机验证了[差异部署后重新调试](OFFICIAL-WATCH.md#miwear-40-差异部署后重新调试)。

同一运行程序另建 PRE 20250225，首页、Stats 的元素数和调试结果也与 0.1.0 一致。两次完整快照的节点、边和自身字节数见表中 PRE 行。堆用量分别为 568804/800432、622575/863472。点击 Exit 后应用线程 84 结束，主任务 82 残留。设备正常关机，后续新会话用保留的完整 RPK 核对 8 个文件并卸载成功。
