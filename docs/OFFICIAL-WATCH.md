# 官方快应用的增量开发验证

这是独立的内部模块，沿用 [官方 SDK 的准备步骤](OFFICIAL.md) 和 Node.js 24。只运行自己信任的工程和工具链。监听和编译可以离线运行，不需要启动设备，也不会自动部署。

## 监听工程

从仓库根目录执行以下 ESM 代码。按本机安装路径调整 Toolkit 目录。

```js
import { loadToolkit } from './emulator/official/toolkit.mjs'
import { verifyWatch } from './emulator/official/verify/watch.mjs'

const kit = loadToolkit('node_modules/aiot-toolkit')
console.log(await verifyWatch(kit))
```

验证程序复制仓库 PulsePad 到临时隐藏目录，完成首次构建、修改页面、写入损坏的 manifest、修复、新增资源、删除资源。它会检查首次产物不被后续编译覆盖，旧输出目录保留，并在最后交换第二轮的完整包和差异包，确认两份都无法通过原回执。关闭后回收临时目录。

Linux x86_64、Node.js 24、Toolkit 2.0.5 实测六轮通过。首包 18,905 字节，把页面标题 PulsePad 换成 TapPad 后的差异包为 6,565 字节。第 3 轮语法错误单独上报，第 4 轮修复后基线仍是第 2 轮。

自行使用时，`watchProject(kit, project, { scratch })` 会启动独立子进程。默认在系统临时目录下创建私有工作目录，也可以用 `scratch` 指定已有目录。临时目录须在工程之外。示例在首次构建后等待一次源码保存。

```js
import { watchProject } from './emulator/official/watch.mjs'

const watch = await watchProject(kit, project)
try {
  let cursor = 0
  for (let i = 0; i < 2; i++) {
    const { value, cursor: end } = await watch.builds.wait(() => true, { after: cursor, timeout: 300000 })
    cursor = end
    if (value.error) throw new Error(value.error)
    console.log(value.revision, value.base, value.mode, value.selected, value.file, value.diff)
  }
} finally {
  console.log(await watch.close())
}
```

- `revision` 是本次构建序号，失败也计数。`base` 是上一次成功构建的序号。失败事件带 `error`，没有可部署的产物。只有再次修改源文件才发起下一轮。
- 每次成功生成独立的完整 RPK 快照 `file`，工具链生成差异包时还会有 `diff` 和 `diffList`。两种包都是开发产物。内联 Source Map 会包含源码。长期监听时用 `watch.discard(revision)` 释放确定不再需要的版本，部署前保留已安装的基线和待部署版本。
- 需要交给只接受完整包的验证程序时，保存原始成功回执 `value`，在监听结束前执行 `const bundle = await watch.readFull(value)`。它只接受同一监听器生成的回执，用生成时记录的 `fullSha256` 校验刚读到的字节。复制或重建的回执、失败的构建、已丢弃的文件和被替换的内容均报错。下游直接用 `bundle.bytes`，不再打开可能变化的路径。这个校验只确认所选文件与本轮构建结果一致。
- `watch.builds` 保留 64 次记录，`watch.log` 保留 1024 行子进程输出。用 `read(cursor)` 检查 `missed`，漏掉版本时需重新确认基线。`close()` 等待当前编译结束。`kill()` 显式终止卡住的进程。进程退出后回收所有快照，`completed` 返回退出状态和可能的清理错误。
- 目前只验证带 `src/app.ux`、`src/manifest.json` 的默认布局。可选 `package.json`，另测仅带 `velalab.json` 和 `src/` 的工程也能增量编译单页，源目录未新增 npm 文件。源码不能含符号链接，暂不支持自定义 `quickapp.config.js`。监视范围为 `src/`，修改依赖或工程配置后需重新开启。开发签名由工具链在临时工程处理，勿将这些包用于分发。

## 实现边界

Toolkit 2.0.5 的 FileLane 会忽略路径中带隐藏父目录的工程，构建期间只能保留一个后续构建参数，构建器还会替换 build、dist 目录。这里通过同版本工具自带的 chokidar 监视源文件，按路径合并编译期间的后续变化。独立进程持有一个 VelaUxBuilder 和 FileLane，复用本仓库的穿戴项目识别，所有可替换的输出放在临时工程内。

首次用 `START` 构建。已有 UX、JS、JSON 文件变更时用 FileLane 的 `collectFile` 选择源文件，再发 `UPDATE`。新增、删除、其他资源变化或上次编译失败时，刷新临时源码和预编译目录，再从全部源文件构建。`mode` 区分 initial、incremental 和 refresh。页面编辑实测只选中 `src/pages/index/index.ux`，Webpack、签名与打包步骤仍会运行。不能由文件选择数量推断整体加速比。

`file-lane`、`builder.fileLane`、`collectFile` 属于上游内部实现。升级 Toolkit 需先重跑验证。后续 VS Code 可直接订阅构建记录和诊断，以设备、已部署的构建序号、目标版本和部署方式为一次独立操作的输入。当前未改动 Rust 公共接口、CLI 或 MCP。

## 明确选择部署方式

[应用管理](OFFICIAL-APPS.md)和编译是分开的操作。以下代码针对已选定的开发设备和自己的应用，`first`、`second` 是同一个监听进程的两次成功构建记录。每次部署前都应确认实例、包名和希望保留的状态。

```js
import { diffAndReload } from './emulator/official/diff.mjs'

const installed = await apps.install(first.file)
await apps.start(installed.target)
// 检查首版页面后保存源码，取得 second。
const receipt = await diffAndReload(apps, first, second)
console.log(receipt.stop, receipt.diff, receipt.start)
```

| 调用 | 写入内容 | 应用状态 |
| --- | --- | --- |
| `apps.install(next.file)` | 完整 RPK，由设备安装器处理 | 需要先停止。安装后显式启动 |
| `apps.reload(target)` | 无 | 停止再启动，读取设备上已有的代码 |
| `diffAndReload(apps, base, next)` | 本次差异包 | 校验基线、停止、解压、回读、重新启动，页面状态会重置 |

- 限定已验证的官方开发环境。差异部署和页面热更新先按两轮成功回执中的 `fullSha256` 与 `diffSha256` 分别核对完整包和差异包，包含基线用过的差异包。检查、上传使用同一份内存中的字节。文件被替换或缺少对应摘要时，在查询设备、停止应用或写入之前拒绝。该检查用于识别构建产物，不能验证来源，只使用自己的可信工程和原始回执。
- 再比较包内容。包名、版本、manifest 配置变更、文件删除、差异缺失或内容不一致时拒绝。Toolkit 为完整包和差异包各自产生 `META-INF/CERT`，不会将包内证书当作 JS 源码变化。只有确认基线差异包里除证书外的每个文件都与基线完整包相符，才接受设备上的对应差异包证书。
- 按[镜像的应用管理方式](OFFICIAL-APPS.md)确认安装目录，拉取已安装文件逐项比较。错误的基线会在停止应用前明确报错。使用官方控制模块的 `unzip -o` 路径，差异包临时文件按操作生成独立名称。解压后再次拉取，检查文件集和字节。这里的差异指**上行**内容，前后两次完整回读会产生额外下行开销。
- `diffAndReload` 在确认应用停止后失败，错误的 `stop` 字段保留停止回执，`cause` 保留原始错误。只有完整回读通过后启动失败，错误才额外包含 `diff`。此时先检查应用状态，避免重新部署已确认的变更。没有 `diff` 也不表示设备文件未写入。
- 同一应用的操作需要串行。解压并非原子替换，断开、空间不足或中途报错可能留下已停止的应用、临时包或部分写入。保留原始诊断，人工检查后可显式安装完整包。不会自动重试、卸载、重装或重启模拟器。

Linux SDK 0.1.0、`vela-watch-5.0` 20250716 实测。初始页面点击 1 后组件值为 `PulsePad / 1`、`1`。修改标题后部署 6,566 字节差异包，回执包含 AMS 的 destroyed、unzip 提取的 4 个条目和 AMS 的 resumed。回读 8 个应用文件通过，页面重新显示 `TapPad / 0`、`Type`。再次以首版为基线部署同一差异会因设备内容不一致而拒绝。

Miwear 5.0 20250716 在安装 PulsePad 时还会把 68 字节的 `common/logo.png` 解码到同目录的 `logo.bin`。实测安装目录有 8 个字节一致的原包文件，加上这个 112 字节的图标缓存。部署前从 manifest 图标名推导缓存路径，检查本次会话中目标包最近安装后的生成、注册日志，单独保留这一项的实际内容。部署后必须再次逐字节核对。其他未知文件、修改图标、覆盖缓存路径或缺少生成证据时拒绝差异部署。跨会话或日志被覆盖时应重新确认完整安装。

Linux SDK 0.1.0、`vela-miwear-watch-5.0` 20250716、466×466 圆屏，使用 `miwearApps(session)` 实测上述 `diffAndReload`。PID 188 的 PulsePad 点击 1 后，截图显示 `PulsePad / 1`、`1`。修改标题，收到 stopped 后上传 6,562 字节差异包，解压 4 项，唯一的应用文件变更是 `pages/index/index.js`。回读校验后启动 PID 215，截图为 `TapPad / 0`、`Type`。最后停止、卸载、确认安装目录消失、正常关机。这个流程无需调试连接。

## 页面热更新和状态保持

通过[官方 Inspector](OFFICIAL-INSPECTOR.md)连接选定的快应用后，当前页面的单个 JS 文件改变时可显式调用以下模块。仅适用于已验证的官方开发镜像。这里的 `base` 是已部署版本，`next` 为同一监听进程的下一次成功构建。先确认页面已显示，更新过程中不要切换页面。

```js
import { hotUpdate } from './emulator/official/inspector/hot.mjs'

const receipt = await hotUpdate(apps, inspector, base, next)
console.log(receipt.diff, receipt.file, receipt.route, receipt.elements)
```

- 先核对设备、包名、前台状态和文件基线。用目标包最近一次 AIOTJS 启动记录定位 JS 线程，再核对该线程上仍可见的页面。缺少启动记录时拒绝写入。差异包上传、解压、回读后，通过私有调试通道发送 `HMR.setScriptSource`。与上游开发工具一样使用 packagename、file 和 content。多脚本、资源、`app.js` 和未打开的页面不在当前验证范围。
- 部署期间换页或日志丢失会阻止发送通知。发布通知没有命令回执。依次等待原线程的 `HMR_setScriptSource` 和第一个重新显示的页面，核对路由，再读取同一连接中的组件树。其他应用的同名页面和控制台文本不作依据。期间应用重启、页面不符或读树时再次切页均不能确认。scriptId 仅在期间收到脚本事件时提供。只等 `Page.frameNavigated` 在旧镜像上曾超时，读取文档后才能稳定观察页面。需要按应用自己的语义检查数据和行为。
- 回读成功而运行时确认失败时，错误对象的 `diff` 保留已完成的文件部署信息。不要据此假定应用仍执行原版或已经切到新版。此时应检查实际页面和文件版本，再决定是否显式重载。结束调试时先停止应用，再关闭 Inspector。旧镜像一次未确认更新后在应用仍运行时关闭调试连接，随后设备发生断言，测试由宿主强制结束。

Linux SDK 0.2.0 复测了两种日志格式。裸 5.0 20261106 在首次调试连接上更新，Miwear 5.0 20250716 先差异重载再更新。应用主动保存状态时，两者均读到 116 个元素，标题为 `HotPad / 1`，再按 1 得到 `HotPad / 3` 和输入值 `11`。两次都确认测试包已移除。

### 同一页面的对照实验

在空白的 336×480、340 DPI 测试设备上运行。每次临时构建、安装和卸载仓库 PulsePad 的测试副本，拒绝覆盖已有同名包。

```js
import { verifyHotUpdate } from './emulator/official/verify/hot.mjs'

console.log(await verifyHotUpdate(apps, { remember: true }))
console.log(await verifyHotUpdate(apps))
```

Linux SDK 0.1.0、`vela-watch-5.0` 20250716。首版标题 PulsePad，每次点击加 1。差异重载改名 TapPad。随后热更新同一页面为 HotPad，并把点击动作改成加 2。表中每格为计数和输入值。Type 表示空输入。

| 场景 | 首次按 1 | 差异重载后 | 再按 1 | 热更新后 | 新代码再按 1 |
| --- | --- | --- | --- | --- | --- |
| 普通页面私有变量 | 1，1 | 0，Type | 1，1 | 0，Type | 2，1 |
| 应用主动保留内存状态 | 1，1 | 0，Type | 1，1 | 1，1 | 3，11 |

运行时日志显示 `PageNavigator::replace`、Page destroy、new page 和 Page show。页面虚拟机重建，应用调试连接保持。第二组仅在按键时把计数和输入保存到 `this.$app.$def.saved`，在页面 `onInit` 显式恢复，未写入存储。普通页面的私有变量会重置。对没有提供状态管理的应用，不能承诺保留任意运行状态。

### 裸 5.0 新版的独立热更新

在 Linux SDK 0.2.0、20261106 上，调试连接在第一次关闭应用时断开。推送差异并重新启动后，能看到新的 `Page show`，但 90 秒内未等到本包再次附加 Inspector。另测第一次停止后显式关闭原调试连接、准备新配置、再启动同一个包，配置文件存在，任务到达 resumed 和首页，20 秒内设备仍未再次订阅。不能把页面出现当成调试已连通。

新会话中可单独验证首次启动后的页面热更新。

```js
console.log(await verifyHotUpdate(apps, { reloadFirst: false, remember: true }))
```

此选项会跳过 TapPad 对照组，直接在首次启动的 PulsePad 按 1 后更新为 HotPad。默认仍先测差异重载，遇到断连不自动切换路径。实测应用主动保留内存状态时，差异包 6950 字节，更新后显示 HotPad / 1、1，再按 1 显示 HotPad / 3、11。另开会话省略 `remember`，差异包 6675 字节，更新后显示 HotPad / 0、Type，再按 1 显示 HotPad / 2、1。两组均已停止卸载，包记录已不存在。

### 裸 5.0 关机后继续调试差异包

在同一台 Linux SDK 0.2.0、20261106 设备上可分两次开机验证。设备关机会丢失运行状态，只在调用方决定另开会话时执行。

1. 在同一监听进程中取三个相邻成功回执。第一份为首页 `press` 计数后增加 Console 日志的 PulsePad，第二份仅改标题为 TapPad，第三份改为 HotPad 且把 `this.count++` 改为 `this.count += 2`。保留三份回执和监听进程，勿删除输出目录。
2. 在空白设备上按[首次调试启动](OFFICIAL-INSPECTOR.md#连接与退出)安装第一份，按 1。实测组件显示 PulsePad / 1、1。调用 `diffAndReload(apps, first, second)`，上传 6666 字节。任务 resumed，重载后截图显示 TapPad / 0、Type，此时 `inspector.ready` 为假。显式停止该应用、关闭 Inspector 并正常关机，保留安装。
3. 对同一设备新建会话并等到 `ready()`，按下例验证已安装应用。这里的 `apps` 来自新会话的 `watchApps(session)`。仅在知道设备仍安装第二份应用、没有其他操作的前提下执行。任何一步失败都需要另行确认设备状态。

```js
import { waitForGuest } from './emulator/official/session.mjs'
import { prepareInspector } from './emulator/official/inspector/broker.mjs'
import { components } from './emulator/official/inspector/components.mjs'
import { hotUpdate } from './emulator/official/inspector/hot.mjs'

const target = 'org.velalab.pulsepad'
const inspector = await prepareInspector(session, target)
try {
  const after = session.log.cursor
  await apps.start(target)
  await waitForGuest(session, ({ text }) => text.includes('Page show page_info:name:pages/index,'),
    { after, timeout: 80000 })
  await inspector.attached({ timeout: 60000 })
  console.log((await components(inspector)).elements.length)
  console.log(await hotUpdate(apps, inspector, second, third, { timeout: 60000 }))
  // 核对新页面、按 1 并读取组件后，再决定何时停止和卸载。
} finally {
  await inspector.close()
}
```

实测第二次开机未重新安装，读到 TapPad / 0、Type。以第二份为基线热更新 6676 字节，通过完整文件、上次差异包证书和新包回读校验。更新后显示 HotPad / 0、Type，按 1 为 HotPad / 2、1，三次均读到 116 个组件。最后停止、卸载、正常关机。此结果只覆盖裸 5.0，Miwear 仍需本次会话的安装与图标生成证据。

### Miwear 5.0 的预编译与热更新

Miwear 从启动阶段读取调试地址，初次构建可能长于读取窗口。可在专用测试实例开机前准备完整包，等 XMS 就绪后执行一次验证。在[官方会话](OFFICIAL.md)的示例中取得 `kit`、`store`、`device`，先不要启动设备。检查函数只能在回调内使用一次。重复调用和回调结束后才开始都会报错。回收临时工程前会等已经开始的检查结束。

```js
import { launch } from './emulator/official/session.mjs'
import { miwearApps } from './emulator/official/miwear.mjs'
import { withHotUpdateProbe } from './emulator/official/verify/hot.mjs'

await withHotUpdateProbe(kit, async verify => {
  const session = await launch(store, device)
  try {
    await session.ready({ timeout: 240000 })
    const apps = await miwearApps(session, { timeout: 240000 })
    console.log(await verify(apps))
  } finally {
    const status = session.status()
    if (status.serial && !status.exit) console.log(await session.poweroff())
    else if (!status.exit) console.log(await session.kill())
  }
}, { remember: true, reloadFirst: false })
```

仅在一次性测试设备中运行。示例在未连接上设备时强制结束本次启动的进程。测试包占用时会报错。同一份临时工程仅供一次验证。Miwear 的前台状态来自 XMS 和进程表，更新前还会复核上次部署的文件和生成图标。按键等待[触摸驱动](OFFICIAL-INPUT.md#等待-miwear-触摸驱动)回执，随后检查 Console 和 JS 组件值。

Linux SDK 0.2.0、Miwear 20261106、466×466 实测如下，两个独立会话均在结束时停止、卸载并检查包记录已消失。

| 选项 | 冷启动按 1 | 差异重载并再次按 1 | 当前页热更新 | 再按 1 |
| --- | --- | --- | --- | --- |
| 上例，保留应用内状态 | PulsePad / 1、1 | 跳过 | HotPad / 1、1 | HotPad / 3、11 |
| 省略第三个参数，不保留状态 | PulsePad / 1、1 | TapPad / 0、Type → TapPad / 1、1 | HotPad / 0、Type | HotPad / 2、1 |

第一组热更新的差异包为 6950 字节。第二组差异重载为 6663 字节，进程从 469 变为 504，调试通道再次收到本包的 `App.started`。之后推送 6679 字节的差异包，PID 504 记录 `HMR_setScriptSource`、首页重新显示、`Pressed 1 2`。两组均只改变首页脚本。20250716 的 Miwear 曾在初次安装期间断开 MQTT，本表结果只对应 20261106。

### Miwear 5.0 的 20250716 复测

Linux SDK 0.1.0、466×466。早期一次实验中，已经收到调试地址确认，约 29 秒后、安装完成前发生 `MQTT_ERROR_SOCKET_ERROR`。不能把后续应用前台状态当成 Inspector 仍然可用。预编译缩短了启动后到提交安装之间的时间，但没有消除调试链路的超时风险。

在新会话按上例选 `remember: true, reloadFirst: false`，第 49 秒 XMS 就绪，第 54 秒开始安装，约 17 秒后安装完成。PID 273 的首页按 1 得 PulsePad / 1、1。推送 6945 字节的差异包，同一进程报告 `HMR_setScriptSource`，重新显示 116 个元素的首页。应用主动恢复后显示 HotPad / 1、1，再按 1 得 HotPad / 3、11。实测停止、卸载后包记录为空。

另开会话选 `remember: false, reloadFirst: true`。PID 277 的首页按 1 后，6664 字节差异包重载到 PID 312，依次收到本包的 `App.closed` 与 `App.started`。TapPad 首页计数归零，按 1 后计数 1、输入 1。随后推送 6677 字节的差异包，PID 312 执行页面热更新，显示 HotPad / 0、Type，再按 1 得 HotPad / 2、1。停止、卸载、关机通过。

### Miwear 5.0 实验版差异部署与热更新

Linux SDK 0.2.0、20260717、466×466。在已连接 Inspector 的应用上使用 `diffAndReload(apps, first, second)`。实测在 PID 248 的 PulsePad 点击 1 后显示 PulsePad / 1、1。收到 stopped 后，将 6662 字节的差异包推送至 `/data/app` 并解压到本应用目录。确认包文件和图标缓存后启动，PID 292 的 TapPad 首页计数为 0，输入为 Type。调试通道先收到本包的 `App.closed`，随后收到新的 `App.started`，再次按 1 后显示 TapPad / 1、1。

复现时按上面的预编译验证并选择 `remember: false, reloadFirst: true`。上述差异重载完成后，继续将首页改为 HotPad。实测推送 6678 字节的差异包，PID 292 发出 `HMR_setScriptSource` 并重新显示首页，组件树含 116 个元素。普通页面状态重置为 HotPad / 0、Type。再次按 1，收到 `Pressed 1 2`，页面显示 HotPad / 2、1，随后停止并卸载。

新会话选择 `remember: true, reloadFirst: false`。PulsePad 按 1 后直接热更新，差异包 6951 字节。应用主动恢复后页面为 HotPad / 1、1。再次按 1，收到 `Pressed 1 3`，页面为 HotPad / 3、11。两次点击的驱动回执与应用日志均匹配，停卸后确认包已消失。不同构建的元数据会影响压缩包长度。

### Miwear 4.0 差异部署

使用 [Miwear 4.0 管理器](OFFICIAL-APPS.md#vela-release-40) 调用相同的 `diffAndReload`。根据该镜像的快应用根目录验证旧包，将差异包暂存到 `/data/quickapp/app`，再解压并回读。仍需本次安装后同一应用、同一路径的图标生成和注册记录。

Linux 0.1.0、20250526 的开发测试中，首页输入 1，截图为 PulsePad / 1、1。保持同一监听进程，仅改标题。第二次构建的差异包 6569 字节，包含首页 JS、清单和两项构建元数据。停止线程 119，应用差异并核对原始文件、保留未变化的 `common/logo.bin`，再启动得到线程 215。截图为 TapPad / 0、Type。显式停止、卸载和关机成功。这是差异推送加重载，状态已重置。PRE 4.0 未验证通用停止，拒绝使用此流程。

### Miwear 4.0 差异部署后重新调试

在[启用 4.0 直连的会话](OFFICIAL-INSPECTOR.md#miwear-40-直连)中，已有安装、应用已停止，需要按调试方式启动两次。将普通 `diffAndReload` 中的停止、推送和启动分开执行。下面的 `apps` 是本会话的 `miwearApps(session)`。使用自己的临时 PulsePad 工程，在 `press` 计数后加 `console.log('Pressed', key, this.count)`。第一份回执为 `first`，用其完整包安装。第二份 `second` 改标题为 TapPad，把 `this.count++` 改为 `this.count += 2`。

```js
import { prepareDiff } from './emulator/official/diff.mjs'
import { startReleaseInspector } from './emulator/official/inspector/legacy.mjs'
import { observeSources, readPageSource } from './emulator/official/inspector/sources.mjs'

const target = 'org.velalab.pulsepad'
let current = await startReleaseInspector(session, target)
try {
  // 使用第一条连接核对首页，按 1 检查计数。
  const update = await prepareDiff(apps, first, second)
  if (!current.inspector.attachedTo(session, update.target) ||
      (await apps.task(target))?.pid !== current.launch.task.pid) {
    throw new Error('调试目标已变化')
  }
  console.log(await apps.stop(target))
  await current.inspector.close()
  console.log(await update.apply())
  current = await startReleaseInspector(session, target)
  const sources = await observeSources(current.inspector)
  const file = 'pages/index/index.js'
  const url = 'file://' + apps.directory + '/' + target + '/' + file
  const full = await watch.readFull(second)
  const page = await readPageSource(sources, url, full.files.get(file).getData())
  console.log(current.launch.task, page.script.scriptId)
  // 使用新连接读取组件、Console、样式，按 1 检查新代码。
} finally {
  await current.inspector.close()
}
```

如中途失败，检查任务和已部署文件后再操作。关闭 Inspector 只关闭调试连接。验证完成后仍须显式停止、卸载和关机。

Linux 0.2.0、20250526 实测。前台 PID 297，按 1 得 PulsePad / 1。停止后旧脚本观察器已失效。部署 6679 字节差异包，唯一代码变更为首页 JS。新调试连接确认 PID 427 前台，页面显示 TapPad / 0，按 1 得 TapPad / 2。两次均为 80 个元素，Console 计数分别为 1、2。取回的两版脚本各自与对应完整包逐字节一致，脚本 ID 从 2 变为 39。两次日志调用的 200:28 均映射到首页 UX 的 34:4，行列从 0 起。此处没有加入联合验证中的网络代码。应用停止、卸载、确认查无此包、设备正常关机。

### 4.0 的操作边界

静态核对 `@aiot-toolkit/emulator` 2.0.5 和 2.0.6-beta.29 的 `lib/instance/pre.js`，PRE 的 `closeApp` 调用 `reboot`，`reloadApp` 先重启整台设备再启动快应用。这里将应用停止与设备重启分开处理。[PRE 自行退出实测](OFFICIAL-MATRIX.md#pre-40-的退出验证)仍留有 vapp 主任务，不能在同一会话按普通重载处理。

PRE 支持**应用完全停止后的差异部署**。保留同一监听进程的两份相邻成功回执 `base` 和 `next`。在测试实例上用 `preApps(session).install(base.file)` 安装基线。若已运行过，先检查任务，残留的 vapp 也会阻止部署。需要时由调用方显式关机，再启动同一实例。确保会话就绪后执行以下操作。

```js
import { preApps } from './emulator/official/pre.mjs'

const apps = preApps(session)
const diff = await apps.update(base, next)
console.log(diff.target, diff.revision, diff.changes, diff.bytes)
console.log(await apps.start(diff.target))
```

部署只处理文件。与安装、启动和卸载共用本会话的互斥检查，复用上文的差异包和目录校验，推送前再核对任务表。不会调用重启、停止或启动。调试时可将最后一行换成显式的 `startPreInspector(session, diff.target)`，启动设备时须开启 4.0 调试端口。清理时保留本轮完整包和差异包，在应用任务完全结束后调用 `preApps(session).uninstallBuild(next)`。如需跨监听进程保存文件，可按原始回执保留两份字节和摘要并同步更新存放路径。

Linux 0.2.0、20250225，使用同一 PRE 设备的三次显式启动。初次安装 8 个文件，PID 81、线程 82，直连 Inspector 返回 80 个元素，标题为 PulsePad / 0。此时拒绝部署。第二次启动确认任务为空，差异包 6564 字节，含证书、构建信息、manifest 和首页 JS，回读核对成功。PID 82、线程 84，80 个元素，标题为 TapPad / 0。第三次启动时仅提供完整包的卸载在证书处拒绝，使用构建回执核对 8 个文件后卸载，确认目录不再存在。三次均显式关机。

另核对 `velajs-mcp@0.0.13` 的 `cli-debug-worker.js`。它向已连接的 MQTT 客户端发布 `HMR.setScriptSource`，没有该通道时走应用重载分支。当前已测的两款 4.0 镜像均通过 WebSocket 直连调试。不能从组件树和断点可用推断页面热更新可用。这里保留 Miwear 4.0 已验证的差异重载路径，未向 4.0 直连端口发送 MQTT 消息。
