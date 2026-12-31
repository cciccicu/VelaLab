# 工程、构建和资源

## 从请求定位入口

| 用户给出的内容 | 源码 | 构建时选择 | 设备验证 |
|---|---|---|---|
| 快应用 | `src/manifest.json`、`app.ux`、`.ux` | 默认调试，发布加 `--release` | RPK 内的包名和版本 |
| 表盘 | `.vwf`、`.fprj`、`manifest.xml` 或 `wfDef.json` | 资源目标如 `xmb10`，独立作品各有 ID | 完整表盘 ID、当前选择和截图 |
| Canopus | `Canopus.toml` 或显式变体 | 完整固件目标如 `xiaomi-band-10-3.1.33` | 模块 ID、版本码、Supervisor 实际状态 |

已有官方目录可直接识别，无需迁移。`velalab init quickapp --id org.example.tally`、`velalab init watchface --target xmb10`、`velalab init canopus --template c-ui --id lab_taps --target xiaomi-band-10-3.1.33` 都在当前目录创建，三者分别在独立空目录使用。已有工程先读取配置，不运行初始化。

1. 需要确认入口时，在工程根目录执行 `velalab inspect .`，也可传具体工程目录、入口文件或已有产物。指定目录时，只列出当前工程的类型和入口，不递归查找子工程。多个入口时明确指定文件。
2. 需要列出受管工具时用 `velalab toolchain list`。未创建工程时指定类型，如 `velalab toolchain check quickapp`。`velalab toolchain check --project .` 查该工程实际依赖。缺少时再安装相应工具，`velalab toolchain install quickapp` 或 `velalab toolchain install canopus --language rust`。表盘默认使用内置编译器。`targets` 可查表盘或 Canopus 的构建目标。
3. `velalab build` 成功后会列出产物路径。自定义构建可能改变输出目录，安装时使用本次输出的路径。
4. 构建无需连接设备。多目标表盘分目录写入，Canopus 可用 `--target id1,id2` 构建多目标包。`velalab inspect 文件.canopus --target 完整目标` 核对包内目标。快应用不使用表盘目标参数。

脚本需要自动选择产物时，用 `velalab build --json`，按数组元素的 `kind` 和 `target` 选择对应的 `path`。在 PowerShell 中先检查 `$LASTEXITCODE`，构建失败时查看标准错误并停止部署。

## 安装、启动与观察

以下示例假设有已启动且已配对的 `lab10`，使用服务端绝对路径。按实际资源选择一组。

### 快应用

```jsonl
{"name":"device_quickapp","arguments":{"instance":"lab10","action":"install","path":"C:/work/tally/dist/org.example.tally.debug.1.0.rpk"}}
{"name":"device_quickapp","arguments":{"instance":"lab10","action":"list","package":"org.example.tally"}}
{"name":"device_quickapp","arguments":{"instance":"lab10","action":"launch","package":"org.example.tally"}}
```

安装结果的 `package/version` 来自 RPK，实际登记看 `observed`。`list` 的 `registered/registered_version`、`program_present/program_version`、`running/pid` 分别代表登记、文件、任务。`launch` 可另传 `page`。`queued:true` 后还需观察页面。已运行的旧任务按需要 `stop` 或 `restart`，它们依赖调试服务，重启应用还需内置伴侣。任务有问题时查 `completed` 和当前任务，避免把设备重启当作应用重启。

导出、导入或清空数据前先正常退出。`export_data/import_data` 传 ZIP 绝对路径 `archive`。`clear_data` 和卸载会改变用户数据，不能用来代替排查。

### 表盘

```jsonl
{"name":"device_watchface","arguments":{"instance":"lab10","action":"install","path":"C:/work/dial/dist/xmb10/Dawn.face","if_changed":true}}
{"name":"device_watchface","arguments":{"instance":"lab10","action":"list"}}
```

`watchface.current:true` 已选中。为 false 且要展示，才指定 `action:"select"` 和完整字符串 `id`。未知时核对列表和画面。CLI 对应 `watchface set`。快应用和表盘的 `if_changed:true` 按实际文件做在线对比，`status:"skipped"` 表示本次没有重装。

### Canopus

```jsonl
{"name":"device_canopus","arguments":{"instance":"lab10","action":"development","request":{"action":"resolve"}}}
{"name":"device_canopus","arguments":{"instance":"lab10","action":"status"}}
```

以 `supervisor.target_id` 校准编译目标。模块安装、启用、激活是单独的动作。部署自编模块时，先确定开发版 Manager 与本次会话来源。新模块的组合开发流程有副作用，读 `$velalab-canopus` 的部署章节后再选。`development` 失败时看保留的阶段报告。

## 回执判读

| 现象 | 下一步 |
|---|---|
| `status:"confirmed"` | 对应目标状态已回读。继续核对这一动作以外的运行表现 |
| `status:"accepted"` | 对端已接受，检查登记或模块状态 |
| `error:"readback_failed"` 且 `accepted:true` | 先独立查询。不要重复发送已接受的请求 |
| `isError:true` | 读 `structuredContent.error/message/field` 和部分回执。`invalid_argument` 核对当前 schema，`unsupported` 查设备能力 |
| `issues` 非空、字段为 null | 说明哪些部分未知。空数组才代表已查到的空列表 |
| `reboot_required:true` | 记录需要重启的原因，按用户的设备操作范围处理，之后重新确认会话与服务 |
