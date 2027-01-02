[VelaLab](README.md) / 参与开发

# 参与 VelaLab 开发

如果某款手环启动不了、一张表盘显示错了，或者文档中的命令没跑通，欢迎[提交问题](https://github.com/cciccicu/VelaLab/issues)。能在本机复现的话，下面几项能帮助其他人找到原因。

- 你做了什么，期待看到什么，实际看到了什么。尽量贴能复现的最短命令或操作步骤。
- 操作系统和 `velalab --version`。自己编译的版本请附提交号。
- 涉及设备时写明型号、固件版本和使用的模拟器。例如「小米手环 10，`o66@3.1.33`，原厂固件」。使用官方 SDK 镜像时写出镜像日期和运行程序版本。
- 构建失败时贴第一条相关错误。显示不对时附设备截图。调试日志请截取相关片段，隐去私人信息。

## 从源码开始

先按[构建说明](docs/BUILD.md)准备工作区。首次构建会获取固定版本的 AstroBox 模块。只想修改构建工具时，可以先在仓库根目录运行下面其中一条命令，准备 Rust 工作区所需的依赖。

```powershell
# Windows，PowerShell 7
.\scripts\build.ps1 -PrepareOnly
```

```sh
# Linux 和 macOS
bash scripts/build-unix.sh --modules-only
```

随后可以单独检查正在改的包，例如 `cargo check --locked -p velalab-watchface`。要运行设备还需要[构建 QEMU](docs/BUILD.md#windows-qemu)。开发时可将 `VELALAB_HOME` 设成一个独立目录的**绝对路径**，把测试设备和日常使用的实例分开。

## 从哪里读代码

| 想改什么 | 入口 |
| --- | --- |
| 命令行和 MCP | [apps/cli](apps/cli/) · [apps/emulator-mcp](apps/emulator-mcp/) |
| 图形界面和编辑器 | [apps/desktop](apps/desktop/) · [apps/vscode](apps/vscode/) |
| Python 接口 | [sdk/python](sdk/python/) 中的 Python 包、类型声明、Rust 绑定和示例 |
| 项目识别、工具链和构建 | [crates/project](crates/project/) · [crates/toolchain](crates/toolchain/) · [crates/paths](crates/paths/) |
| 三类工程的编译器 | [快应用](compilers/quickapp/) · [表盘](compilers/watchface/) · [Canopus](compilers/canopus/) |
| 图片、表盘格式和离线产物 | [crates/images](crates/images/) · [crates/watchface-format](crates/watchface-format/) · [crates/artifacts](crates/artifacts/) |
| 原厂固件模拟器 | [emulator](emulator/) · [设备端调试工具](emulator/guest/) · [虚拟蓝牙伴侣](emulator/companion/) |
| 官方 SDK 镜像 | [Rust 接口](crates/official/) · [Node.js 控制模块](emulator/official/) |
| 上游源码与维护补丁 | [third_party](third_party/) · [qemu-miwear 的 velalab 分支](https://github.com/cciccicu/qemu-miwear/tree/velalab) |

例如，修改「安装快应用」的命令参数，先看 CLI。若同一实例在命令行、图形界面和 Python 下都无法确认安装，先看模拟器库和虚拟伴侣。芯片及外设模型由独立的 QEMU 仓库维护。

## 示例和测试工程

[examples](examples/README.md) 下的工程可以直接拿来学习和改写。依赖固定包名、按钮文字或文件结构的联调材料单独放在 [tests/fixtures](tests/fixtures/)，例如 [PulsePad 和配套的 Trail 表盘](tests/fixtures/quickapp/pulsepad/README.md)。模拟器专项程序在 [emulator/examples](emulator/examples/) 中，编译器的对照材料见 [compilers/watchface/fixtures](compilers/watchface/fixtures/)。

## 提交改动

- **分支约定**：`main` 分支跟踪最新稳定发布版本，已开启保护；日常开发与拉取请求请一律以 `dev` 分支为目标。
- **跨仓与依赖联动**：
  - 涉及 QEMU 芯片或外设模型时，请先向 [qemu-miwear](https://github.com/cciccicu/qemu-miwear/tree/velalab) 的 `velalab` 分支提 PR，合入后再更新本仓库的 [third_party/qemu/source.sh](third_party/qemu/source.sh)。
  - 修改 [third_party/astrobox](third_party/astrobox/) 补丁时，请确认在干净的上游源码上执行 `-PrepareOnly` / `--modules-only` 可无冲突应用。
  - 修改设备端 [emulator/guest](emulator/guest/) 时，请在 PR 中注明需要重编 `velalab-guest.elf`。

尽量让一次改动解决一个明确的问题。在拉取请求里写清用户看到的变化、验证方法和结果。改命令或参数时，顺手更新[命令行参考](docs/CLI.md)、[MCP 示例](docs/EMULATOR-MCP.md)或相应的 [Skill](skills/)。

验证到哪一步就写到哪一步。比如「生成了 .face 文件」「手环 10 模拟器上显示正确」和「在实体手环上运行过」分别说明了不同的事情。设备兼容性记录尤其需要注明固件版本。

更多背景见[设计原则](docs/DESIGN.md)、[项目计划](docs/PLAN.md)和[上游来源](third_party/README.md)。
