# 从清单到设备

## 先认清构建器

1. `velalab inspect .` 列出工程类型和入口文件。多个入口时运行 `velalab build src/manifest.json`。`velalab toolchain check --project .` 诊断实际依赖。新建模板只用 Vela 系统模块时不需要 `package.json`。
2. 默认由 Node.js 加载共享 AIoT Toolkit 的 VelaUxBuilder。首次安装共享工具需要 Node 和 npm，可执行 `velalab toolchain install quickapp`。用 `toolkit` 或 `toolkitPath` 在 `velalab.json` 固定选择，也能用 `--tool-version` 或 `--tool-path` 单次选择。使用外部 Toolkit 时查它自己的 JSC 依赖。
3. 调试和发布默认开启 JSC。确需比对源码执行问题时，在已有 `quickapp.config.js` 合并 `enableJsc: false`。中间文件在工程根目录下的 `.velalab-build-*`，构建结束后清理。内置适配器写 `dist/` 或 `--output`，不要通过 `outputPath` 和 `releasePath` 猜位置。
4. 发布用 `velalab build --release`，先确认发布签名。常见位置是 `sign/release/private.pem` 和 `certificate.pem`，或直接在 `sign/` 下。保留原私钥，缺签名时报告具体缺项。
5. 已有项目的 npm 脚本只有被显式选中时才接管。下例只示范依赖自有流程时的配置，脚本要实际存在。

```json
{
  "type":"quickapp",
  "build":{
    "debug":"npm run build",
    "release":{"command":"npm run release","artifact":"out/clock.rpk"}
  }
}
```

脚本在工程根执行，`VELALAB_ENTRY` 是被选中的清单绝对路径。字符串写法要求 `dist/` 顶层有唯一的新增或更新 RPK，多个输出就写 `artifact`。该模式不能再传工具版本或路径。未配置的模式仍用内置适配器。

## 原厂固件操作

以下每行是独立的 MCP `tools/call.params`。替换实例、包名和服务器可读的本次产物绝对路径。先确认目标已开机、配对，必要时唤醒。对仍在运行的旧版本先按需要正常退出，再安装和启动。

```jsonl
{"name":"device_quickapp","arguments":{"instance":"lab9","action":"install","path":"C:/work/tally/dist/org.example.tally.debug.1.0.rpk"}}
{"name":"device_quickapp","arguments":{"instance":"lab9","action":"list","package":"org.example.tally"}}
{"name":"device_quickapp","arguments":{"instance":"lab9","action":"launch","package":"org.example.tally"}}
{"name":"device_widget_tree","arguments":{"instance":"lab9","text":"记一次","timeout_ms":5000}}
{"name":"device_logs","arguments":{"instance":"lab9","source":"quickapp","lines":15}}
```

`install` 核对 `observed`，`list` 查登记和程序各自的版本。`launch` 返回值顶层的 `queued` 只说明提交，`pid` 表示任务存在，`page_shown` 可能是历史事件。用最新树和截图确认当前页。点击取当前节点中心，核对屏幕朝向，下一次等待用预期变化后的文本。需要日志分段时按原来源传回 `cursor`，查看 `gap`、`truncated` 和 `live`。

没有 MCP 时，使用 `velalab device lab9 quickapp install <RPK>`、`quickapp list org.example.tally`、`quickapp launch org.example.tally`、`widget-tree`、`screenshot screen.png`、`logs --source quickapp -n 60`。各子命令均接在 `velalab device lab9` 后。官方 SDK 开发镜像另走 `official_emulator`，用 `name` 字段和 `inspect → tree → detach`。

## 日志按需展开

- `velalab build` 在标准输出中列出产物路径，警告见标准错误。需要完整编译输出时用 `velalab build --verbose`，按 Toolkit 给出的位置定位。缺少行号的固件消息不能直接对应源码行。
- 给页面或操作加稳定前缀。查 `device_logs` 时指定 `source:"quickapp"`、`contains:"tally.save"`、`lines:10`，只看 Console 可加 `tag:"quickapp"`。查异常栈先去掉筛选，保留 INFO。`details:true` 补充任务号等信息。
- `Unknown style` 先对照[通用样式](veladocs/components/general/style.md)和具体组件。选择器报 `Descendant Selector` 时直接把类挂到目标组件。`computeByClassList` 本身不足以判定哪一行出错。

## 根据症状定位

| 现象 | 首先检查 |
|---|---|
| `missing feature` | 构建器会列出需声明的模块。特例是[官方 router 文档](veladocs/features/basic/router.md)标为无需声明，但 VelaLab 受管 Toolkit 2.0.5 实编两页示例要求 `{"name":"system.router"}`。按实际构建补齐，保留已有声明 |
| 找不到页面或参数丢失 | 比较目录、文件名大小写、component、path、传入字段和接收范围。检查是否重用页面 |
| RPK 安装了却仍是旧内容 | 核对 `build` 本次路径、包名、版本、安装回执和进程。调试同版本时别只比版本码 |
| 启动后返回表盘 | 查看进程是否退出。先读含堆栈的快应用日志，再按时间和任务号关联 system、navigation。进程消失且无 JS 异常时查内存与设备故障 |
| 页面白屏但进程还在 | 比较控件树和截图，检查模板根、样式尺寸、组件导入、未支持 API、资源 URI、异步入口。位图或自绘文字不一定在树中 |
| 某一机型表现不同 | 记录 API Level、设备、固件、模拟器类型和实际屏幕。查看功能可用性及日志，不将另一机型结果外推 |
