---
name: velalab-canopus
description: 用 VelaLab 创建或编译 Canopus C、Rust 原生模块，为固件匹配目标并验证模块安装、启用和激活。
---

# Canopus 工作流

按任务选择以下步骤。使用 `velalab` 子命令或对应 MCP 工具。仅编译时可直接使用用户给出的完整固件目标。

## 使用 MCP

- 检查 SDK 用 `toolchain_check`，新建用 `project_init`，类型为 `canopus`。将 `canopus_info.target_id` 和 `project_targets` 的 `targets[].id` 对齐，目标不符时先解决固件或 SDK 差异。
- 用 `project_build` 构建，多个可选目标时传完整的 `target`。对现成包用 `artifact_inspect` 核对目标。用 `device_install` 安装，查看每台的 `accepted`、`confirmed` 和 `reboot_required`。
- 查询状态用 `canopus_list`。需要启用或激活时分别调用 `canopus_manage`，将 `action` 设为 `enable` 或 `activate`。收到待重启回执时先核对状态，避免重复发送操作。

## 确定工程与目标

- 从已有工程开始时，用 `inspect <目录>` 找到 `Canopus.toml` 或明确指定的 `Canopus.*.toml`。同一目录里的多个清单可能选用不同源码。用 `toolchain check --project <入口>` 确认 SDK 和原生工具。
- 新建工程时可先用 `toolchain check canopus --language c`，Rust 选 `rust`。仅在任务包含安装且需要时用 `toolchain install canopus --language <语言>`。在目标目录用 `init canopus --id <模块ID> --template <模板>` 初始化工程。
- 用 `targets canopus --project <入口>` 查可编译的完整 `target_id`。要部署时用 `device <实例> canopus info` 读取 Supervisor 的实际目标，精确匹配机型和固件版本。不要用小米代号或 AstroBox 表盘 ID 替换。无法读取时，先检查实例连接与 Manager、Supervisor 运行状态。

## 构建和验证

1. 用 `build <入口> --target <完整目标> --output <输出目录>`。检查和构建使用同一个 SDK 路径及版本。用 `inspect <产物> --target <完整目标>` 核对模块 ID、版本与目标。现成包可直接检查。
2. 需要安装时执行 `device <实例> install <产物>`，用 `device <实例> canopus list` 读回模块及版本。已接收但读回失败时先查询现状，避免重复安装。
3. 需要运行时按状态执行 `device <实例> canopus enable <模块ID>` 和 `device <实例> canopus activate <模块ID>`，再查 `active` 与错误信息。若回执要求重启，报告待生效状态，按用户授权处理重启。界面模块还要在 Manager 中打开并核对画面。
