# 在 VelaLab 中开发 Canopus

VelaLab 在 Windows x64 和 Linux x86_64 上直接构建模块，用上游 Canopus 的清单、ELF 和打包库校验产物。构建不依赖设备、WSL2 或上游 CLI。只有部署才需要运行相应原厂固件的实例，以及与该固件匹配的 Manager 和 Supervisor。

## 从示例开始

从工作区根目录运行。下面的 PowerShell 示例选用 [Hydration](../examples/canopus/hydration/) 和手环 11。Linux 使用 `./bin/velalab`。环境准备、构建、安装都是独立操作。

```powershell
$v = (Resolve-Path .\bin\velalab.exe).Path
$app = '.\examples\canopus\hydration'
$sdk = '0.2.1+cc4eb43'
$target = 'xiaomi-band-11-4.100.179'
& $v toolchain check "canopus@$sdk" --project $app
```

检查结果会列出缺少的工具。首次缺少 SDK 或工具时显式执行安装，已就绪可跳过。已有 SDK 可用 `--tool-path` 或环境变量 `CANOPUS_ROOT` 指定含 `sdk/sdk.toml`、`sdk/c` 和 `targets` 的源码根目录。`--tool-path` 优先，两者都未指定时仅使用 VelaLab 受管版本。仅有解包后的源码且无提交标记时，可将 `$sdk` 设为 `0.2.1`。

```powershell
& $v toolchain install "canopus@$sdk" --project $app
& $v targets canopus --project $app --tool-version $sdk
& $v build $app --tool-version $sdk --target $target --output out
& $v inspect ".\out\lab_water-1.0.0-$target.canopus" --target $target
```

- [Meter](../examples/canopus/meter/) 展示 C 模块如何记录激活次数。[Hydration](../examples/canopus/hydration/) 包含 C 界面、翻译和按目标选择的资源。[Rally](../examples/canopus/rally/) 的主清单是 Rust 工程，显式选择 `Canopus.mixed.toml` 会加入 C 计分逻辑。
- `--target` 使用完整的固件 ID。工程在所选 SDK 中只有一个可用目标时可省略。用逗号分隔多个 ID 可构建一个多目标包。`inspect` 省略 `--target` 时检查包中全部目标。
- [Aeris 和图片资源](../compilers/canopus/src/images.rs) 的颜色、透明度及 LVGL 编码与固件有关。调整资源后，先检查产物，再用设备截图核对显示。

## 新建工程

先准备 SDK，再进入要写入工程文件的目录。以下示例在 `counter` 目录中初始化带界面的 Rust 模块。

```powershell
& $v toolchain check "canopus@$sdk" --language rust
& $v toolchain install "canopus@$sdk" --language rust
New-Item -ItemType Directory counter
Push-Location .\counter
& $v init canopus --id my_counter --template rust-ui --tool-version $sdk --target $target
& $v inspect
Pop-Location
```

模板有 `c`（默认）、`c-ui`、`rust` 和 `rust-ui`。初始化时省略目标会生成 portable 工程。`--language c` 或 `--language rust` 用于没有工程时的检查和安装。已有工程用 `--project` 指定目录或入口即可。

`Canopus.toml` 定义模块及其支持的目标。初始化时显式传入的 SDK 版本、路径和默认目标分别记入 `velalab.json` 的 `sdk`、`sdkPath` 和 `target`。相对路径从工程根目录解析。选择其他受支持的目标时用 `build --target` 覆盖默认值。

## 工具来源与离线构建

- 内置构建库为 0.2.1。可选快照为 `0.2.1+cc4eb43`（默认）、`0.2.1+e311190` 和 `0.2.1+b12b70d`。`toolchain list` 列出已安装的受管版本。工具找不到时，可在 `CC`、`LD`、`AR`、`CARGO`、`RUSTC` 中分别指定程序路径。
- 显式构建指定固件的目标模块时，只读取所选目标包。portable 模块需要完整的 SDK 地址范围来检查 ELF。受管 SDK 正在构建时无法移除。
- 受管工具默认安装到 Windows 的 `%LOCALAPPDATA%\velalab\canopus` 或 Linux 的 `$XDG_DATA_HOME/velalab/canopus`（通常为 `~/.local/share/velalab/canopus`）。用绝对路径 `VELALAB_CANOPUS_HOME` 可隔离安装位置。Windows 缺少 Rust 嵌入式标准库时可单独安装受管工具链。
- `VELALAB_CANOPUS_ARCHIVES` 指向离线归档目录，文件名、版本和校验值见[安装实现](../compilers/canopus/src/sdk/install.rs)和[快照清单](../compilers/canopus/src/sdk.rs)。缺少所需归档会直接报错。Cargo 依赖的离线解析另用 `CARGO_NET_OFFLINE=true` 控制。

## 在模拟器上验证

已启用 [Guest Tools](GUEST_TOOLS.md) 的实例可先运行 `device band11 canopus status`。该宿主命令通过普通文件接口核对已安装的 Manager 资源、`/data/canopus`、注册表长度、收件箱及 `/dev/canopus`。据此可区分只有安装资源、重启后仍保留模块文件和当前已有设备节点。节点存在仍需用 `canopus status` 确认 Supervisor 有响应。此查询不会安装或激活框架。`canopus status` 返回的最近错误码是 Supervisor 的历史记录，成功读到非零记录时命令仍然成功。Guest Tools 自身启动时不检查 Canopus。

1. 手环 11 示例使用 `& $v emulator create q66@4.100.179 band11` 创建实例。用 `& $v device band11 start` 开机并[确认配对](BUILD.md#首次连接)。参考[官方指引](https://abox.run/docs/usage/canopus/install)和[已验证的 Manager 2.1.1 资源清单](https://github.com/Searchstars/Canopus-Manager-AstroBox-Release/blob/b954cd0a169214af6dc80c9face59f656e07c22f/manifest_v2.json)选择与设备匹配的版本。
2. 用 `device band11 watchface install <表盘文件>` 安装对应的 Manager 表盘，核对当前表盘和截图。在设备上选择“安装 Canopus”，等待完成，再打开 Manager。表盘安装成功时，Supervisor 可能还没有运行。
3. 用 `device band11 canopus status` 核对 Supervisor 返回的编译目标。它应匹配 `xiaomi-band-11-4.100.179`。设备代号 `q66` 和表盘资源 ID `xmb11` 各有用途，均不能代替 Canopus 目标。

```powershell
& $v device band11 canopus status
& $v device band11 canopus install ".\out\lab_water-1.0.0-$target.canopus"
& $v device band11 canopus status
& $v device band11 canopus enable lab_water
& $v device band11 canopus activate lab_water
& $v device band11 canopus status
```

检查读回的版本和 `active`。在 Manager 中打开 `lab_water` 的界面再验证交互。停用和移除请求可能需要重启才能生效，按回执确认，不自动重启。完整参数见 [CLI 手册](CLI.md)，设备覆盖见[实测记录](RESULTS.md)。

使用 [模拟器 MCP](EMULATOR-MCP.md) 时，调用 `device_canopus`，用 `action="status"` 读取 `supervisor.target_id`，作为 `velalab build` 的 `--target`。构建后按需选择 `install`、`enable` 或 `activate`，再用 `status` 读回模块状态。卸载使用 `uninstall`。

## 手环 10 的实测结果

Windows x64 使用 [Hydration](../examples/canopus/hydration/) 和 Canopus 0.2.1，构建目标为 `xiaomi-band-10-3.1.33`。设备是 `o66`，固件为 3.1.33。安装与这个版本匹配的[公开 Manager 2.1.1](https://github.com/Searchstars/Canopus-Manager-AstroBox-Release/tree/b954cd0a169214af6dc80c9face59f656e07c22f) 中的 `ci-10-28+33.v131329.bin`，选中激活表盘，在设备上点“安装 Canopus”。待安装完成后，`canopus status` 读回同一目标、框架修订 1，安全模式关闭。

编译出的 `lab_water-1.0.0-xiaomi-band-10-3.1.33.canopus` 为 11776 字节。先安装，再依次执行 `enable` 和 `activate`，由 `canopus status` 确认 `active`。在 Manager 中打开模块界面，点“记录一杯”，控件树与[设备画面](screens/o66-hydration.png)都由 `0 / 8` 变为 `1 / 8`。

这台实例关机再开后，激活表盘还在，Manager 显示“未安装”，CPC2 请求超时。在表盘里再次点“安装 Canopus”，等环境启动后可读回原模块，仍是 `active`，无需重新传模块。遇到相同现象先看屏幕中的 Manager 状态，不要清理模块目录。
