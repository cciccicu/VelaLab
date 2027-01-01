# 在原厂固件上开发 Canopus 模块

开发版 Manager 是随 VelaLab 核心分发的表盘。支持的模拟器在首次自动初始化时安装它，保留原来的表盘。运行模块时才会切换到 Manager 并启动设备端的 Supervisor。

Windows 上开发 C 模块无需 WSL、Cargo 或上游 Canopus CLI。编译模块仍需 [Canopus SDK 和对应语言的工具链](CANOPUS.md#从示例开始)。

## 首次运行一个新模块

以小米手环 10 的 3.1.33 固件为例。已有对应的开发实例时可跳过创建，换成你的实例标识。

```sh
velalab emulator create o66@3.1.33 lab10 --debug-service enabled --setup zh_CN
velalab device lab10 start
mkdir taps
cd taps
velalab init canopus --template c-ui --id lab_taps --target xiaomi-band-10-3.1.33
velalab device lab10 canopus dev develop . --prepare-tools
velalab device lab10 canopus dev open lab_taps
```

`--prepare-tools` 只安装工程缺少的 SDK 和编译工具。工具齐备后可以省略。旧实例缺少 Manager 时，`develop` 会从本机安装目录补装。如果已装社区版，请使用独立的开发实例。两个渠道不会自动互换。

`develop` 会启动 Supervisor，确认固件目标后构建、传输、启用并激活模块。用 `open` 进入计分器，点「点击」后计数应从 0 变成 1。无界面模块跳过 `open`。

## 核对环境

| 想确认的内容 | 命令 |
| --- | --- |
| 机型、固件和模块目标 | `velalab device lab10 canopus dev resolve` |
| 关机时准备工程工具并检查内置 Manager | `velalab device lab10 canopus dev prepare-project . --prepare-tools` |
| 设备上的 Manager 是否与随包版本一致 | `velalab device lab10 canopus dev check-manager developer` |
| 表盘和调试服务是否可用 | `velalab device lab10 canopus dev check-services` |
| Supervisor 和模块的运行状态 | `velalab device lab10 canopus status` |

预装后，Supervisor 可以尚未运行。这时 `status` 的 `supervisor` 或 `modules` 可以是 `null`。首次部署直接执行 `develop` 即可。缺少内置表盘时，请检查安装目录的 `libexec/canopus`，重新安装配套的核心程序。

## 重启和更新

关机后已安装的表盘和模块会保留。再次开机后，执行 `velalab device lab10 canopus dev resume developer`，再用 `canopus status` 确认模块版本和激活结果。

`develop` 只接受新模块 ID。更新时先调整版本码，执行 `velalab device lab10 canopus dev build .`，再将产物路径传给 `velalab device lab10 canopus dev deploy 文件.canopus`。读回状态后按需执行 `canopus enable lab_taps` 和 `canopus activate lab_taps`。出现待更新或重启提示时，先按设备提示处理。

## 社区版 Manager

[社区版](CANOPUS-PUBLIC.md) 用于验证公开版功能。请单独创建关闭自动初始化的实例并手动配对。用 `canopus dev fetch` 下载社区表盘，`canopus dev install-community` 安装，`canopus dev resume community` 启动。

## 开发版与公开版的固件支持

当前随包提供手环 9 Pro、10、10 Pro、11 和 REDMI Watch 6 的 11 个固件目标。普通版和对应的 NFC 版共用同一目标。REDMI Watch 6 支持 3.100.031，仅提供开发版。手环 11 的 4.100.139 缺少开发版所需的通信支持，不预装 Manager。

下表是此前的 Linux x86_64 原厂固件模拟器验证记录，使用 SDK `0.2.1+cc4eb43`。开发版列出已激活的本地模块。公开 Manager 2.1.1 仅核对环境和服务。破折号表示未单独验证该组合。

| 系列 | 固件 | 普通版开发实测 | NFC 开发实测 | 公开 2.1.1 实测 |
|---|---|---|---|---|
| 手环 9 Pro | 3.1.190 | Hydration、Meter | — | CPC2 成功 |
| 手环 10 | 3.1.28 | Hydration、Meter | Hydration、Meter | 普通版及 NFC 版 CPC2 成功 |
| 手环 10 | 3.1.33 | Hydration | Hydration、Meter | 普通版及 NFC 版 CPC2 成功 |
| 手环 10 Pro | 3.101.036 | Counter、Meter，外置资源受限 | — | CPC2 成功 |
| 手环 10 Pro | 3.101.043 | Hydration、Meter | — | CPC2 成功 |
| 手环 11 | 4.100.139 | 管理器有界面，CPC2 超时 | 管理器有界面，CPC2 超时 | 普通版及 NFC 版安装完成，CPC2 超时 |
| 手环 11 | 4.100.155 | Hydration、Meter | 超时后另行冷启动，Hydration、Meter | 普通版及 NFC 版 CPC2 成功 |
| 手环 11 | 4.100.179 | Hydration、Meter | Hydration、Meter | 普通版及 NFC 版 CPC2 成功，另测普通版无 Guest Tools |
| 手环 11 | 4.100.188 | Hydration、Meter | 固件自行复位后重新请求，Hydration、Meter | 普通版及 NFC 版 CPC2 成功 |
| 手环 11 | 4.100.211 | Hydration、Meter | Hydration、Meter | 普通版及 NFC 版 CPC2 成功 |
| 手环 11 | 4.100.230 | 升级旧启动卷，Hydration、Meter | 新建实例，Hydration、Meter | 普通版及 NFC 版 CPC2 成功 |
