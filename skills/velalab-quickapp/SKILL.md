---
name: velalab-quickapp
description: 用 VelaLab 构建小米 Vela 快应用 RPK，在指定模拟器上安装、启动或排查页面和交互问题。
---

# 快应用工作流

按用户要求从源码、现成 RPK 或已安装的应用开始。下文列出 `velalab` 的子命令，已接入 MCP 时也可直接调用对应工具。仅构建时无需启动实例。

## 使用 MCP

- 已知工程时，直接把路径传给 `project_build.project`。定位工程用 `project_find`，缺少环境时先查 `toolchain_check` 的 `missing`。新工程用 `project_init`，类型为 `quickapp`。
- 将返回的产物路径传给 `device_install`，单台也用 `instances` 数组。核对各台 `confirmed`，从 `artifact.package` 取得包名传给 `quickapp_launch`。已有应用可从 `quickapp_list` 直接开始。
- 找控件优先用 `device_widget_tree` 的 `text` 筛选。启动或切页后可带 `timeout_ms` 等到目标文字出现。已知的连续点按可合并为一次 `device_input`。需要判断页面状态时先取 `device_screenshot`。输入中断时按 `sent` 判断已执行到哪一步。

## 从源码生成 RPK

1. 用 `inspect <目录>` 找到快应用入口。工作区里有多个应用时，按正在编辑的文件确定入口，核对与 `app.ux` 同目录的 `manifest.json` 和包名。
2. 用 `toolchain check --project <入口>` 检查项目声明、Node、Toolkit 和 JSC。仅当任务包含环境安装且确有缺项时才用 `toolchain install --project <入口>`。检查失败时保留具体依赖名称和错误。
3. 用 `build <入口> --output <输出目录>`。发布构建加 `--release`，沿用项目脚本和签名配置。用 `inspect <产物>` 核对包名、版本和字节码，避免误取旧 RPK。

## 验证指定页面

- 用 `emulator list` 确认实例名，按需 `device <实例> start`。首次配对按设备画面确认。用 `device <实例> install <RPK>` 安装，`device <实例> quickapp list` 核对实际版本，`device <实例> quickapp launch <包名>` 启动。
- 后续设备操作统一加 `device <实例>` 前缀。页面调试优先用 `widget-tree` 找控件和坐标，用 `screenshot` 核对位图或遮挡。熄屏时先 `wake`。执行 `tap` 或 `swipe` 后重新读取页面，按用户关心的状态变化判断效果。无需向应用插入调试脚本。
- 页面无响应时先留存 `status`、`logs` 和可用画面。区分启动请求成功、页面出现和交互通过，报告最后确认的步骤。
