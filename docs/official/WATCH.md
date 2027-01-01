[文档](../README.md) / [官方模拟器](../OFFICIAL.md)

# 官方快应用的增量开发验证

这是独立的内部模块，沿用 [官方 SDK 的准备步骤](../OFFICIAL.md) 和 Node.js 24。只运行自己信任的工程和工具链。监听和编译可以离线运行，不需要启动设备，也不会自动部署。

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

[应用管理](APPS.md)和编译是分开的操作。以下代码针对已选定的开发设备和自己的应用，`first`、`second` 是同一个监听进程的两次成功构建记录。每次部署前都应确认实例、包名和希望保留的状态。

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
- 按[镜像的应用管理方式](APPS.md)确认安装目录，拉取已安装文件逐项比较。错误的基线会在停止应用前明确报错。使用官方控制模块的 `unzip -o` 路径，差异包临时文件按操作生成独立名称。解压后再次拉取，检查文件集和字节。这里的差异指**上行**内容，前后两次完整回读会产生额外下行开销。
- `diffAndReload` 在确认应用停止后失败，错误的 `stop` 字段保留停止回执，`cause` 保留原始错误。只有完整回读通过后启动失败，错误才额外包含 `diff`。此时先检查应用状态，避免重新部署已确认的变更。没有 `diff` 也不表示设备文件未写入。
- 同一应用的操作需要串行。解压并非原子替换，断开、空间不足或中途报错可能留下已停止的应用、临时包或部分写入。保留原始诊断，人工检查后可显式安装完整包。不会自动重试、卸载、重装或重启模拟器。

Linux SDK 0.1.0、`vela-watch-5.0` 20250716 实测。初始页面点击 1 后组件值为 `PulsePad / 1`、`1`。修改标题后部署 6,566 字节差异包，回执包含 AMS 的 destroyed、unzip 提取的 4 个条目和 AMS 的 resumed。回读 8 个应用文件通过，页面重新显示 `TapPad / 0`、`Type`。再次以首版为基线部署同一差异会因设备内容不一致而拒绝。

Miwear 5.0 20250716 在安装 PulsePad 时还会把 68 字节的 `common/logo.png` 解码到同目录的 `logo.bin`。实测安装目录有 8 个字节一致的原包文件，加上这个 112 字节的图标缓存。部署前从 manifest 图标名推导缓存路径，检查本次会话中目标包最近安装后的生成、注册日志，单独保留这一项的实际内容。部署后必须再次逐字节核对。其他未知文件、修改图标、覆盖缓存路径或缺少生成证据时拒绝差异部署。跨会话或日志被覆盖时应重新确认完整安装。

Linux SDK 0.1.0、`vela-miwear-watch-5.0` 20250716、466×466 圆屏，使用 `miwearApps(session)` 实测上述 `diffAndReload`。PID 188 的 PulsePad 点击 1 后，截图显示 `PulsePad / 1`、`1`。修改标题，收到 stopped 后上传 6,562 字节差异包，解压 4 项，唯一的应用文件变更是 `pages/index/index.js`。回读校验后启动 PID 215，截图为 `TapPad / 0`、`Type`。最后停止、卸载、确认安装目录消失、正常关机。这个流程无需调试连接。

## 页面热更新和状态保持

通过[官方 Inspector](INSPECTOR.md)连接选定的快应用后，当前页面的单个 JS 文件改变时可显式调用以下模块。仅适用于已验证的官方开发镜像。这里的 `base` 是已部署版本，`next` 为同一监听进程的下一次成功构建。先确认页面已显示，更新过程中不要切换页面。

```js
import { hotUpdate } from './emulator/official/inspector/hot.mjs'

const receipt = await hotUpdate(apps, inspector, base, next)
console.log(receipt.diff, receipt.file, receipt.route, receipt.elements)
```

- 先核对设备、包名、前台状态和文件基线。用目标包最近一次 AIOTJS 启动记录定位 JS 线程，再核对该线程上仍可见的页面。缺少启动记录时拒绝写入。差异包上传、解压、回读后，通过私有调试通道发送 `HMR.setScriptSource`。与上游开发工具一样使用 packagename、file 和 content。多脚本、资源、`app.js` 和未打开的页面不在当前验证范围。
- 部署期间换页或日志丢失会阻止发送通知。发布通知没有命令回执。依次等待原线程的 `HMR_setScriptSource` 和第一个重新显示的页面，核对路由，再读取同一连接中的组件树。其他应用的同名页面和控制台文本不作依据。期间应用重启、页面不符或读树时再次切页均不能确认。scriptId 仅在期间收到脚本事件时提供。只等 `Page.frameNavigated` 在旧镜像上曾超时，读取文档后才能稳定观察页面。需要按应用自己的语义检查数据和行为。
- 回读成功而运行时确认失败时，错误对象的 `diff` 保留已完成的文件部署信息。不要据此假定应用仍执行原版或已经切到新版。此时应检查实际页面和文件版本，再决定是否显式重载。结束调试时先停止应用，再关闭 Inspector。旧镜像一次未确认更新后在应用仍运行时关闭调试连接，随后设备发生断言，测试由宿主强制结束。
