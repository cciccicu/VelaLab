# 在 VelaLab 中开发 Canopus

VelaLab 在 Windows x64 和 Linux x86_64 上直接构建模块，用上游 Canopus 的清单、ELF 和打包库校验产物。构建不依赖设备、WSL2 或上游 CLI。只有部署才需要运行相应原厂固件的实例，以及与该固件匹配的 Manager 和 Supervisor。

## 从示例开始

初次编写模块时，可用[计分器示例](../skills/velalab-canopus/references/score.md)对照 C 和 Rust 模板。新模块的开发版 Manager 准备、部署和激活见[开发流程](CANOPUS-DEVELOPMENT.md#首次运行一个新模块)。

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
- [Counter](../examples/canopus/counter/) 是手环 10 Pro 的 C 界面示例。训练计数从 00 到 99，按“完成一组”加一，“重新计数”归零。界面文字编入每个固件的 ELF，不需要从安装包传输额外资源。写入模块私有文件 `sets` 的一个字节用于重新打开时还原计数。
- `--target` 使用完整的固件 ID。工程在所选 SDK 中只有一个可用目标时可省略。用逗号分隔多个 ID 可构建一个多目标包。`inspect` 省略 `--target` 时检查包中全部目标。
- [Aeris 和图片资源](../compilers/canopus/src/images.rs) 的颜色、透明度及 LVGL 编码与固件有关。调整资源后，先检查产物，再用设备截图核对显示。

### 同一工程构建多个固件版本

Hydration 清单覆盖手环 9 Pro 3.1.190、手环 10 3.1.28 和 3.1.33、手环 10 Pro 3.101.036 和 3.101.043，以及手环 11 的 4.100.139、4.100.155、4.100.179、4.100.188、4.100.211、4.100.230。以下命令把两个手环 11 固件的模块放入同一包，不修改工程默认目标。

```powershell
$pair = 'xiaomi-band-11-4.100.179,xiaomi-band-11-4.100.211'
& $v build $app --tool-version $sdk --target $pair --output out
```

用 `inspect` 查看构建回执中的产物路径。Hydration 是 `target` 模块，包内每个固件各有一份 ELF 和构建回执。手环 11 读取 `assets/band11/goal.txt`，手环 10 Pro 读取 `assets/pro/goal.txt`。把上面的工程改为 `examples/canopus/meter` 可检查 `portable` 模块，两目标共用 ELF，各自保留回执。工程可构建的范围与 Manager、Supervisor 在设备上的可用性须分别核实。

### 手环 10 Pro 的无外置资源示例

已在原厂 3.101.036 实例上验证，`cc4eb43` 开源开发版能正常响应，但传输 Hydration 的外置资源时返回 `Disallowed`。两个 Pro 版本都应使用 `target`。要从同一个工程为这两个固件构建无外置资源的模块，可执行以下命令。

```powershell
$pro = 'xiaomi-band-10-pro-3.101.036,xiaomi-band-10-pro-3.101.043'
& $v build .\examples\canopus\counter --tool-version $sdk --target $pro --output out
& $v build .\examples\canopus\meter\Canopus.pro.toml --tool-version $sdk --target $pro --output out
```

将实际产物路径交给 `inspect --details --json`，检查每个包里的两份 ELF、两份 CMI2 回执和每个目标的空资源列表。部署时只在支持本地模块的开发版上按下文的步骤安装、启用和激活。用 `lab_counter` 操作计数界面。无界面的 `lab_meter` 在每次激活时写入启动次数。

Meter 两份清单共用[同一份 C 源码](../examples/canopus/meter/src/meter.c)。选择工程目录仍按默认清单生成 `portable` 模块，手环 10 Pro 的加载器不支持它。显式指定 [Canopus.pro.toml](../examples/canopus/meter/Canopus.pro.toml) 才会为两个 Pro 固件按 `target` 构建。参阅[开发版验证](CANOPUS-DEVELOPMENT.md#手环-10-pro-的-3101036-和-3101043)。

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
- 自维护的构建逻辑编入 `velalab`。SDK 和外部工具安装到[用户数据目录](BUILD.md#程序与数据目录)的 `toolchains/canopus/` 下，按 `sdk/`、`llvm/`、`rust/` 分开。设置 `VELALAB_HOME` 可隔离整套开发环境。Windows 缺少 Rust 嵌入式标准库时可单独安装受管工具链。
- `VELALAB_CANOPUS_ARCHIVES` 指向离线归档目录，文件名、版本和校验值见[安装实现](../compilers/canopus/src/sdk/install.rs)和[快照清单](../compilers/canopus/src/sdk.rs)。缺少所需归档会直接报错。Cargo 依赖的离线解析另用 `CARGO_NET_OFFLINE=true` 控制。

## 在模拟器上验证

[工作区开发原型与跨固件验证](CANOPUS-DEVELOPMENT.md)记录了独立的公开版与开源开发版流程、模块来源限制、冷启动恢复和手环 10 的 R03 复测。测试本地模块请使用支持本地来源的开发版。

已启用 [Guest Tools](GUEST_TOOLS.md) 的实例可先运行 `device band11 canopus status`。该宿主命令通过普通文件接口核对已安装的 Manager 资源、`/data/canopus`、注册表长度、收件箱及 `/dev/canopus`。表盘资源清单同时检查市场表盘顶层及内置编译器生成的 `v<版本码>/` 目录，按文件名汇总并去重。旧版本目录也可能留在设备上，清单不能证明当前加载版本。据此可区分只有安装资源、重启后仍保留模块文件和当前已有设备节点。节点存在仍需用 `canopus status` 确认 Supervisor 有响应。此查询不会安装或激活框架。`canopus status` 返回的最近错误码是 Supervisor 的历史记录，成功读到非零记录时命令仍然成功。Guest Tools 自身启动时不检查 Canopus。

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

## 单独验证收件箱扫描

`SCAN` 是可能修改模块状态的 CPC2 请求。现有 `status`、模块列表、`locale_or_scan_summary` 和收件箱文件均不能证明扫描执行过。内部伴侣将扫描作为独立写操作，保留设备的拒绝、排队、完成或需重启回执。传输失败时不推断执行结果，也不自动重发。

Linux x86_64 使用手环 11 `q66@4.100.179` 的两个隔离实例，分别安装由开源代码构建的开发表盘。实例都经原厂配对，报告 `xiaomi-band-11-4.100.179`、框架修订 1，安全模式关闭。

| 开发版 Manager | 扫描前 | 伴侣读到的扫描结果 |
|---|---|---|
| [cc4eb43](https://github.com/AstralSightStudios/Canopus/tree/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2) | 已经安装和激活 Meter、Hydration，收件箱中有对应的两组 `.cmi` 与 `.ko` | `rejected`。该版本[已移除此命令并保留操作码](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/manager/protocol/canopus_protocol.h#L35) |
| [b12b70d](https://github.com/AstralSightStudios/Canopus/tree/b12b70d35b74f7bfabb447517aa77afbc4dd2746) | 空收件箱 | `completed`，随后模块列表为空 |
| b12b70d | 使用同修订 SDK，通过配对通道安装 Meter 版本 1，收件箱有一组 `.cmi` 与 `.ko` | `completed`，随后仍读到 Meter 版本 1、状态 `installed` |

旧版使用 Debian LLVM 19.1.7 与上游脚本支持的 `CANOPUS_SUP_OPT=-Oz`。默认优化下 Supervisor 为 136312 字节，超过上游 135168 字节限制。改用 `-Oz` 后为 122520 字节，通过上游校验。只在独立夹具中对照，未变更默认 SDK、伴侣依赖或公开版 Manager。

下列内部测试显式发送一次扫描，仅适用于已启动并配对的上述开发夹具 `canopus_scan`。测试不补写收件箱文件。先查看打印的 `scan` 回执，再核对完成后的 `observed` 列表。测试通过仅说明收到可识别的回执，不能据此宣布某版本支持扫描导入新模块。

```sh
cargo test --locked -p velalab-emulator --lib live_inbox_scan -- --ignored --nocapture
```

## 上游修订与兼容性

| 范围 | 固定或对照修订 | 观察 |
|---|---|---|
| [公开 Manager 清单](https://github.com/Searchstars/Canopus-Manager-AstroBox-Release/tree/b954cd0a169214af6dc80c9face59f656e07c22f) | `b954cd0` | 2.1.1，版本码 131329，ID `000000000000`，4 个表盘覆盖 11 个目标 |
| [开源 Manager 与 SDK](https://github.com/AstralSightStudios/Canopus/tree/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2) | `cc4eb43` | 14 个 SDK 目标，新增 REDMI Watch 6 3.100.031 |
| [较早 SDK](https://github.com/AstralSightStudios/Canopus/tree/e311190358104c6ae051d7ae0fe5ace09bfcbeed) | `e311190` | 13 个 SDK 目标，包含公开 Manager 的全部 11 组 |
| [较早 SDK](https://github.com/AstralSightStudios/Canopus/tree/b12b70d35b74f7bfabb447517aa77afbc4dd2746) | `b12b70d` | 9 个 SDK 目标，不含手环 10 的 3.1.33 和手环 11 的 4.100.188、4.100.211、4.100.230 |
| [AstroBox Core 差异](https://github.com/AstralSightStudios/AstroBox-NG-Module-Core/compare/2e47df1f3f553c08c37d440d99748e13ade24d82...0c130ee8b4c2b86383886bd6172e1b7cab77eaec) | VelaLab 固定 `2e47df1`，对照 `0c130ee` | 两个提交的 `src/device/canopus*` 无差异。保留现有 Core 与工作区补丁，未引入与此任务无关的 Bevy 和 ZIP 迁移 |

核对时公开清单和 Canopus 默认分支仍对应上述固定修订。三个 SDK 源码归档都逐一验证 SHA-256。相同的 0.2.1 版本号不能代替 SDK 修订。更新 Manager 资源索引、切换工程 SDK、升级伴侣源码以及重新编译开发版 Manager 是四个独立决定。

### 其他上游分支的核对

2026-12-30 UTC 另查三个仓库的公开分支和标签。对照完整提交历史，使用 `git rev-list --left-right --count 基准提交...候选提交`，第二个数字为候选提交独有的提交数。浅克隆未取全历史时不能据此判断。

- Canopus 共 9 个分支。以 `cc4eb43` 为基准，包含 [ds-newdevice-supports](https://github.com/AstralSightStudios/Canopus/commit/fd4a869f6d283aaafcb1ad8c30e6b658eb3803ce) 和 [perf/connect-response-latency](https://github.com/AstralSightStudios/Canopus/commit/1f007fc276f10fb20939d1b5314404ea44b1d0d1) 在内的 7 个其他分支顶端已在该提交的历史中。余下的 [fix/resource-hook-043-symbols](https://github.com/AstralSightStudios/Canopus/commit/219fcb961280f40a9670e2fd26e9db56b73634f8) 只有 1 个独有提交。检查文件范围，只涉及手环 10 Pro 3.101.043 和生成稳定性测试，没有为 3.101.036 或手环 11 的 4.100.139 提供适配。
- AstroBox Core 共 4 个分支。VelaLab 已固定的 `2e47df1` 包含 [fix/install-timeout](https://github.com/AstralSightStudios/AstroBox-NG-Module-Core/commit/1cdb5708d6533557a69a6999f4bb9f96f38444e6)、[feat/emu-bridge](https://github.com/AstralSightStudios/AstroBox-NG-Module-Core/commit/bd541b5517d6b7452006e65c9ac37ac8a0dac0b1) 和 [feat/canopus-native-l2-20261017](https://github.com/AstralSightStudios/AstroBox-NG-Module-Core/commit/cd64327f702dd82a62f7ed31ce6cf770415c8e28) 的顶端提交。主线在此之后有 6 个提交。不能将安装或管理服务超时直接归因于缺少上述分支。
- 公开 Manager 只有 `main`。三个仓库当时均未列出标签。此次静态核对不切换 SDK、替换伴侣或更新表盘，实际安装结果见[公开版对照](CANOPUS-PUBLIC.md)。

### 目标、协议和运行限制

- 目标包里的 `module_abi = 1` 定义目标接口。公共模块 ABI 的主次版本为 2.0，示例清单写 `canopus_abi = "2"`。每个固件有独立的 CMI2 构建回执。
- 伴侣通过配对的 CPC2 协议查询运行中的服务。CQD1 的 `framework_revision` 是服务报告值，CQM1 记录模块状态、上一版本和更新等待标记。服务有响应也须核对 `target_id` 与安全模式。
- 4.100.139 能生成 Supervisor，但[上游开发版文档](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/watchfaces/canopus-installer-prod/xiaomi-band-11/docs/README.md)明确缺少这一目标的 L2 通信后端。该版本用 Clang 23.1.0 时还会因未使用的变量触发上游严格编译检查。Linux 使用 Debian Clang、LLD 和 LLVM 19.1.7 后，上游原脚本构建并校验通过。
- [REDMI Watch 6 3.100.031](CANOPUS-WATCH6.md) 只适配开源开发版。Linux 原厂固件模拟器实测通过上游脚本的 `-Oz` 构建，核对精确目标后激活 Meter 和 Hydration。
- 小米手环 9 3.1.32 和 REDMI Watch 6 3.100.043 的原厂 AP 哈希均与 SDK 匹配。公开 Manager 无对应资源，`cc4eb43` 原版构建脚本明确拒绝这两个目标，报告 `supervisor platform ABI is not production-complete`。保留上游检查，不能由 SDK 列表推断已能运行 Manager。

Linux 的受管目录可并存三个 SDK。用同一 Meter 工程和手环 11 的 4.100.179 逐一显式指定修订，三次均成功，三份包的 SHA-256 不同。使用 `b12b70d` 检查扩展后的完整 Hydration 清单时，上游构建计划报告 `xiaomi-band-10-3.1.33` 未注册。此错误针对所选 SDK 和清单的组合，不能转而无提示使用较新 SDK。
