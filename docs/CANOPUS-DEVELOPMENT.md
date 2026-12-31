# Canopus 跨固件开发验证

[开发模块](../crates/canopus-development/src/)通过 `velalab device 实例 canopus dev` 使用。选择固件目标和准备工程只需实例存档，探测、部署和激活需要运行中的设备。按[构建说明](BUILD.md)准备环境。下文使用已创建的大陆手环 11 实例 `band11`，示例工程路径相对于仓库根目录。

## 身份与运行状态

```sh
cargo test --locked -p velalab-canopus-development
velalab device band11 canopus dev resolve
velalab device band11 canopus dev probe
```

`resolve` 在关机时也可用，无需联网、准备 SDK 或启动 QEMU。它先用实例的板型、产品和完整固件版本匹配地区，再将实例原厂 `vela_ap.bin` 的 SHA-256 与[上游 SDK cc4eb43 的目标包](https://github.com/AstralSightStudios/Canopus/tree/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/targets)逐字核对。执行用的派生镜像和下载目录均不参与核对。表盘资源键、Canopus 目标和固件哈希分别返回。

| 大陆板型 | 表盘资源键 | 候选固件 |
|---|---|---|
| n67 | xmb9p | 3.1.190 |
| o66、o66nfc | xmb10、xmb10nfc | 3.1.28、3.1.33 |
| p67 | xmb10p | 3.101.036、3.101.043 |
| q66、q66nfc | xmb11、xmb11nfc | 4.100.139、4.100.155、4.100.179、4.100.188、4.100.211、4.100.230 |

表格取自[上游安装指南](https://abox.run/docs/usage/canopus/install)。Linux 下逐一提取 11 个候选版本的 OTA，原厂 AP 哈希均匹配。其中 4.100.155、4.100.188 的包名为 q66tc，4.100.230 为 q66ys，三个 AP 都列有 q66cn 和 q66nfc。不同地区可能共用表盘键或 AP，例如 n67gl 也用 xmb9p，不能据此放开地区限制。实例能否创建仍由 VelaLab 的[固件目录](../emulator/src/firmware/catalog.rs)及相应硬件适配决定。

4.100.230 的实测板型为 `q66` 和 `q66nfc`。独立的[手环 11 YS 预设](../emulator/src/model/q66ys.rs)虽共用这份原厂 AP，但其产品为 `miwear.watch.q66ys`。公开 2.1.1 清单中没有可确认的 YS 资源映射。YS 支持情况未知，原型不会为它代选普通版或 NFC 版的资源。

另有[大陆 REDMI Watch 6 的 3.100.031 开发验证](CANOPUS-WATCH6.md)。该版本只适配固定开源开发版，表盘键为 `xmrw6`，目标为 `redmi-watch-6-3.100.031`。在开发版运行的 Meter 与 Hydration 单独统计，公开 2.1.1 清单中没有相应资源。

建议先在关机状态执行 `resolve`。4.100.139 和 4.100.230 会附带 `startup_note`，分别说明上游开源开发版的通信限制和旧启动卷升级注意事项。启动与开发运行回执也保留这些说明。它们用于选择试验目标，不能预判本次安装和启动结果。原型不会因此改换固件、工具链或 Manager 来源。

`probe` 绑定已运行实例的当前会话，只读汇总以下证据。部分读取失败时，同时保留成功项和 `issues`。

- `status.environment` 来自启用的 Guest Tools。表盘中的 Supervisor 文件、注册表、模块数据和设备节点各自独立。
- `status.supervisor` 来自伴侣的 CPC2 请求。`target_matches` 仅在读到 Supervisor 报告的 `target_id` 时为真或假。未读到时为 `null`，不能据此推断设备尚未安装。
- `status.modules` 记录模块的启用、实际状态和版本。关机后存储上的文件仍在，也需要本次开机的服务应答才能判断模块是否激活。

### 分别检查宿主、配对服务和 Guest Tools

```sh
velalab device band11 canopus dev check-services
```

在同一会话依次读取宿主状态、已注册应用、表盘、Guest Tools Info、宿主状态。每项独立记录 `elapsed_ms` 与 `result.Ok` 或 `result.Err`，一项失败后仍继续观察其他项。不要求已有 Manager，不调用 CPC2，不主动唤醒、重连或重发请求。返回报告只表示本次采样结束，请逐项判断是否成功。

- 比较 `before` 和 `after` 的蓝牙状态、开机代次与最后一帧时间。固件自行复位时不要把两端结果当作同一次开机。最后一帧时间不变也可能是正常熄屏，需要结合其他证据判断。
- 应用和表盘回执记录数量、是否读到测试应用 PulsePad 及两种 Manager 表盘标识。一次成功的空列表与超时分别记录。未启用 Guest Tools 时，其错误不改变两项配对查询的结果。

## 按需获取公开 Manager

```sh
velalab device band11 canopus dev fetch
```

`fetch` 在运行或关机时都可以使用。先检查实例，再按[公开 Manager 2.1.1 的固定清单](https://github.com/Searchstars/Canopus-Manager-AstroBox-Release/blob/b954cd0a169214af6dc80c9face59f656e07c22f/manifest_v2.json)选取一个原始表盘文件。普通版和 NFC 版各有独立的资源键，可共用同一份经过核对的文件。手环 11 六个版本共享同一表盘。

首次使用通过 内置 HTTPS 客户端 获取，下载到同目录的临时文件，验证后才发布到用户数据目录的 `cache/canopus/manager/<清单提交>/`。再次使用仍核对文件长度、SHA-256、表盘 ID、版本码与精确的 Supervisor 文件名。损坏时直接报错，保留现场。确认后可以只删除损坏的那一份缓存，再显式获取。获取本身不安装、不运行表盘，不更新已有实例或 SDK。

上游清单说明，通过 AstroBox 分发的 Manager 只加载 AstroBox 官方社区来源的模块。本原型用公开资源验证表盘和服务状态，开发自己的本地模块应选用开源开发版。保留官方包原内容，不更改其来源限制。

维护资源索引时分别复核清单和四个文件。以下测试通过 HTTPS 读取固定提交的清单与四个表盘，核对 6 个资源键在 19 种板型和固件组合中的选择，并覆盖缓存命中和不匹配的目标。

```sh
cargo test --locked -p velalab-canopus-development pinned_manifest -- --ignored
```

## 绑定运行中的实例构建

先按[模块开发说明](CANOPUS.md#从示例开始)准备 SDK，在实例上启动匹配的 Supervisor。示例只负责选择并构建，工程默认配置、已安装工具链及设备均不会因此改变。

```sh
velalab device band11 canopus dev build examples/canopus/hydration --output out
velalab device band11 canopus dev build examples/canopus/meter --target xiaomi-band-11-4.100.179,xiaomi-band-11-4.100.211 --output out
```

- 先读当前会话的 Supervisor，再比对实例对应的完整 `target_id`。未报告、报告不一致、项目无匹配目标或 SDK 中的 AP 哈希不符都会在编译前停止。
- 复用工程的 SDK 和默认目标。命令中的 `--tool-version` 或 `--tool-path` 可显式指定 SDK，`--target` 可显式指定完整目标或目标列表。工程默认值和手工选择都必须包含当前实例的目标。只有目标尚未确定时，才使用设备报告消除多目标歧义。
- 使用现有工程构建器输出的路径与包名。实例选择步骤需要可查询的完整 SDK。要完全离线或使用裁剪的本地工程，可按原有 `velalab build` 流程显式选定目标。

```sh
cargo test --locked -p velalab-canopus-development same_project -- --ignored
```

测试使用本机已准备的 Canopus SDK 和 C 工具链。它覆盖手环 11 同一项目在 .179 与 .211 之间切换、显式选择冲突、`portable` 共享 ELF、`target` 分目标 ELF、独立 CMI2 回执，以及手环 10 Pro 的目标选择。

## 构建开源开发版 Manager

[Canopus 上游](https://github.com/AstralSightStudios/Canopus/tree/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2)提供独立的开发构建。以下操作仅用于自己控制的原厂固件模拟器。建议为本地开发单独创建实例，勿在同一次开机中混用不同来源的 Manager。

```sh
velalab device band11 canopus dev prepare-developer
```

这是显式的源码构建，会运行钉住的上游构建脚本。需本机已备 `cargo`、`sh`、`tar`、Python 3.11+、Clang、LLD、LLVM 工具和 Cargo 依赖。上游 Manager 使用完整源码，VelaLab 受管的模块 SDK 不含这些安装器脚本。两者分别维护。

1. 从上游获取 `cc4eb43` 的完整源码归档，核对 SHA-256 后存入 `cache/canopus/source/`，同一修订的不同目标共用。若设置 `VELALAB_CANOPUS_ARCHIVES`，则只读指定目录下的 `Canopus-cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2.tar.gz`，即便文件缺失也不使用缓存或联网。两种路径都只读取 8 MiB 以内的普通文件，每次解包前重新校验，损坏时保留原件并报错。Cargo 依赖另由 Cargo 的离线选项管理。
2. 每次解包到新临时目录，执行 `cargo build --locked -p canopus-cli`，复用同一源码修订和宿主平台的 Cargo 输出。将构建出的工具复制到本次临时目录，设置当前实例的精确 `CANOPUS_TARGET` 后调用上游 `scripts/build_canopus_supervisor.sh`。保留上游的正常校验，失败时报告所在阶段。
3. 将上游指定目录顶层的 `main.lua` 和 `*.bin` 原样交给内置表盘编译器。开发版使用独立表盘 ID `000000000031` 与版本码 65537。生成文件和 SHA-256 保存在用户目录 `cache/canopus/developer/<上游提交>/<资源键>-<目标>/`，不提交二进制，也不自动替换已有开发版。构建本身不启动设备或发送文件。

也可在准备好工具的主机上运行上述上游脚本，再将它生成的目录作为输入。此路径不运行上游脚本，仅验证文件名、目标存在性和生成的表盘标识。只使用自己确认来源的开发构建目录，不能用公开版安装包代替。下例使用上游工作区中的手环 11 目录。

```sh
velalab device band11 canopus dev prepare-developer --resources /path/to/Canopus/watchfaces/canopus-installer-prod/xiaomi-band-11
```

[上游许可说明](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/README.md#license)将模块豁免与 Manager、Supervisor 及安装器分开。后者按上游 AGPL-3.0-only 处理。

Cargo 输出位于 `cache/canopus/build/<上游提交>/<宿主系统>-<架构>/`，不包含开发者工程或实例数据。Rust 工具构建与复制时独占此目录。遇到并发使用会报错，避免一个进程替换另一个进程将要运行的工具。关闭相关构建后可单独删除这份缓存，下次源码构建再生成。已有开发版表盘命中缓存时仍只复核表盘，不运行构建脚本。

Linux x86_64 上对同一个固定源码归档独立解包两次，使用离线 Cargo、单构建任务、不生成调试信息及增量文件。仅计上游 Rust 工具编译，用空目录耗时约 1643 秒，复用目录耗时约 3.9 秒，生成的工具 SHA-256 相同。此处测得约 364 MiB 磁盘占用，不包含 Cargo 的依赖下载缓存。切换到其他固件仍需编译 Supervisor 和制作表盘。

以下测试单独从上游下载固定源码归档，核对首次缓存、再次读取及损坏后保留。调用始终使用临时缓存和 HTTPS，忽略离线目录，不运行上游脚本。

```sh
cargo test --locked -p velalab-canopus-development pinned_manager_source -- --ignored
```

以下测试使用空的临时构建目录，依次为手环 11 的 4.100.179 与 4.100.211 解包、构建和校验两份开发版表盘，不写入用户的表盘缓存，也不访问设备。实测使用离线源码归档和 Arm Toolchain for Embedded 23.1.0。

```sh
cargo test --locked -p velalab-canopus-development pinned_developer_manager -- --ignored
```

## 开机前按工程准备工具与开发版

首次从源码构建开发版可能需要几十分钟。可以在启动实例之前完成工具准备和表盘制作。需要先创建实例，按工程配置传入与后续开发一致的选项。

```sh
velalab device band11 canopus dev prepare-project examples/canopus/hydration --prepare-tools --output out
```

- 读取该实例的原厂 AP，复用工程 SDK、默认目标及显式选择的规则。工具齐备后确认工程和 SDK 覆盖该固件，再使用上述开发版表盘的缓存、源码构建或 `--resources` 输入。此操作可能下载源码和运行上游构建脚本。只在传入 `--prepare-tools` 时安装工程缺少的模块工具。
- `prepared: true` 表示宿主已准备好工具与开发表盘。`target_source: "instance_ap"` 与 `supervisor_target: null` 表示目标来自实例元数据和 AP，未读取运行中的服务。`module_plan` 预览模块目标及可选的输出目录。不会构建模块、启动或连接实例，也不会安装表盘。
- 开机后使用 `develop`。该操作重新解析项目并核实本次开机的 Supervisor。请保持相同的 SDK 和目标选择，已有缓存时无需再次传入 `--resources`。只有运行中的服务报告与实例相符的完整目标，才会继续构建和部署模块。

Linux 上关机状态的手环 11 4.100.139 使用已有的独立开发构建缓存，返回计划目标 `xiaomi-band-11-4.100.139`，未创建指定的模块输出目录。此时不能推断 Manager 能启动。另以 4.100.179 实例显式指定 4.100.211，测试在访问工具和生成表盘前报告冲突。

## 安装所选 Manager

以下两种来源分别在独立的测试实例上使用。公开版通过固定清单按需获取。开发版需要先执行一次 `prepare-developer`。安装仅使用当前会话的配对表盘服务，已连接的原厂实例即使没有 Guest Tools 也可以安装。

```sh
velalab device community11 canopus dev install-community
velalab device band11 canopus dev install-developer
```

安装前先查表盘列表。如果已知另一来源的 Manager 已经存在，示例拒绝混装。如果存在相同 ID，返回已有表盘、期望版本和 `installation: null`，不覆盖、不自动升级。其余情况将已核验的内存快照交给现有安装服务。表盘回读结果保留在 `installation` 中。表盘已安装只说明资源就绪。

安装失败时进程返回非零状态。`canopus dev` 默认显示文本报告，脚本加 `--json` 读取错误分类、拒绝原因和可用的回读信息。直接使用 `canopus install` 时，加 `--details` 查看完整设备回执。没有回执时操作结果可能未知，先查看设备和伴侣状态，不要自动重发。

Linux 手环 11 的 4.100.179 关闭 Guest Tools 后，公开表盘安装回读 ID `000000000000`、版本码 131329 且为当前表盘。再次请求安装返回已有表盘，未覆盖。按表盘中的“安装 Canopus”后实际收到“Canopus 已加载，管理器可用。”。查询 CPC2 报告完整目标、框架修订 1、未进入安全模式、模块列表为空。环境项单独报 `guest_disabled`。

### 单独核对已安装的表盘

如果安装没有收到回执，或只知道设备上已经有同 ID 的表盘，可用内部示例单独检查。

```sh
velalab device community11 canopus dev check-manager community
velalab device band11 canopus dev check-manager developer
```

公开版取固定清单的 SHA-256，开发版读取对应目标的现有缓存。此操作不联网取包、不安装、不切换表盘，也不会启动 Manager。原型先检查配对表盘列表，随后通过 Guest Tools 读回 `resource.bin`。文件摘要一致且开机代次不变时，才返回 `verified: true`。读取失败保留先前得到的表盘 ID、版本和当前状态，返回错误并以非零状态退出。

核对只能说明采样时表盘文件的内容，不能替代原始安装回执、CPC2 查询或本次开机的开发版启动记录。之后启动或向开发版发送模块时仍会单独核对表盘内容。

Linux 上两次独立验证都在检查后单独确认设备状态。

- 手环 11 普通版 4.100.139 未启用 Guest Tools。安装公开版后等待 MASS ACK 约 45.3 秒超时，原回执为空。未重发表盘，独立查询发现七个表盘，比安装前多一个。后续开机时运行 `check-manager community`，返回当前表盘 ID `000000000000`、版本码 131329，以及 `guest_disabled`，未报告文件已核实。
- 手环 11 普通版 4.100.230 启用 Guest Tools。运行 `check-manager developer`，返回 ID `000000000031`、版本码 65537，设备和开发版缓存的 SHA-256 均为 `1877d886ef3d9de0334c3f3aa679333c8af47970e0c1fdb54742d75531946fd7`。同一实例后续请求 `check-manager community` 时因已装另一来源的表盘被拒绝。

## 启动与冷启动后恢复

```sh
velalab device band11 canopus dev resume developer
velalab device community11 canopus dev resume community
```

这是独立的显式操作，不会安装新的表盘或重启设备。先通过 Guest Tools 下载已选表盘的 `resource.bin` 并比对 SHA-256。缺少 Guest Tools 时可以按原有流程手动操作表盘，之后用 `probe` 确认服务。自动流程先检查表盘列表，必要时切至该表盘，再唤醒屏幕并查看前台控件。

- 只有同时识别到 Canopus 首页、未安装状态和唯一可见的“安装 Canopus”标签时才按一次安装按钮。不会点击清理环境或其他应用的同名操作。已经在运行时只核对服务。
- 安装与打开模块复用同一个点击位置检查。标签和各级父控件必须可用，原标签的中心要位于可见区域内，且落在标签本身、父级或再上一级的可点击操作行内。只有全屏容器可点击时无法确定具体入口。安装标签的边缘有裁切时仍检查原中心，不把坐标移到剩余文字上。若返回没有可靠操作行，请先查看界面并手动确认。
- 安装耗时可能超过设备的自动熄屏时间，尤其是宿主正在编译时。首次读取期间与点击后的额外唤醒都记录在 `display_wakes` 中。首次读取期间最多额外唤醒三次，合计最多额外唤醒 24 次。点击前重新核对屏幕与开机代次。安装按钮不会重发。首次唤醒与点击后的切页期间，最多三次不稳定的控件读取会在 `widget_issues` 逐项保留，`after_tap` 表示发生在点击前还是点击后。观察时只读取控件，不在不完整的页面上点击。超时、控件不可辨认或伴侣错误时保留已完成步骤和错误信息。若显示需要重启，按设备指引处理。
- Manager 安装失败时，`last_screen` 为 `Failed`，`manager_diagnostics` 保留当前失败页可见的错误和警告。例如 `x native loader rc=-201`。若同时显示“请重启手环后再试”等明确提示，还会返回 `reboot_required: true`。这两种状态可以同时出现。原型不自动重启或重复安装。使用 `develop` 时这些字段位于 `startup` 中。
- 冷启动后若出现“待更新”和“完成更新”，返回 `manager_update_pending: true`，保留当前界面供手动处理。启动请求本身不会完成更新。表盘提示待更新不代表宿主已下载或应用了新版。
- UI 运行提示或成功通知出现后单独查询 CPC2。只有收到相同的完整 `target_id`，并确认会话和开机代次没有变化，才返回 `confirmed: true`。模块能否启动还取决于安全模式、启用状态和实际加载回执。
- 冷启动后可再次显式运行同一条 `resume`，无需清理环境或重复安装模块。未发起恢复的普通实例启动不变。

在手环 11 的 4.100.179 上，开发版冷启动后保留表盘和注册表，`/dev/canopus` 消失，CPC2 超时。单独调用恢复后，重新收到同一完整目标并读回原模块。在 NFC 版 4.100.211 上也完成当前控件定位、单次点击与 CPC2 核对。两个版本均有过启动过程中熄屏、再次唤醒后继续观察的记录。

## 发送本地开发模块

依次执行 `prepare-developer`、`install-developer`、`resume developer` 与 `build`。将构建返回的单目标或多目标文件路径交给 `deploy`。例如在手环 11 的 4.100.179 上使用单目标包。

```sh
velalab device band11 canopus dev deploy out/lab_water-1.0.0-xiaomi-band-11-4.100.179.canopus
```

- 示例须在本次开机实际点击经过哈希核对的开发版启动按钮，并读回同一目标的 Supervisor，才会在用户数据目录 `cache/canopus/runs` 下记录实例、会话、开机代次、目标和开发表盘 SHA-256。设备已在运行时观察到的成功页面、同名表盘或正确的 `target_id` 都不足以判断当前服务的来源。
- `develop` 确认 Supervisor 后立即核对本次启动记录。来源不明时保留 Manager 与服务回执，在构建模块前停止。单独的 `build` 可以按实例和准确的运行目标构建，不要求本机启动记录。
- 模块传输前独立核对包中该目标的固件哈希、启动记录、表盘列表、设备文件的 SHA-256 和正在响应的 Supervisor。同一次开机中换成其他来源、移除或替换开发表盘也会阻止继续传输。记录缺失、当前会话或启动代次变化、目标不匹配、安全模式开启时均停止。手动启动开发表盘的实例不会自动获得这份记录。此记录只帮助开发者避免混用来源，依赖受信任的本机配置。
- `deploy` 只请求传输，不自动启用、激活、重启或删除其他模块。确认安装后可按[模块操作说明](CANOPUS.md#在模拟器上验证)显式启用与激活。更新可能需要重启和再次启动开发版，应分别检查安装回执、`update_pending`、`has_previous`、`version` 和实际激活状态。

## 首次运行一个新模块

在独立的原厂开发实例完成配对并启用 Guest Tools。首次可从源码构建开发版 Manager。若已在可信主机上构建过，传入 `--resources` 使用其开发资源目录，已有表盘缓存时不应再指定该目录。下例明确请求为工程准备缺少的 SDK 和编译工具。

```sh
velalab device band11 canopus dev develop examples/canopus/hydration --prepare-tools --output out
```

未传入 `--prepare-tools` 时只检查工具。传入时复用[现有工具管理](CANOPUS.md#从示例开始)，按工程和显式选择检查，缺少时才准备，结果保留在 `tools`。不调用更新操作，不替换指定的外部 SDK。构建开发表盘时，原型会把检查得到的 Clang 和 LLD 路径传给上游脚本的子进程，不修改宿主环境。独立执行 `prepare-developer` 依然要求这些工具已经在搜索路径中。Cargo 及其依赖、Python、Shell 和归档工具须自行准备。

上游脚本在调用编译器时会拆分 `CC` 中的空格。当 Clang 与 LLD 同目录时，向该子进程单独传入编译器文件名，将已经验证过的目录排在它的 `PATH` 最前。不同目录的显式编译器仍保留原路径。Linux 下 `VELALAB_HOME` 包含空格和中文时，原来会在上游脚本第 186 行报命令找不到，修正后通过下面的构建和表盘回读。未验证含空格的临时源码路径、编译器文件名或分开安装的工具目录。

以下测试会在当前用户数据目录准备模块 SDK 和工具，并构建 4.100.211 开发表盘。建议先指定独立的空 `VELALAB_HOME`。Linux x86_64 在系统搜索路径中没有 Clang 和 LLD 时，使用离线归档和已缓存的 Cargo 依赖（`CARGO_NET_OFFLINE=true`）完成，耗时约 23 分钟。重新检查工具、匹配目标和读回缓存的表盘 SHA-256 均通过。该测试不访问设备。

```sh
cargo test --locked -p velalab-canopus-development managed_first_run -- --ignored
```

首次开发运行会在下载工程工具、构建或安装表盘前检查 Guest Tools Info、配对表盘列表和开机代次。这些检查只读设备，不切换表盘、不改变连接。若看到 `guest_disabled`，请使用启用 Guest Tools 的开发实例。单独通过配对服务安装表盘仍不要求启用 Guest Tools。

Linux 上未启用 Guest Tools 的 `q66@4.100.230` 完成配对后运行带 `--prepare-tools` 的上述操作，收到 `guest_disabled`。没有进入工具、构建或安装步骤，操作前后独立查询都读到零个应用和七个表盘。在冷启动后已经恢复两个模块的 `o66nfc@3.1.33` 上，检查通过，实际读到九个表盘。发现同名的 Hydration 已激活后未点击、未构建、未覆盖。

一次 `develop` 始终沿用最初观察到的开机代次。核对表盘前后、切换表盘后、点击前和 CPC2 应答后均会检查。表盘与模块发送前，在本地写好待传文件后还会再检查。无法确认或发现变化时，保留已完成的步骤并停止。检查与设备写入是不同请求，不能撤销已发出的操作。显式执行 `resume` 时按当前开机代次重新核对。

Linux 上另用两台新建的 `q66` 做回归，复用原上游脚本生成的开发表盘资源缓存。4.100.179 在安装表盘前，单独用测试调用方给内部启动步骤传入期望代次 1，实际代次 0。收到代次不符，未选中表盘、未唤醒、未点击。前后检查均为六个表盘、零个应用。这个检查只模拟期望值不符，没有引起设备复位。

随后用原型正常执行 `develop`，未指定固件目标。4.100.179 的 Hydration 在约 41 秒内确认部署、启用和激活，按一次“记录一杯”从 `0 / 6` 变为 `1 / 6`。单独关机开机后会话已变化。显式执行 `resume developer` 约 28.4 秒，独立查询模块仍为 `active`，从设备读回杯数 1。

4.100.211 上使用同一工程、同一套 SDK `0.2.1+cc4eb43`，单目标构建、部署、启用和激活合计约 33 秒。同样完成一次记录，设备数据为 1。两台分别返回准确的 `target_id`。Hydration 采用 `target`，两个单目标包均为 13312 字节，内容不同，SHA-256 分别以 `f0a50e6a` 和 `eb426cdc` 开头。

同一台 4.100.211 关机再开，单独核对当前表盘内容。第一次检查控件时屏幕已灭，没有点击。另行唤醒后在设备界面手动按一次“安装 Canopus”，收到加载成功通知。CPC2 报告准确目标，Hydration 已激活。此时针对新工程 Meter 执行 `develop`，约 4.7 秒后报告开发版启动记录与当前会话不符，保留服务应答，未点击、未生成模块包、未传输。独立查询前后都只有 Hydration，收件箱文件列表相同。

再次明确关机开机后，单独执行 `resume developer` 约 14.5 秒，原型记录这次启动，原 Hydration 已激活、杯数仍为 1。随后对同一 Meter 工程执行 `develop`，约 13.9 秒完成。已在运行的 Manager 未被再次点击。独立查询两个模块均为 `active`，Meter 的 `starts` 文件为 1。

开发运行保留以下各阶段的回执。

1. 检查原厂 AP、开发服务和 Manager 来源，再检查工程和 SDK。要求显式选择与实例匹配，准备所选开发表盘。
2. 仅在缺少时安装表盘，按上述流程显式启动。保存安装、唤醒、点击和服务确认回执，已有模块同名时停止，避免意外更新。
3. 按运行中的准确目标构建，检查唯一产物、模块 ID、版本和固件哈希，部署到本次启动的开发版。设备未读回匹配版本时停止。
4. 这个操作明确请求开机启用和本次立即激活。两者回执分开。开机启用可以返回 `reboot_required`。只有确认目标版本已启用、没有待更新版本，才发送一次立即激活请求。
5. 单独读取实际模块列表。仅当版本匹配、启用、状态 `active`、激活错误码 0 且没有待更新版本时才会返回 `active: true`。

操作失败时，CLI 输出已有的阶段报告和失败原因，并返回非零退出码。Rust 的 `Failure` 包含 `cause` 和 `report`。MCP 从 `development` 读取阶段报告，Python 从 `VelaError.report` 读取。请先核对已完成步骤和最后设备回执。若已安装模块，先单独查询状态，按回执显式完成后续步骤。此操作不自动删除模块、重复发送请求或重启设备。

## 从 Manager 打开已激活模块

```sh
velalab device band11 canopus dev open lab_water
```

此操作仅用于已由原型显式启动的开源开发版。以当前会话的开机记录、实际表盘内容、Supervisor 目标和模块状态为准。先检查所选开发表盘仍是当前表盘，且指定模块已启用、已激活、没有待更新版本和激活错误。不会主动切换表盘、安装模块、启用或激活模块。

- 请在简体中文的 Manager 安装成功屏、表盘首页、Manager 首页、模块列表或所选模块详情页开始。设备自动返回桌面时，请重新查看当前表盘。导航入口在检查点击位置之前还要求活动图层内的标签完整可见且唯一。模块在列表屏幕外时请先手动滚动到可见位置。
- 每一步重新按当前控件定位。记录唤醒和每次点击的标签、中心点、发送结果。页面没有前进时只观察，不重复点击。其他图层遮挡、页面不识别、控件被禁用或裁剪、没有界面入口时，请根据错误手动确认。
- 主动打开时沿用 Manager 启动时的观察规则。确认同一次开机且屏幕已熄灭或处于常亮表盘时，才在等待切页期间额外唤醒。首次点击前最多额外唤醒三次，整次导航最多 24 次，逐次记录在 `display_wakes`。亮屏期间的临时控件错误最多记录三次，见 `widget_issues`。额外唤醒和观察都不延长截止时间，不重复发送任何一步的点击。只读查询不采用这套唤醒逻辑。
- 唤醒后的首次控件观察最多等待 60 秒。仅在页面前进并成功发出新的点击后，才为下一次切页重新给出最多 60 秒的观察时间。所有观察以首次开始后的 180 秒为最晚截止点。时钟刷新、按钮按下态或相同页面的重复观测不会延长时间。超时保留先前的点击结果，请[核对当前屏幕](CANOPUS-WATCH6.md#原型从固定源码构建并直接运行-meter)再继续。
- 仅当从模块详情点击“打开界面”后，原详情页入口消失并看到同一行给出的界面标题，才返回 `opened: true`。标题可见是界面层证据，不代表业务逻辑已执行。不会在模块自己的界面中继续点击。

手环 9 Pro 的 3.1.190 上，依次点击返回首页、打开 Canopus、模块、lab_water、打开界面，约 16 秒后看到“喝水记录”。手环 10 Pro 的 3.101.036 还从表盘首页进入了“训练计数”，对未安装的模块返回空点击列表。

另在 Linux 复测点击位置。手环 10 NFC 3.1.33（212 × 520）与手环 10 Pro 3.101.036（336 × 480）的公开版在各自界面识别出 `[105, 236]`、`[168, 216]`，各按一次后确认 CPC2。坐标仅记录本次结果。手环 11 普通版 4.100.211 采用由 `cc4eb43` 源码生成的单目标开发表盘，确认 Hydration 激活后运行 `open lab_water`，五次不同的点击约 13.9 秒进入“喝水记录”。另按一次“记录一杯”，画面由 `0 / 6` 变为 `1 / 6`，设备文件读回 1。

从上述机型系列留存的 16 份设备控件树中取 22 个操作标签离线复核，实际中心点与原标签中心一致。只在离线副本中把相应父控件标为不可用，22 个均未返回点击位置。

手环 10 NFC 3.1.28 在[冷启动和显式恢复](#手环-10-普通版-3128-与-nfc-版-31283133-的-r03-补测)后，首次从安装完成页导航约 66.7 秒，发出四次不同的点击。最后按下 `lab_water` 后，设备仍在模块列表。期间的十次额外唤醒均有回执，未再次点击列表项，到达切页时限后明确报告超时。单独查看该页仍有 `lab_water` 和 `lab_meter` 两项运行中。另行显式请求打开，按 `lab_water` 和“打开界面”约 4.6 秒后看到“喝水记录”，截图为 `1 / 8`。

## 原厂固件模拟器实测

下列结果来自 Linux x86_64 的 VelaLab 与原厂固件 QEMU。只说明本轮模拟器行为。Windows 和实体设备需要独立验证。除专门的版本对照外，均使用 SDK `0.2.1+cc4eb43`、固定公开 Manager 2.1.1 或 `cc4eb43` 开源开发版。公开版只验证环境和服务，本地模块仅在开发版中运行。启用时点击 Manager 自身提供的安装按钮，全部模块操作通过已配对的原厂伴侣服务完成。

### 11 个候选版本与 NFC 补测

按设备系列与固件版本统计，开源开发版的 11 组中有 10 组确认 CPC2 目标、本地模块实际激活及界面交互。普通版、NFC 版分开统计时共 19 个组合，17 个走通。包含发生超时或复位、保留记录并另行显式操作后才成功的组合，不代表每次首次安装都能成功。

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

表中模块名表示已激活。有界面的模块另行验证了操作结果。破折号表示未单独实测该组合。[公开版逐项验证](CANOPUS-PUBLIC.md)仅核对安装和服务，未传输本地模块。

### 手环 11 的 4.100.179

在 `q66` 的独立开发实例中，首次启动时出现一次固件 HardFault，进程以信号 6 退出。保留日志后用相同配置单独开机成功。后续各次开机均显式请求，不自动重启。

- 用上游原脚本生成含 4.100.179、4.100.211 的扁平目录，编译开发表盘 598097 字节。通过配对安装并读回版本 65537，Guest Tools 回读 SHA-256 一致。Manager 启动后得到准确目标、框架修订 1、`max_l2_payload=2048`、安全模式关闭。
- 未指定目标时 Hydration 和 Meter 各生成该固件的包，分别为 13312、7680 字节。显式指定上述两个目标后分别为 21504、8704 字节。两个多目标包均按当前目标安装，启用回执为已确认且需重启，单独请求立即激活后列表为 `active`，错误码 0。
- 在 Manager 的模块列表进入 Hydration 界面。点击“记录一杯”后，画面、控件树从 `0 / 6` 更新为 `1 / 6`，Guest Tools 读回杯数 1，Meter 启动计数 1。
- 关机再开，表盘、模块文件与 784 字节注册表仍在，设备节点消失，CPC2 超时。旧会话的启动记录不能继续部署。第一次恢复中，点击后曾遇到活动屏幕无法辨认的过渡帧，稍后独立查询读回两个模块均为 `active`，Meter 计数 2。增加观察错误记录后，再次开机显式恢复一次，约 19 秒后收到准确目标，Meter 计数 3，Hydration 杯数仍为 1。
- 复制 Hydration 工程，仅将版本升为 1.0.1、版本码 2。部署后读回旧版本与 `update_pending=true`。同时请求停用 Meter。关机、开机并恢复后，Hydration 版本 2 已激活，存在上一版本且杯数仍为 1，Meter 为 `installed`，启用状态未知，计数未增加。再单独停用 Meter 后确认 `disabled`。
- 移除 Meter，回滚 Hydration、取消待定操作，再次请求回滚。下一次开机并恢复后，Meter 已从模块列表消失，Hydration 版本 1 为 `active`。移除 Hydration 后再次完成冷启动和恢复，列表、资源、收件箱均为空。模块目录中的杯数 1 与启动计数 3 仍可读，卸载不会一并删除这些数据。

### 手环 11 普通版的 4.100.211

使用含五个固件目标的开发表盘，启动 Manager 约 40 秒，额外唤醒三次。确认 CPC2 目标为 `xiaomi-band-11-4.100.211` 后，部署 4.100.188 上构建的同一份 11 目标 Hydration 包。按一次“记录一杯”从 `0 / 6` 到 `1 / 6`，文件为 1。再部署下文的九目标 Meter 包，独立读回两个模块同时激活且 `starts` 为 1，应用、表盘与 Guest Tools Info 均可读。

### 手环 11 NFC 的 4.100.211

`q66nfc` 使用独立的 `xmb11nfc` 资源键，生成的双目标开发表盘与上述 `xmb11` 一致，SHA-256 为 `3c0042dc4c3f2915e457763d7b6d9bfad2b849a34d2bc16039ee5f95b51b4fc2`。开发初始化后读回已配对、六个表盘。以下操作没有修改原有两个工程。

- 只选择 4.100.179 的 Hydration 构建以及指定 `0.2.1+b12b70d` 的 Meter 构建，均在安装表盘前报告实例目标不匹配。第一次安装开发表盘已确认，读取首屏期间熄屏，未发出启动点击。增加对这一阶段的唤醒处理后，在同一实例继续，未重复发送表盘。
- 启动阶段只点击一次，出现五次自动熄屏并显式唤醒。CPC2 报告 `xiaomi-band-11-4.100.211`、框架修订 1、`max_l2_payload=2048`、安全模式关闭。新模块开发操作在约 66 秒内完成 Hydration 双目标包的构建、部署、启用和实际激活，保留了 `enable` 请求需重启及独立 `activate` 请求完成的两条回执。
- 未指定目标时自动选择 4.100.211，生成的 Hydration 和 Meter 单目标包分别为 13312、7680 字节。两个固件上各自构建的多目标包中，逐项核对所有 ELF、CMI2 与资源，内容完全相同。4.100.179 使用外部 SDK，4.100.211 使用同一修订的受管 SDK，`manifest.json` 的构建环境分别记录 `sdk external` 和完整提交 SHA，故整包哈希不同。
- 将 4.100.179 环境中生成的原始 Meter 多目标包直接部署到 4.100.211。启用和激活后 Manager 显示“2 已装 / 2 运行”。打开 Hydration，点击“记录一杯”后，画面与控件树由 `0 / 6` 更新为 `1 / 6`，Guest Tools 读到杯数 1、启动计数 1。
- 关机并重新开机后，显式恢复约 39 秒，两个模块均为 `active`，杯数仍为 1、启动计数升为 2。恢复前后应用和表盘列表正常。
- 另试将仅含 4.100.179 的 Hydration 包部署至 4.100.211，传输前即报告缺少精确目标。再次执行首次开发操作遇到同名模块时返回原模块与错误，未覆盖、未重新构建，两模块独立复查仍为 `active`。

### 手环 11 NFC 的 4.100.179 和 4.100.188

使用离线源码构建独立开发版，各自采用 `xmb11nfc` 和准确的固件目标。两次构建都在已有上游工具的 Cargo 输出目录中进行。4.100.179 用时约 81 秒，生成 455153 字节表盘。4.100.188 用时约 42 秒，生成 454599 字节表盘。两份表盘中的当前目标 Supervisor 与此前在上游工作区直接构建的对应二进制一致。

4.100.179 首次启动 Manager 约 28 秒，CPC2 核对通过。4.100.188 首次点击安装约 26 秒后固件自行复位，开机代次由 0 变为 1。原型停止并报告复位，未发送模块。此时伴侣断开，应用和表盘列表均无法读取。待原厂系统自行回到就绪状态，确认两项查询与 Guest Tools 恢复，屏幕显示“未安装”。另行显式请求启动 Manager，约 23 秒后收到本次开机的精确目标。未确定复位原因。

随后两个实例均安装 4.100.188 普通版所构建的同一个 11 目标 Hydration 包，打开界面后按一次，`0 / 6` 变成 `1 / 6`，独立文件读回杯数 1。继续安装同一个九目标 Meter 包，均确认两个模块同时激活且 `starts` 为 1。

### 手环 11 的 4.100.155 和 4.100.188

两台 `q66` 实例使用同一份包含五个固件目标的开发表盘。两个 Supervisor 各自报告准确的完整目标、框架修订 1 和 `max_l2_payload=2048`，安全模式关闭。打开“喝水记录”并按一次“记录一杯”，两台的控件树都从 `0 / 6` 变为 `1 / 6`，独立读取的杯数文件都为 1。继续安装下文的九目标 Meter 包，两个实例均能同时激活 Hydration 与 Meter，`starts` 均为 1。

- 4.100.155 首次开发表盘安装已确认，随后 Guest Tools Info 超时，未点击。另行核对连接、表盘文件和未安装界面后，显式调用开发操作，已确认 Supervisor，但并发的集成测试持有工程锁。锁释放后单独执行构建与部署，发送一份 30208 字节的 Hydration 包，包含 .155、.188、.230。现在各构建测试单独复制示例源文件，保留对开发工程的独占要求。
- 4.100.188 首次运行约 95 秒，额外唤醒六次。显式选择全部 11 个候选目标，将同一工程构建成 94720 字节的 Hydration 包，SHA-256 为 `f10825318c430ce05ee30be8e5b295826b95cff5de354505fc0058c1d2fbf474`。安装前按当前目标核对包内相应的 ELF、CMI2 和资源。

### 旧启动卷上的手环 11 4.100.139 和 4.100.230 安装失败提示

`q66@4.100.139` 和 `q66nfc@4.100.139` 使用 Debian LLVM 19.1.7 按上游原脚本单独生成的开发版。两个实例均确认表盘安装。各按一次安装按钮后，失败页、截图和原型回执均显示 `native loader rc=-201` 并提示重启。未发现 `/dev/canopus`，CPC2 查询超时。上游文档另有缺少该目标 L2 后端的说明，不能把它直接当作本次加载失败的原因。

在 `q66@4.100.230` 上，原厂 AP 与 SDK 匹配，经配对通道安装开发表盘成功。按一次“安装 Canopus”后，设备显示“安装失败”“失败步骤: 确认原生加载结果”“native loader rc=-201”“请重启手环后再试”。[上游说明](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/watchfaces/canopus-installer-prod/xiaomi-band-11/docs/README.md)将 -201 到 -204 归为 Supervisor 身份、初始化或设备注册失败。没有收到 Supervisor 回报，未发送本地模块。

根据提示另行关机、开机，表盘提示“待更新”。原型最初未识别这一状态，三次额外唤醒后终止，未点击。补充状态识别后，同一界面直接返回 `manager_update_pending: true`、`tap: null`。单独手动按一次“完成更新”，屏幕再次显示上述 -201。原型读回相同的三行诊断、`reboot_required: true` 和 `tap: null`。两次开机中设备表盘的 SHA-256 均为 `1877d886ef3d9de0334c3f3aa679333c8af47970e0c1fdb54742d75531946fd7`。两次失败后应用、表盘列表均可读，CPC2 信息和模块列表都超时。

另建 `q66nfc@4.100.230` 安装同一个开发表盘，再建 `q66@4.100.230` 安装公开 Manager 2.1.1 原包，两台均显示相同的 -201 和重启提示。两台的应用与表盘服务仍可用，均未发现设备节点，均未收到 CPC2 应答。以下为两台原厂固件实际返回的值。

| 实例 | 设置 → 关于 | `getprop ro.build.id` |
|---|---|---|
| q66 | 小米手环11，M2616B1，4.100.230 | `user-4.100.230-cn-202612072300` |
| q66nfc | 小米手环11 NFC版，M2617B1，4.100.230 | `user-4.100.230-cn-202612072300` |

两台的 `/etc/miwear_product.json` 均将板号 0、2 对应至 q66cn，1 对应至 q66nfc，7 对应至 q66ys。快应用的 `device.getInfo` 在本次 NFC 实例仅报告产品名 `Xiaomi Smart Band 11` 和型号 `ap`，不足以区分具体型号。[上游适配记录](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/docs/progress.md#L296-L302)也将同一个 q66ys OTA 用于 q66cn，并记录在 Mirage 上成功安装测试模块。以上结果来自启动卷修复前的 VelaLab，升级结果见下文。

### 手环 11 普通版 4.100.230 未启用 Guest Tools 的公开版对照

另建 `q66` 原厂实例，不启用 Guest Tools，不做开发初始化。在表盘上手动确认内置伴侣 AstroBox 的配对请求。配对窗口中蓝牙为 `connecting`，两项列表查询均报告忙。确认配对后读到零个应用、七个表盘。安装与上次相同的公开版 2.1.1，1148365 字节，SHA-256 为 `476dccc3dcc9a1151cacb4dc5fc4c75f0d729054912116339ceb81324d9e23d3`，读回当前表盘版本 131329，表盘总数变为八个。

这次按[上游首次运行说明](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/watchfaces/canopus-installer-prod/README.md)在装好表盘后、第一次点击安装按钮前明确关机再开机。启动耗时约 15 秒，表盘显示“未安装”。核对蓝牙已连接和已装表盘后，按一次“安装 Canopus”，观察时单独唤醒屏幕。最终收到“Canopus 已加载，管理器可用。”。

独立 `probe` 收到 `xiaomi-band-11-4.100.230`、框架修订 1、安全模式关闭、错误码 0、空模块列表。服务没有报告 `max_l2_payload`。唯一查询错误是环境项 `guest_disabled`，配对服务仍读到零个应用和八个表盘。未向公开版传输本地模块。此次和上述失败记录在开发初始化、Guest Tools、首次加载前是否冷启动上都有差异，不能据此确定是哪一项造成差别。

### 旧启动卷上启用 Guest Tools 后首次加载前的冷启动对照

以下均使用新实例。在原厂配对通道安装表盘之后，先核对屏幕“未安装”，再正常关机、开机、核对两项配对列表与 Guest Tools Info，最后按一次“安装 Canopus”。失败后单独读取表盘、应用、环境和 CPC2。没有向未确认的 Manager 发送模块。

| 设备与固件 | 表盘 | 初始化 | 冷启动系统 | 首次运行 | 结果 |
|---|---|---|---|---|---|
| q66 4.100.139 | 公开版 2.1.1 | 开发初始化 | 85.6 秒 | 22.4 秒 | -201，表盘 7 个 |
| q66 4.100.230 | 开源开发版，SHA-256 以 `1877d886` 开头 | 开发初始化 | 90.8 秒 | 45.5 秒 | -201，表盘 8 个 |
| q66 4.100.230 | 同一份开发表盘 | 手动确认配对 | 50.7 秒 | 33.0 秒 | -201，表盘 8 个 |
| q66 4.100.230 | 同一份开发表盘 | 手动确认配对，宿主调试模式 | 68.7 秒 | 48.1 秒 | -201，表盘 8 个 |

这些实例都在确认原生加载结果时报错。未发现设备节点，未收到 CPC2 应答。各实例均为零个应用，蓝牙显示已连接，表盘、应用与 Guest Tools Info 都能读取。首次点击前先做冷启动不足以避免这些错误。

4.100.139 准备阶段曾在首次开机约 69 秒后报告固件已启动、Guest Tools Info 无响应。未进行重启，隔约半分钟查看原会话已就绪、开机代次 0，应用、表盘、Guest Tools Info 均可读。安装表盘后首次唤醒观察遇到熄屏，另一次单独截图确认“未安装”。本组使用 Guest Tools ABI 10 的配套宿主和工作进程。

### 手环 11 普通版 4.100.230 开源开发版的对照

未启用 Guest Tools 和开发初始化，按上文公开版相同步骤手动确认配对。安装与表中 4.100.230 实例相同的开发表盘，约 23 秒完成。确认表盘数由七个变成八个，冷启动约 83 秒，手动按一次“安装 Canopus”。屏幕报告管理器可用，CPC2 报告 `xiaomi-band-11-4.100.230`、框架修订 1、`max_l2_payload=2048`、安全模式关闭、错误码 0，模块列表为空。关机后以宿主调试模式重开同一实例，未启用 Guest Tools，再次手动按一次安装按钮，仍收到同样的 CPC2 应答。

两次 `probe` 都只有环境项为 `guest_disabled`。未启用 Guest Tools 时，原型不能读取已安装的表盘文件核对来源，没有传输本地模块。该结果只说明服务有响应，不计入完成本地开发验证的版本数。

第三次仍以调试模式冷启动同一实例，唯一主动变更是开机前启用 Guest Tools。开机约 29 秒，确认蓝牙已连接、零个应用和八个表盘。通过屏幕观察与手动点击进行测试，点击前未使用原型读取表盘来源或控件树。约 25 秒后屏幕报告 `native loader rc=-201`，未出现设备节点，CPC2 超时。事后能读取配对列表和 Guest Tools Info。这说明故障不需要在首次运行前请求文件或控件，仍不能据此确定失败的具体原因。

两台新建的手动配对实例在点击前后，Guest Tools 任务的栈用量均为 1524 / 6080 字节。加载失败后，普通模式和调试模式下的内核堆最大空闲块分别为 135568 和 135528 字节，用户堆分别为 2683528 和 2508984 字节。采样时均读到 29 个任务，最近 500 条日志中未发现与 Canopus、任务创建、队列或分配失败相关的记录。采样不能排除加载过程中的短暂资源竞争。

### 手环 11 4.100.139 在新版启动卷上的设备状态和通信限制

这一版本可以打开设备侧管理器，当前不能通过伴侣部署本地模块。以下均使用修复后的启动卷。两台开发版实例按同一工程准备，分别以普通版与 NFC 版目标构建开发表盘。采用 Debian Clang、LLD、LLVM 19.1.7 和固定完整源码 `cc4eb43`，保留上游构建检查。若宿主已安装该版本的工具，Linux 上可在独立环境中先执行以下两步。第二步只验证工程准备状态。

```sh
PATH=/usr/lib/llvm-19/bin:$PATH CC=clang velalab device band139 canopus dev prepare-developer
velalab device band139 canopus dev prepare-project examples/canopus/hydration
```

两份开发表盘均为 452717 字节，SHA-256 为 `a2d542a95c5968e1f1c98431303350d8914c2b1cc588e1f80852753adf1fff36`。表中“启动检查”包含在对应实例运行 `develop` 或 `resume community`，直到该操作报告 CPC2 超时的总时间。表内每次启动检查仅发起一次点击。

| 机型及来源 | 关机准备开发表盘 | 启动检查 | 额外唤醒 | 独立查询 |
|---|---|---|---|---|
| 普通版，开源开发版 | 98.8 秒 | 46.8 秒 | 3 次 | 设备节点存在，CPC2 超时 |
| NFC 版，开源开发版 | 63.4 秒 | 34.0 秒 | 2 次 | 设备节点存在，CPC2 超时 |
| 普通版，公开版 2.1.1 | — | 53.8 秒 | 5 次 | 设备节点存在，CPC2 超时 |

- 三台实例都确认设备表盘 SHA-256，页面显示管理器可用。独立检查读到 `/dev/canopus`、`/data/canopus` 和空收件箱。应用为零个、表盘为七个，Guest Tools Info 正常。Supervisor 和模块列表的配对请求均没有得到应答。
- 在两台开发版实例进入“返回首页”“打开 Canopus”“设备信息”，控件读出 `xiaomi-band-11-4.100.139`、`4.100.139`、`user-4.100.139-cn-202608280000`。界面报告与原厂 AP 匹配。开发流程因缺少 CPC2 确认停在启动检查，未构建或发送模块，未记录可用于部署的开发版启动凭据。
- 公开版沿用上述 MASS ACK 超时后仍读到表盘的实例。未启用 Guest Tools 时，首次手动点击后页面仍显示“未安装”。确认原会话、原页面后，另行唤醒并再次点击才观察到“安装完成”，CPC2 仍超时。关机、启用 Guest Tools 后，没有重发安装包，单独执行 `check-manager community` 确认设备文件与 2.1.1 固定摘要完全一致。这不能补发原来的安装回执。

#### 为什么管理器显示可用而伴侣仍无法部署

[CPC2 设备协议](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/adr/ADR-CAN-004-device-protocol.md)定义管理请求和应答的格式。[AstroBox 的模块投递流程](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/adr/ADR-CAN-005-phone-delivery-and-management.md)通过 WearPacket Layer 2 通道发送这些请求，并在投递前向 Supervisor 查询精确目标。表盘安装和应用列表可以正常工作，同时模块管理通道没有响应。

[上游 L2 适配记录](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/adr/ADR-CAN-008-wearpacket-l2-channel.md#L176-L184)明确指出该阶段不含 .139 的后端。另核对 [b12b70d](https://github.com/AstralSightStudios/Canopus/blob/b12b70d35b74f7bfabb447517aa77afbc4dd2746/watchfaces/canopus-installer-prod/xiaomi-band-11/docs/README.md)、[e311190](https://github.com/AstralSightStudios/Canopus/blob/e311190358104c6ae051d7ae0fe5ace09bfcbeed/watchfaces/canopus-installer-prod/xiaomi-band-11/docs/README.md) 和 [cc4eb43](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/watchfaces/canopus-installer-prod/xiaomi-band-11/docs/README.md#L37-L39) 三份归档，都明确 .139 缺少这一目标的 L2 配置。此说明适用于这些开源修订，不能由公开版的超时反推出公开版内部实现。

[上游冷启动设计](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/adr/ADR-CAN-012-pinned-start.md#L79-L84)还说明，.139 缺少用于推进启动状态的后台处理，`QUERY_BOOT` 不支持。不能指望开机自启补足目标握手。这里记录的是上游对开源版的说明，未在模拟器上尝试固化。

[上游模拟器投递说明](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/docs/mirage-emulator.md#L12-L20)已撤销快应用容器方案。旧协议、安装器表盘、设备侧收件箱扫描和模块消息通道都没有提供另一个适用于 .139、可在发送前核实 Supervisor 目标的伴侣入口。没有将本地页面上的目标文字用作投递授权。

[手环 11 蓝牙说明](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/docs/band11-bluetooth-139.md)中的 L2CAP 用于音频与耳机连接，与[承载管理请求的 WearPacket Layer 2](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/docs/canopus-channel-feasibility.md)是不同层次。[普通 IO 安装入口](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/docs/module-installer-io.md)供设备本地的安装器使用，不能取得伴侣在发送前所需的目标应答。[新建实例上的公开版 2.1.0 与 2.1.1 对照](CANOPUS-PUBLIC.md#手环-11-4100139-的版本对照)也没有取得应答。

### 手环 11 4.100.230 旧启动卷升级与开发验证

较早的 Guest Tools 启动卷会改变部分固件中原厂非脚本文件的位置。修复后保留这些文件的地址。以下使用同一原厂实例，未修改 Manager 或设备身份，未改变模块来源验证。升级前后原厂 AP、Guest Tools 运行镜像、设备配置与 Guest Tools 选项的 SHA-256 相同。

1. 新建启用 Guest Tools 和开发初始化的普通版实例。安装 SHA-256 以 `1877d886` 开头的同一份开发表盘，安装确认耗时 8.8 秒。旧启动卷上运行约 20.1 秒后返回 -201，CPC2 超时。
2. 保留失败记录，正常关机。升级到保留非脚本文件地址的宿主和工作进程，同一实例冷启动约 36.6 秒。回读相同的表盘文件，屏幕显示“待更新”。原型返回 `manager_update_pending: true`、`tap: null`。手动按一次“完成更新”后，界面提示“Canopus 已加载，管理器可用。”。CPC2 报告 `xiaomi-band-11-4.100.230`、框架修订 1、`max_l2_payload=2048`，错误码 0，安全模式关闭，模块为空。此次由人工完成更新，未据此传输本地模块。
3. 再次正常关机、开机，约 82.4 秒进入已连接状态。对 Hydration 执行 `develop`，未覆盖已安装表盘。原型核对来源，点击一次安装按钮、额外唤醒一次，收到准确目标。构建 13312 字节的当前固件目标包，部署、启用、激活均有回执。操作合计约 32.8 秒。
4. 首次请求打开模块时，在按过“返回首页”“打开 Canopus”“模块”后熄屏。原型返回错误并保留三次点击。独立查看会话和画面，模块仍为 `active`，界面已回到开发表盘。另一次显式请求约 13.1 秒后进入“喝水记录”。点击“记录一杯”后从 `0 / 6` 变为 `1 / 6`，文件也读到 1。
5. 使用手环 9 Pro 实例构建的原九目标 Meter 包。启用和激活均确认，首次启动计数为 1。独立读取两个模块都为 `active`、`activation_error=0`，CPC2、配对和 Guest Tools 均无错误。

### 手环 11 NFC 版 4.100.230 重新从源码准备

在保留原厂属性地址的新版本中，从新实例开始。指定 Hydration 做关机预构建，开启工具准备。复用既有 Cargo 编译目录，独立获取和校验固定源码归档，为 NFC 版生成独立开发表盘，SHA-256 以 `563808a6` 开头。准备约 28.3 秒，未启动设备、未生成模块文件。

开机约 65.1 秒后，`develop` 经配对安装确认表盘、核对文件、点击一次、额外唤醒两次，CPC2 确认精确目标，错误码 0。在构建出 13312 字节的模块包后，发送前再次读取模块列表超时。保留 44.1 秒的失败回执，没有发送该包。此时屏幕仍为“Canopus 已加载，管理器可用。”。

- 独立查询 CPC2、模块和环境均无应答。应用查询约 7.4 秒后因 SAR 设备无应答失败，表盘读取约 15.0 秒超时，Guest Tools Info 约 3.0 秒超时。查询前后蓝牙仍标为已连接、开机代次 0，最近一帧时间没有变化。
- QMP 显示运行中，未报告固件复位或异常。两次相隔约 18 秒读取 PC 均为 `0x0c810910`。同一现场的板级诊断将该位置对应到原厂 NFC 任务，采样时正在检查空队列。此症状与前述手环 11 NFC 版 4.100.155 出现过的故障相近，不能当作手环 10 的 R03 复现，也不足以确定原因。

保留现场后显式关机。原实例重新开机约 54.4 秒，应用、表盘、Guest Tools Info 均恢复。此时仍有八个表盘，未重装 Manager。重新请求启动开发版，约 18.3 秒、额外唤醒一次后收到匹配的 CPC2 目标，模块列表为空。构建产物与普通版实例生成的包逐字节一致，SHA-256 为 `558658d368bdc1403015b543c9f16169f9ec0ac7a4cf8cb546eeba1e592637ab`。

发送原构建产物后，设备确认安装、启用及激活。首次请求打开模块时有其他图层在前，未自动点击。另行查看时已显示“安装完成”。再次显式请求约 6.9 秒后进入 Hydration，点击后杯数由 0 变成 1，文件读回一致。随后安装同一个九目标 Meter 包，启动计数 1。两个模块均为 `active`、`activation_error=0`，配对服务和 Guest Tools Info 都能读取。

### 手环 10 的 3.1.33 与 R03

既有记录提到重新启动 Manager 前后出现过一次蓝牙已连接，但应用和表盘列表持续超时。此次使用两个独立的 `o66` 原厂实例。每个检查点先观察 `bluetooth`，然后分别请求 `Session::registered_apps` 与 `Session::watchfaces`。另在直接读回 Supervisor 后调换查询顺序。表中计时包含宿主进程启动开销，反映同一共享主机上的单次观察。

| 发行来源 | 操作与检查点 | 应用列表 | 表盘列表 |
|---|---|---|---|
| 公开 2.1.1 | 安装前、首次启动前后、安装 PulsePad、保留激活表盘冷启动及恢复、切回原厂“秩序多功能”表盘后冷启动及恢复，共 12 组 | 12/12，最长 0.652 秒 | 12/12，最长 0.926 秒 |
| 开源 cc4eb43 | 内置伴侣重连、安装 PulsePad 与开发表盘、首次激活、装有 Hydration 的冷启动与恢复，共 8 组已连接检查 | 8/8，最长 2.604 秒 | 8/8，最长 0.421 秒 |

公开版安装前 8 个表盘，安装后 9 个。先观察空应用列表，再安装工程原样构建的 `org.velalab.pulsepad` 版本 1。两次冷启动及其后每个检查点都读回这 1 个应用和 9 个表盘。第一次冷启动约 132 秒，早期出现 QEMU 的 `Timer with delta zero, disabling` 提示，当时蓝牙未连接，固件仍在启动。就绪后实际列表查询正常。第二次冷启动约 55 秒，恢复显式切回 Manager 并确认同一 Supervisor 目标。

开发版实例在安装任何表盘前，首次开发初始化报 `SPP: timed out waiting for HCI command 0x0411`，`status` 中原厂系统已就绪、蓝牙为 `disconnected`，Guest Tools 可用。此时另做两组检查，应用和表盘列表均立即报告内置伴侣未连接。单独执行一次 `device can10dev companion builtin` 后，同一会话读回已连接。以上四次失败不计入表中。

安装 PulsePad 后再准备开发表盘。首次观察首屏遇到不稳定控件，尚未点击，单独核对后重新请求开发运行，得到准确目标和已激活的 Hydration。从 Manager 打开“喝水记录”，按“记录一杯”，画面和控件从 `0 / 8` 变为 `1 / 8`，杯数文件为 1。冷启动约 122 秒，显式恢复约 25 秒。Hydration 依然激活，杯数仍为 1。最后在同一会话切换到原厂表盘并移除开发表盘，再次请求部署时报告缺少开发版，未发送模块。单独查询发现旧模块仍在运行。

可用以下只读测试复核。先在已配对、正在运行的 `can10dev` 实例上安装 PulsePad 与一种来源的 Manager。测试使用 `check-services` 的同一份采样逻辑，要求从同一次开机读到这两个已安装资源，前后蓝牙状态均为已连接。Guest Tools Info 单独记入报告，不影响配对服务的断言。

```sh
cargo test --locked -p velalab-canopus-development live_paired_lists -- --ignored --nocapture
```

在开发版首次激活后、冷启动恢复前、恢复后分别单独运行以上测试。三次均读到一个应用、九个表盘，两端蓝牙均已连接。应用与表盘请求耗时分别为 57/126、79/63、211/180 毫秒。本轮未复现 R03 所述已连接时持续超时，尚不能认定既有问题已解决。

### 手环 10 普通版 3.1.28 与 NFC 版 3.1.28、3.1.33 的 R03 补测

三台独立实例均在正常配对后安装 PulsePad 与开源 Manager。普通版使用含两版目标的现成开发构建，NFC 版从已核对的 `cc4eb43` 源码单独构建。每台调用六次 `check-services`，分别在安装前、安装后、第一次启动 Manager 后、两模块均激活后、冷启动完成时和显式恢复 Manager 后。

| 设备与版本 | 首次启动 Manager | 冷启动系统 | 恢复 Manager | 应用列表最长 | 表盘列表最长 | Guest Tools Info 最长 |
|---|---|---|---|---|---|---|
| 普通版 3.1.28 | 37.9 秒 | 111.8 秒 | 23.0 秒 | 332 毫秒 | 196 毫秒 | 99 毫秒 |
| NFC 版 3.1.28 | 41.5 秒 | 195.7 秒 | 41.0 秒 | 1225 毫秒 | 340 毫秒 | 75 毫秒 |
| NFC 版 3.1.33 | 30.5 秒 | 153.6 秒 | 36.3 秒 | 243 毫秒 | 206 毫秒 | 111 毫秒 |

各次采样首尾均为蓝牙已连接，三类读取均成功。安装前分别读到零个应用、八个表盘，安装后各次均读到一个应用、九个表盘。列表和 Info 计时仅包含 API 调用。未复现已连接时的持续超时。

三台均复用同一份 11 目标 Hydration 与九目标 Meter 包，按“记录一杯”后显示 `1 / 8`。冷启动后显式请求恢复，两模块均为 `active` 且错误码为 0。独立读回杯数仍为 1，Meter 启动计数从 1 增至 2。

NFC 版 3.1.28 从本地缓存的固定源码生成 418185 字节的单目标开发表盘。第一次启动系统约 126.7 秒，初次启动 Manager 与冷启动后恢复各额外唤醒五次。第一次打开 Hydration 时两次遇到熄屏，分别检查到模块列表与模块详情页，按当时页面各另行显式请求一次，最终看到“喝水记录”。这些中断发生在界面操作，应用与表盘查询均成功。

合计普通版 3.1.33 的两组来源及本节三台实例，R03 对照共 38 个已连接检查点，应用和表盘列表各成功 38 次。仍保留普通版 3.1.33 初次开发初始化时的 HCI 超时和未连接观测。

### 手环 10 3.1.33 调整列表时限后的独立复查

Linux x86_64，原厂 `o66@3.1.33`，使用包含 `db1d1da` 的 Release 伴侣与开发样例，空白实例首次配对。使用已准备的工具链和本地缓存。未指定构建目标，关机时 `prepare-project` 按实例 AP 选到 `xiaomi-band-10-3.1.33`。开机后安装 PulsePad，运行 `develop examples/canopus/hydration`，再分别调用 `probe` 和 `open lab_water`。显式停机再开机后，在恢复前先查服务，再调用 `resume developer`、`probe` 和 `open lab_water`，不重装模块。最后正常停机。

下表为七次单独的 `check-services`。每次前后蓝牙均为 connected，开机代次为 0。前四次和后三次分属两个运行会话。首次查询时还没安装应用，冷启动后查到表盘不代表 Supervisor 已经响应。

| 观察时机 | 应用 / 表盘个数 | 应用列表 ms | 表盘列表 ms | Guest Info ms |
|---|---|---:|---:|---:|
| 新实例连接 | 0 / 8 | 29 | 25 | 65 |
| 安装 PulsePad 后 | 1 / 8 | 16 | 19 | 71 |
| 部署并激活 Hydration 后 | 1 / 9 | 17 | 19 | 66 |
| 首次打开喝水记录后 | 1 / 9 | 23 | 17 | 75 |
| 冷启动后、恢复前 | 1 / 9 | 39 | 33 | 4 |
| 显式恢复后 | 1 / 9 | 20 | 22 | 45 |
| 再次打开喝水记录后 | 1 / 9 | 26 | 44 | 38 |

两次 Supervisor 的完整目标均与 AP 匹配，`lab_water` 版本 1 均为 enabled、active，激活错误为 0。两次都到达“喝水记录”。本组 7 次查询独立于此前 38 个检查点，没有重现 R03。仍不能据此排除其他时序下的服务无响应。

### 手环 11 NFC 的 4.100.155 与已连接时的持续超时

`q66nfc@4.100.155` 出现过与 R03 表象相似的超时。这是另一台设备，发生在开源开发版首次安装时，不能计作手环 10 再次激活时的复现。

原厂实例已配对，使用 `cc4eb43` 单目标开发版。新表盘安装已确认。首次运行按一次“安装 Canopus”后，屏幕观察期间唤醒超时。主机仍报告原来的会话、开机代次 0、`ready` 和 `connected`。手动查看屏幕也无法唤醒。两次通过独立命令观察，随后使用上述 `check-services` 保留同一次采样前后的状态。

| 阶段 | 应用列表 | 表盘列表 | 其他观察 |
|---|---|---|---|
| 安装表盘前 | 0 个，0.131 秒 | 6 个，0.422 秒 | 已连接 |
| 首次唤醒超时后 | 12.073 秒超时 | 15.191 秒超时 | Guest Tools Info、CPC2 信息超时，模块查询返回 `Response channel closed` |
| 同一会话再次观察 | 10.056 秒超时 | 9.617 秒超时 | 两项均报告 `timed out waiting for RFCOMM credits`，Guest Tools Info 也超时 |
| 同一会话 `check-services` | 10288 毫秒超时 | 9856 毫秒超时 | 两项仍等待 RFCOMM 额度，Guest Tools Info 3058 毫秒超时，前后均为已连接 |
| 显式冷启动后 `check-services` | 0 个，150 毫秒 | 7 个，212 毫秒 | 读到开发表盘，Guest Tools Info 40 毫秒成功，Manager 首页显示“未安装” |
| 另行启动 Manager 后 `check-services` | 0 个，43 毫秒 | 7 个，183 毫秒 | 读到开发表盘，Guest Tools Info 7 毫秒成功 |

表中秒数包含各独立命令的运行开销，毫秒数只计每次 API 调用。故障时约四分钟内最后一帧时间未变化，QMP 仍报告运行中，未观察到固件复位。宿主能读状态和故障记录，独立正常停止约一秒后退出。保留日志后另行开机约 69 秒。未确定无响应的根因，也没有把冷启动加入默认流程。

在第二次开机中，显式请求运行 Manager 后约 13 秒收到匹配的 CPC2 应答。安装同一份 11 目标 Hydration 包后按“记录一杯”，控件树从 `0 / 6` 到 `1 / 6`，文件为 1。继续安装九目标 Meter 包，两个模块均已激活，`starts` 为 1。

### 手环 10 Pro 的 3.101.036 和 3.101.043

两个 `p67` 开发实例分别安装同一开发表盘。两个 Supervisor 都报告与各自原厂 AP 相符的完整目标、框架修订 1、`max_l2_payload=2048`，安全模式关闭。两次无显式目标的 Hydration 构建各生成自己的单目标包，均为 13824 字节。显式指定两个目标得到同一份 22528 字节的多目标包，SHA-256 均为 `254aa07662ef3036756cd59e324d5df19bbd6b872a96b29347742702facd40df`。每个固件对应的 ELF 和 CMI2 与各自单目标包一致。两个固件使用 Meter 默认的 `portable` 清单构建时均被 SDK 目标检查阻止。

- 3.101.043 安装、启用和激活上述 Hydration 多目标包后，打开界面显示 `0 / 7`。第一次请求 70 毫秒点按后，文字未变化，杯数文件不存在。保留记录，待设备返回表盘后再次从 Manager 打开界面，明确按一次 240 毫秒。截图和控件树均显示 `1 / 7`，文件为 1。该次尝试不足以推断触摸时长与结果之间的因果关系。
- 3.101.036 部署完全相同的 Hydration 包时，收到 `Canopus command 26 returned Disallowed`。独立查询时模块列表、资源与收件箱均为空。上游固定版本的[资源接收](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/manager/service/canopus_supervisor_upload.c)处理第 26 号命令时要求目标实现目录删除等操作。该目标生成配置未提供 `CANOPUS_SUP_NUTTX_RMDIR`，[平台适配](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/manager/service/canopus_supervisor_platform.c)中的 `dir_remove` 为空。
- 3.101.036 单独选择 [Counter](../examples/canopus/counter/) 工程，通过相同的配对服务部署 15872 字节的双目标包。两个目标各自带有独立 ELF 和 CMI2，均无外置资源。开机启用与本次激活均已确认。进入“训练计数”，按“完成一组”，从 `00` 到 `01`，Guest Tools 读回 `sets` 为 1。关机、开机约 43 秒，显式恢复约 31 秒，模块又为 `active`，重新打开仍显示 `01`。按“重新计数”后，界面和文件都回到 0。

`resolve` 与开发表盘信息会提示该固定修订的资源限制。对原型从已校验源码构建的 `cc4eb43`，部署前读取包中当前目标的实际资源列表，若非空则提前停止。不临时删除资源或改换目标。通过 `--resources` 导入的开发版无法证明源码修订，只展示固定修订说明，实际支持情况由提供方和配对服务确认。下面的构建测试对两个版本和 Hydration、Counter、Meter 三个工程分别复核。

```sh
cargo test --locked -p velalab-canopus-development pro_resource_capability -- --ignored
```

#### 为手环 10 Pro 显式选择 Meter 的目标清单

按[上游 SDK 的入口约定](https://github.com/AstralSightStudios/Canopus/blob/cc4eb43b01703b385cd4be1e2dfe7f34fb1d57f2/sdk/c/canopus_module_entry.h#L6-L20)，同一份 C 源码可以使用 `CANOPUS_MODULE_ENTRY` 适配两种加载器。手环 10 Pro 使用系统自带的 modlib，需要为各固件独立编译。这里显式选用 [Canopus.pro.toml](../examples/canopus/meter/Canopus.pro.toml)。工程目录或原始 `Canopus.toml` 仍选择 `portable`。下列命令假定已创建 `pro36` 实例，第二步在开机配对并确认 Guest Tools 后执行。

```sh
meter=examples/canopus/meter/Canopus.pro.toml
pair=xiaomi-band-10-pro-3.101.036,xiaomi-band-10-pro-3.101.043
velalab device pro36 canopus dev prepare-project "$meter" --prepare-tools
velalab device pro36 canopus dev develop "$meter" --target "$pair" --output out/pro
```

两台独立实例分别用已缓存的 `cc4eb43` 源码构建当前固件的开发表盘。3.101.036 的表盘为 586352 字节，3.101.043 为 593026 字节。两台开机后均由 `develop` 安装开发表盘，在屏幕上按一次安装按钮并额外唤醒三次。截图均显示“安装完成”。收到各自的 CPC2 精确目标后才开始构建模块。

显式选择两个目标，在两台上都生成相同的 12800 字节包，SHA-256 为 `68cf5931673def5370d85abeab200d4f532cfcd06c3a161092e15208f81a4e72`。独立用 VelaLab 构建和 `inspect` 验证，两个 ELF 和两份 CMI2 各不相同，两个资源列表均为空。省略 `--target` 单独执行 `build` 时，按运行中的 Supervisor 选择本机固件，两份单目标包均为 7680 字节，对应 ELF、CMI2 与双目标包中的一致。用默认清单重新构建[九目标 portable 包](#跨机型多目标包)，与改动前的包逐字节相同。

两版均确认 `lab_meter` 的开机启用和本次激活，首次读回 `starts` 为 1。手动关机再开机后，显式执行 `resume developer`。两台的会话都已变化，Supervisor 目标各自保持一致。独立查询均为 `active`、激活错误码 0，读回次数为 2。每台在首次安装前、激活后、冷启动后和显式恢复后各做一次 `check-services`，八组读取均成功，应用数保持为零，表盘数从十一个增至十二个。另选 Meter 的默认清单，两版均在构建前明确报告不支持该目标。

下表为各次操作在共享主机上的耗时，单位为秒。“准备”从本地缓存源码构建开发表盘。“首次运行”包括表盘安装、启动、模块构建与激活。冷启动与恢复分开计时。

| 固件 | 准备 | 首次开机 | 首次运行 | 冷启动 | 恢复 |
|---|---:|---:|---:|---:|---:|
| 3.101.036 | 25.6 | 66.2 | 43.6 | 32.2 | 23.0 |
| 3.101.043 | 34.5 | 69.6 | 45.3 | 15.6 | 23.7 |

在 3.101.036 冷启动恢复后，继续显式选择原始 Hydration 双目标包。原型确认当前开源开发版来源和目标，检查出 `goal.txt`（2 字节）及 `i18n.bin`（368 字节）后报告未发送。独立查询仍只有已激活的 Meter，收件箱中只有 `lab_meter.ko` 与 `lab_meter.cmi`，外置资源列表为空。与此前设备实际返回的第 26 号命令错误分开记录。

### 跨机型多目标包

```sh
cargo test --locked -p velalab-canopus-development cross_family_packages -- --ignored
```

该构建测试用固定 SDK 在全部 11 个候选目标上构建 Hydration，在支持 `portable` 的 9 个目标上构建 Meter。前者逐固件生成 ELF，后者只有一份 `artifacts/abi-2-thumbv8m/module.elf`。两者每个固件的 CMI2 都独立，固件 SHA-256 与设备索引一致。构建通过不代表设备能接收、加载或运行该包。

以下实测共用同一份 Meter 多目标包。它由手环 9 Pro 实例选择构建，额外指定手环 10 的两个目标、手环 11 的六个目标。文件 19456 字节，SHA-256 为 `3118b2887406cf6fdcaff6174eb3ab0c1428a579bad44efbfdcb2c0306635bed`。所有“已激活”均以本次开机的模块列表中 `active`、`activation_error=0` 为准。首次激活后均通过独立文件读取核实 `starts` 为 1。

- 手环 9 Pro `n67@3.1.190` 从实例创建到配对约 198 秒。开发表盘在安装页额外唤醒 10 次，包含首次安装与模块运行的开发操作约 107 秒。默认构建的 Hydration 单目标包 11776 字节，激活后“记录一杯”使控件树、画面从 `0 / 8` 变成 `1 / 8`，杯数文件为 1。再部署 Meter，两模块均已激活。从 Hydration 页面请求打开 Meter 时，因前台页面不匹配而未点击。手动返回模块列表后请求打开 Meter，进入所选模块详情，提示没有“打开界面”入口。
- 手环 10 NFC `o66nfc@3.1.28` 使用 `xmb10nfc`，选择 `xiaomi-band-10-3.1.28`。Hydration 双目标包 18944 字节，包含 3.1.28 和 3.1.33。约 64 秒完成开发运行，额外唤醒三次。打开“喝水记录”后，第一次计划点按时屏幕已灭，未执行。另一次调用旧宿主未识别新固件，同样未触达设备。使用配套宿主重新确认前台及开机代次，明确按一次后由 `0 / 8` 变成 `1 / 8`，文件为 1。再安装相同的 Meter 包，独立查询两个模块均已激活。

## 解冻后的接口建议

本原型只供工作区内复核。建议本地维护者按以下边界接入，不为普通实例添加启动时依赖。

| 边界 | 输入和输出 | 独立失败与约束 |
|---|---|---|
| 解析实例目标 | 只读实例。返回板型、地区、原厂 AP 哈希、完整目标与支持的资源来源 | 允许关机。区分地区未支持、未收录固件和哈希不符 |
| 获取 Manager | 显式选择公开清单修订或开发源码修订。返回路径、摘要、来源、命中缓存与否 | 未提供开发版构建工具时报告缺项。更新清单不改既有实例或项目 |
| 已安装表盘核对 | 指定来源后读取配对列表与设备文件。保留 ID、版本、当前状态和可读的摘要 | 与安装、运行回执分开，读取中断时保留已有证据 |
| 安装与启动 | 安装仅需要配对通道。单独启动指定来源，自动点击时还需 Guest Tools | 返回原始表盘回执、核对结果、唤醒、点击、开机代次、服务报告及需用户处理的情况。不得默认重启 |
| 为会话构建 | 工程配置、会话、可选 SDK 与目标列表。返回实际选择和每个产物 | 按完整目标和固件哈希核对。安装的 SDK 与项目选择独立。另报所选 Manager 修订的已知资源传输限制 |
| 首次开发运行 | 工作区编排现有操作。分阶段保留准备、安装、启用、激活及独立状态读回 | 单独指定是否准备缺少的 SDK 和工具，只接收可信开发来源。已有模块的更新、回滚和卸载保留为独立操作 |
| 打开界面 | 独立选择已激活的模块。返回启动记录、点击结果、可见标题和未能定位的原因 | 简体中文开发版需 Guest Tools。遇遮挡、无界面模块或不可见行需手动确认，不自动滚动或操作模块内容 |
| 扫描 | 明确请求一次收件箱扫描，返回设备原始完成或拒绝结果 | 与查询分开。旧版可能修改模块状态，新版可能不支持。传输结果未知时不自动补发 |

公开接口、CLI 与 MCP 接入前还需决定如何证明当前 Supervisor 的分发来源。仅有 `target_id` 和框架修订不足以识别发行渠道。上游如提供明确的来源与能力字段，应优先使用。当前启动记录不适用于跨宿主或多客户端授权。
