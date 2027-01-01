[文档](../README.md) / [官方模拟器](../OFFICIAL.md)

# 从官方快应用开发流程到原厂固件

官方 SDK 的虚拟设备用于开发和调试。原厂固件使用原有的机型适配、配对和安装流程。两者能共用宿主上的编译结果，不能把某一方的运行时服务和设备命令直接当作另一方的能力。

## 已经实测的交集

[监听构建](WATCH.md)在同一个 Toolkit 2.0.5 开发进程内产生三份**完整** RPK。测试包名为 `org.velalab.retail`。第二份只改标题，版本号保持不变。第三份再改版本号。三个包均在原厂 `n66@3.1.32` 通过项目既有的伴侣安装路径，使用按变化安装策略。每次安装均取得 confirmed，并回读 8 个文件。

| 安装顺序 | versionCode / versionName | 回读文件总字节数 | 启动 PID | 实际观察 |
| --- | --- | ---: | ---: | --- |
| PulsePad-1 | 1 / 1.0 | 45296 | 61 | 点击 3 后为 PulsePad / 1，输入值 3 |
| TapPad-1 | 1 / 1.0 | 45290 | 71 | 新标题 TapPad / 0，输入框 Type |
| TapPad-2 | 2 / 1.1 | 45289 | 78 | TapPad / 0，输入框 Type |

每次读取原厂控件树均为 137 个节点。测试在更新之间使用任务分支内部的原厂关闭方法正常退出，再提交下一份完整包。相同版本号的页面修改也生效。这个实验验证了原厂重新安装和重新启动，不能据此推断设备收到差异包或保留了应用状态。字节数统计解包后的文件。重新构建时签名、时间戳和内嵌 Source Map 的临时路径可能变化，重复验证时应核对页面和版本语义。

另一组使用未经修改的 `org.velalab.pulsepad` 开发包。原厂 `q66@4.100.215` 回读 8 个文件、35092 字节，按 3 后首页为 PulsePad / 1，进入 Stats 看到 Keys entered 1、Last ten 3。从 PID 117 重启到 127，随后停止和卸载成功。原厂项目的[重启实现](../../emulator/src/guest/apps.rs)会核对设备调度器，和官方开发镜像的 AMS 回执分开判断。

### 生成相同测试序列

从仓库根目录运行以下 ESM 代码。只生成开发包，无需启动官方模拟器，不会连接或修改任何原厂实例。需要已准备的 2.0.5 工具链和用来存放产物的目录。

```js
import { mkdtemp, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { loadToolkit } from './emulator/official/toolkit.mjs'
import { withRetailBuilds } from './emulator/official/verify/retail.mjs'

const kit = loadToolkit('node_modules/aiot-toolkit')
const output = await mkdtemp(join(tmpdir(), 'retail-rpks-'))
await withRetailBuilds(kit, async builds => {
  for (const { name, bytes } of builds) {
    await writeFile(join(output, name), bytes, { flag: 'wx' })
  }
})
console.log(output)
```

在独立测试实例上按上表顺序安装。每次启动后确认页面，退出应用后再装下一份。应同时保留安装回执、回读文件数、进程号和界面文本。完整包和差异包具备不同的部署前提，不要把 `diff.rpk` 交给原厂伴侣安装器。

### 怎样确定原厂测试选中了完整包

测试工具使用当前监听进程的成功回执选出完整 RPK，在同一份字节上核对 SHA-256、读取清单并检查页面，再把这份字节交给上面的回调。回执缺失或内容已变会报错。不能根据扩展名、版本号或有无 `app.js` 选择部署对象。

在宿主上用 Toolkit 2.0.5 另建 `org.velalab.deployment`，保持版本号 1，先改首页标题，再只改 `app.ux` 生命周期回调。下表来自同一轮构建及独立的 Rust [产物检查](../../crates/artifacts/src/lib.rs)（`inspect_bytes`）。没有将差异包发送给原厂实例。

| 改动 | 完整包 / 差异包字节数 | 差异包的脚本 | Rust 检查差异包的结果 |
| --- | ---: | --- | --- |
| 首页标题 | 18933 / 6562 | 仅 `pages/index/index.js` | 拒绝，缺少非空应用入口 |
| 应用生命周期 | 19067 / 4257 | 仅 `app.js` | 识别为同包名、同版本的快应用，但两页脚本均缺失 |

两份差异包还含 `manifest.json`、`META-INF/build.txt` 和 `META-INF/CERT`，共 4 个文件。完整包为 8 个文件，包含图标和另一页脚本。两次 `CERT` 条目内容均与对应完整包不同。下列内部验证只复现编译及条目对照，不依赖原厂程序。

```js
import { loadToolkit } from './emulator/official/toolkit.mjs'
import { verifyPackageRoles } from './emulator/official/verify/retail.mjs'
const kit = loadToolkit('node_modules/aiot-toolkit')
console.log(await verifyPackageRoles(kit))
```

原厂按变化安装时会核对完整文件集合和内容摘要，包括 `META-INF`，并允许同名 PNG 生成的 `.bin`、`.gpu` 和 JS 生成的 `.jsc`。无变化才跳过，有变化仍然通过配对安装器交付完整应用并回读核对。此处可复用构建回执与完整包选择，差异写入和运行时重载仍需各自的设备协议和证据。

## 能力边界

| 项目 | 官方开发验证 | 原厂依据与结论 |
| --- | --- | --- |
| 监听和增量编译 | 修改单页可仅选中该 UX，随后生成完整 RPK 和差异包 | 在宿主运行。以上三次原厂安装直接使用每轮生成的完整 RPK |
| 重载 | [官方裸 5.0](APPS.md) 可单独停止、启动和重载 | 原厂重启可用。按原厂的前台、页面和任务证据确认，勿套用 AMS 日志 |
| 差异推送 | 已测开发设备的安装目录回读、ADB 上传、解压、再回读 | 原厂[程序校验](../../emulator/src/guest/program.rs)与[安装回执](../../emulator/src/install.rs)按完整应用处理。尚无对应的官方差异部署通道证据，不直接覆盖设备程序目录 |
| HMR | 当前页面替换时，应用主动保存在内存中的值可恢复，普通页面私有变量会重置 | 需要开发镜像中的调试通道和脚本更新处理器。未在原厂验证，不将重启或同版本重装标作 HMR |
| 界面、日志、Inspector | [官方 JS 组件、CSS 和调试事件](INSPECTOR.md) | 原厂[控件树](../../emulator/src/inspection.rs)与[快应用日志](../../emulator/src/console.rs)可用于页面断言和排错。未在原厂验证对应的 MQTT、断点、网络和堆快照能力 |

后续开发工具可共用工程监听和已构建版本列表。部署操作应明确绑定实例、目标包和选定方式，分别显示文件校验、运行时回执、页面断言。原厂只能选择已经验证的完整包安装与重启路径。官方镜像由独立的 [`velalab official`](../OFFICIAL.md) 入口管理。
