# 用 AI 开发 Vela 工程

选择一个目标 Skill，涉及构建环境、模拟器或调试时加上通用的 `velalab`。每个目录均可单独复制，示例和参考资料使用目录内的相对路径。使用已安装的 VelaLab 开发作品，不需要下载 VelaLab 源码或个人素材库。

| 任务 | Skill 入口 | 可直接开始的例子 |
|---|---|---|
| Vela JS 快应用 | [velalab-quickapp](velalab-quickapp/SKILL.md) | [双页面计数器](velalab-quickapp/references/tally.md)演示持久化、路由和屏幕适配 |
| 表盘 | [velalab-watchface](velalab-watchface/SKILL.md) | [晨线](velalab-watchface/references/dial.md)单文件定义时钟、矢量画面、进度与息屏 |
| Canopus 原生模块 | [velalab-canopus](velalab-canopus/SKILL.md) | [计分器](velalab-canopus/references/score.md)对照两种语言改模板、响应事件和更新页面 |
| 工程与设备 | [velalab](velalab/SKILL.md) | [MCP 工具速查](velalab/references/tools.md)、[原厂设备](velalab/references/devices.md)、[官方镜像](velalab/references/official.md) |

## 接入

[下载 VelaLab 0.4.0 的四个 Skills](https://github.com/cciccicu/VelaLab/releases/download/v0.4.0/VelaLab-0.4.0-Skills.zip) 并解压，也可以直接使用本目录中的源码。

Codex 用户把所需的 `velalab*` 目录复制到 `$CODEX_HOME/skills/`，未自定义时在 `~/.codex/skills/` 下。保留目录内的 `SKILL.md`、`references/` 和 `agents/`。重新加载 Skills 或开启新会话核对可用列表。

其他支持工具调用的模型也能使用这些文件。让宿主把各 `SKILL.md` 头部的 name 和 description 用作目录，选中后读取正文，需要时按相对路径读取专题。若客户端没有文件读取能力，直接附上相关正文和示例。给开发模型提供工程读写、终端命令和[模拟器 MCP](../docs/EMULATOR-MCP.md)。Skill 本身不注册 MCP，也不提供工具链或设备。CLI 与 MCP 需要看到同一份产物和实例。

示例任务可直接写成下列形式，按当前工作区替换路径、实例和目标。

> 使用 $velalab-quickapp 和 $velalab，在当前目录做一个分组清单。能新增预设条目、标记完成、退出后恢复。构建后在 lab9 验证一项交互，交代实际看到的结果。

> 使用 $velalab-watchface 设计同一款表盘，适配 xmb10 与 xmb9p。主屏显示时钟、电量和秒值，息屏保留时分。只构建，不安装。

> 使用 $velalab-canopus 为现有模块加入清零操作。沿用工程目标和语言，确认版本与描述符一致，输出构建结果。

## 容易混淆的语法

| 问题 | 快应用 | VWF 表盘 | Canopus |
|---|---|---|---|
| 动态状态 | `{{count}}` 绑定 JS 数据 | `{minute:D2}` 绑定固件源 | 模块状态在事件回调中更新，提交新控件树 |
| 响应点击 | `@click="add"` | `action="timer"` 或 Lua 事件 | `on_event` 按事件类型和 ID 分发 |
| 多屏 | 设计 px、dp、`shape:circle` | 目标像素、编译期 `shape:round` | SDK 的完整固件 target，运行上下文提供服务 |
| 持久身份 | 包名 | 保留前导零的十进制 ID | 模块 ID 与版本码 |
| 产物 | `.rpk` | `.face` 等 | `.canopus` |

开发者可以按需继续查阅[命令行](../docs/CLI.md)、[完整 VWF 语法](../docs/WATCHFACE-SOURCE.md)、[Canopus 工程](../docs/CANOPUS.md)和[部署](../docs/CANOPUS-DEVELOPMENT.md)。Skill 中的语法示例与具体设备支持分开判断。
