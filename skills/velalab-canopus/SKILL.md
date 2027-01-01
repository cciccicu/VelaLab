---
name: velalab-canopus
description: 用 C 或 Rust 开发小米 Vela 设备上的 Canopus 原生模块。适用于编写模块界面、适配固件版本、构建 .canopus 安装包，以及排查模块无法加载或激活的问题。
---

# Canopus 原生模块开发

Canopus 模块运行在设备固件中。带界面的模块可以在 Canopus 管理器（Manager）中提供入口，设备上的 Supervisor 服务负责加载和激活模块。编译只需要本机工具链，部署时才需要连接设备。

## 选择目标固件

创建设备前用 `velalab emulator presets` 查看 Canopus 列。用 MCP 时查 `emulator_models`，从所选板型的 `canopus.versions` 中选固件。只有 `canopus.default_supported` 为真时才可直接选默认固件。小米手环 10 的 3.1.33 对应目标 ID `xiaomi-band-10-3.1.33`。

下例查询实例 `lab10` 对应的目标，设备关机时也可使用。

```sh
velalab device lab10 canopus dev resolve
```

首次部署前 Supervisor 可能尚未启动，部署后再用 `velalab device lab10 canopus status` 核对 Supervisor 报告的固件目标。

## 创建工程

初始化需要对应语言的 SDK。先用 `velalab toolchain check canopus --language c` 检查 C 环境，缺少 SDK 时运行 `velalab toolchain install canopus --language c`。

例如，要用 C 编写一个带界面的计分器，可以在空目录运行以下命令。

```sh
velalab init canopus --template c-ui --id lab_taps --target xiaomi-band-10-3.1.33
```

带界面的模块选 `c-ui` 或 `rust-ui`，无界面模块选 `c` 或 `rust`。

## 模块结构与生命周期

已有工程从 `Canopus.toml` 开始阅读。`[module]` 定义模块 ID、版本和语言，`[build]` 指定源码，`[targets]` 列出支持的固件。更新模块时保留 `module.id`，递增 `version_code`，并核对源码中导出的模块描述符。

保留 SDK 模板提供的入口和导出方式。模块在 `prepare` 阶段检查所需服务，在 `activate` 阶段初始化状态并注册界面入口。停用时，在 `deactivate` 中移除入口和监听，在 `stop` 中释放剩余资源。

计分器在 `on_event` 回调里按 `event_id` 区分按钮，更新分数后调用 `render` 刷新界面。见 [C 与 Rust 计分器示例](references/score.md)。

## 构建模块

在工程根目录查询可用目标并构建安装包。

```sh
velalab targets canopus --project .
velalab build
```

对构建生成的文件执行 `velalab inspect 文件.canopus`，核对模块 ID、版本和固件目标。要检查各目标的包内产物，加 `--details`。构建其他变体时直接指定清单，如 `velalab build Canopus.pro.toml`。

`target` 模块为各固件分别编译。`portable` 模块可以在支持它的多个固件上共用一份程序，具体范围由 SDK 和设备能力决定。

## 安装与调试

开发版 Manager 随核心分发，支持的原厂固件模拟器会在首次自动初始化时预装。部署时才会切换表盘并启动 Supervisor，无需提前启动服务。已有社区版时换用独立开发实例。

首次部署新模块时，`velalab device lab10 canopus dev develop .` 会构建、安装、启用并激活模块。设备上已有相同 ID 时，请按[更新流程](references/deploy.md)操作。

在 `canopus status` 的模块列表中确认模块已激活，再用 `velalab device lab10 canopus dev open lab_taps` 打开计分器，点击查看分数变化。无界面模块可通过日志或业务数据验证。

## 参考文档

- [工程配置与工具链](references/project.md)涵盖多目标构建、混合语言工程、资源和国际化。
- [模块运行机制](references/runtime.md)介绍模块描述符、设备服务和界面生命周期。
- [部署与故障排查](references/deploy.md)介绍管理器版本、首次安装、更新和重启后的恢复。
