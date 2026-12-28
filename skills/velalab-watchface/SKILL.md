---
name: velalab-watchface
description: 用 VelaLab 为小米手环或手表选择表盘目标，构建和检查 .face 文件，验证安装、切换与动态显示。
---

# 表盘工作流

以下操作可通过 `velalab` 子命令或已接入的 MCP 完成。已有表盘文件时从检查产物开始。仅做构建或解包时无需设备。

## 使用 MCP

- 从 `emulator_list` 取实例的 `watchface_target`，给 `project_targets` 传 `project`，核对资源目标是否匹配工程的画布和机型声明。新建时用 `project_init`，类型为 `watchface`，明确传入目标。
- 用 `project_build` 构建，已有项目配置时只传 `project`。用 `artifact_inspect` 核对 ID，需要检查资源和控件时加 `watchface_details:true`。解包用 `watchface_unpack`。
- 用 `device_install` 安装，读 `watchface_list` 的 `current`，按需 `watchface_set`。验证跨日或分钟切换时可用 `device_set_time` 指定本地时间，再取 `device_screenshot`。重启会恢复电脑时间。

## 选对资源目标

- 用 `inspect <目录>` 确认主工程。主表盘的 `AOD/` 属于息屏页面，别将它当成第二个主表盘。
- 给指定实例构建时，用 `emulator list` 找到其小米代号，在 `emulator presets` 和 `targets watchface` 中核对设备和资源目标。例如手环 10 的 `o66` 对应表盘资源目标 `xmb10`。尺寸相同也要核对目标和工程声明。
- XML 和 GMF 工程使用 Rust 并指定资源目标。`.fprj` 可以按工程的 DeviceType 编译。用户明确选择 EasyFace 时，在 Windows 加 `--compiler easyface --path <Compiler.exe>`。编译失败时保留原编译器的诊断。

## 构建和验证

1. 保留用户指定的表盘 ID 及前导零。更新已有表盘时核对原 ID 和版本，新增时避免占用另一表盘的 ID。
2. 用 `build <入口> --target <资源ID> --id <表盘ID> --output <输出目录>`。已用 `init watchface` 写入项目的目标和 ID 可省略。用 `inspect <产物>` 核对实际 ID 和版本。
3. 用户要求运行时，在指定实例上执行 `device <实例> install <产物>`，用 `device <实例> watchface list` 读回。若尚未选中且需要展示，执行 `device <实例> watchface set <表盘ID>`。设备未返回版本时，只能确认 ID。
4. 用 `device <实例> screenshot` 确认实际画面。验证动画或时钟时跨一次预期刷新周期取帧，验证点击时检查操作前后的变化。分别说明编译、安装、选中和显示结果。
