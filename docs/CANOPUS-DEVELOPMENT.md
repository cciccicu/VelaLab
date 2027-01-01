# 在原厂固件上开发 Canopus 模块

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

大陆版 REDMI Watch 6 的 3.100.031 固件只适配固定开源开发版，表盘键为 `xmrw6`，目标为 `redmi-watch-6-3.100.031`。在开发版运行的 Meter 与 Hydration 单独统计，公开 2.1.1 清单中没有相应资源。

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
- 唤醒后的首次控件观察最多等待 60 秒。仅在页面前进并成功发出新的点击后，才为下一次切页重新给出最多 60 秒的观察时间。所有观察以首次开始后的 180 秒为最晚截止点。时钟刷新、按钮按下态或相同页面的重复观测不会延长时间。超时后请核对当前页面，再决定是否重新请求打开模块。

## 开发版与公开版的固件支持

下表来自 Linux x86_64 原厂固件模拟器，使用 SDK `0.2.1+cc4eb43`。开发版列出已激活的本地模块。公开 Manager 2.1.1 仅核对环境和服务。破折号表示未单独验证该组合。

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
