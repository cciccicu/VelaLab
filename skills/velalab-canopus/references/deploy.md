# 从 .canopus 到可见效果

## 先查现场

```sh
velalab device lab10 canopus dev resolve
velalab device lab10 canopus dev probe
velalab device lab10 canopus status
```

`resolve` 查已建实例的产品、地区、原厂 AP 与目标映射，不下载或开机。后两条需要运行中的服务。`status` 分开看 `environment`、`supervisor`、`modules`。设备上有 Manager 表盘、出现设备节点、Supervisor 已响应、模块已激活分别是不同状态。`modules:null` 表示未读到列表，不能当成空列表。

**先确定渠道。** 开发版 Manager 随核心分发，支持的实例会在首次自动初始化时预装。首次部署前 Supervisor 可以尚未启动，无需先跑 `probe` 或下载社区版。已有社区版的设备不要自动换渠道。仅构建模块用普通 `velalab build`，无需安装 Manager。

## 新模块首次运行

在已配对、启用 Guest Tools 的原厂开发实例上，且任务明确包括部署时，可用如下流程。路径换成当前模块。`--prepare-tools` 表示允许准备缺少的工具，已有工具可不加。

```sh
velalab device lab10 canopus dev develop . --prepare-tools
velalab device lab10 canopus status
velalab device lab10 canopus dev open lab_taps
```

- `develop` 针对新 ID。会检查固件、调试服务和 Manager 来源，对未预装的实例从本地补装开发版 Manager，选择并启动它，按当前目标构建，传输、启用和激活。它可能改变当前表盘，不用于只想检查环境、只编译或覆盖旧模块。
- 关机时准备工程工具并检查内置 Manager 用 `canopus dev prepare-project . --prepare-tools`。只按当前运行目标编译用 `canopus dev build .`。单独检查应用、表盘和客户机服务用 `canopus dev check-services`。
- `open` 只适用于已由对应流程启动的开发版，要求开发表盘仍选中，模块已激活且无待更新。无 UI 的模块跳过。打开后用截图或控件树核对界面及交互。
- 冷启动后，已安装的开发版按需执行 `canopus dev resume developer`，再读状态。开发版来源绑定本次开机记录。用户从设备上手动启用了一个同目标 Supervisor 时，只有目标相同仍不足以证明是本次开发流程的服务。

## 已有模块和更新

已存在的模块先确认用户要更新，核对版本码、模块状态及 `update_pending`。正常构建后在匹配的开发会话中执行 `velalab device lab10 canopus dev deploy 文件.canopus`。该步骤只请求传输。普通 `canopus install 文件.canopus` 是独立的通用安装入口，不负责准备 Manager。

按状态决定是否执行 `velalab device lab10 canopus enable lab_taps` 和 `velalab device lab10 canopus activate lab_taps`。每次有待生效版本或要求重启时先报告，别连续发出无效激活。`switch-generation` 可能切到先前取消的版本，不能直接解释为回滚。卸载、取消待更新、换代都应是明确的操作目标。

## MCP 对应关系

`device_canopus` 管理一个实例。开发流程用外层 `action:"development"` 和内层 `request.action`。下面依次给出可选调用，按当前阶段挑选。

```jsonl
{"name":"device_canopus","arguments":{"instance":"lab10","action":"development","request":{"action":"resolve"}}}
{"name":"device_canopus","arguments":{"instance":"lab10","action":"status"}}
{"name":"device_canopus","arguments":{"instance":"lab10","action":"development","request":{"action":"develop","path":"C:/work/taps"}}}
{"name":"device_canopus","arguments":{"instance":"lab10","action":"development","request":{"action":"open","module":"lab_taps"}}}
```

普通管理动作 `enable / disable / activate / cancel_pending / switch_generation / uninstall` 在外层传 `id`，开发版 `open` 在内层传 `module`。`install` 传包的绝对 `path`。使用当前工具 schema 确认参数。

## 出错后从哪继续

| 最后结果 | 下一步 |
|---|---|
| `guest_disabled`、连接或列表超时 | 查实例配置和 `check-services` 的各项结果。蓝牙已连接不等于应用和表盘服务可用 |
| 目标找不到或不一致 | 核对原厂完整固件、地区和所选 SDK。不要借用同屏幕或同系列目标 |
| 开发版来源、开机代次不匹配 | 保留报告，核对当前 Manager、会话和启动记录，不能把已有服务标成刚由本机启动 |
| `Disallowed` | 查看具体是模块、资源还是激活阶段。手环 10 Pro 的 3.101.036 曾有外部资源被拒绝的记录，不能推广到所有版本 |
| `readback_failed`、`accepted` 或等待超时 | 先读 `status`。核对是否已有目标版本，避免重复安装 |
| `completed:false` | MCP 报错仍保留 `development` 阶段报告。只处理未完成的环节 |

最终以目标版本已启用、状态 active、无待更新和激活错误为依据。另报 UI 或业务功能的实测证据。
