# 工程与工具选择

## 最小目标清单

```toml
schema = 1

[module]
id = "lab_taps"
version = "0.1.0"
version_code = 1
kind = "target"
language = "c"
lifecycle = "removable"
canopus_abi = "2"

[build]
sources = ["src/lab_taps.c"]

[targets]
include = ["xiaomi-band-10-3.1.33"]
```

- `id` 正则为 `^[a-z][a-z0-9_]{0,15}$`。复制工程时一起核对 C 描述符、Rust 导出的 `module_id`、版本、翻译、资源和操作命令。模块展示版本与安装版本码分开，更新递增 `version_code`。
- `velalab.json` 只保存宿主选择，例如 `{"type":"canopus","target":"xiaomi-band-10-3.1.33"}`。可设置 `sdk` 或 `sdkPath`。CLI 的 `--target` 临时选目标，它必须在工程声明及 SDK 支持范围中。
- 目录默认选主清单。`velalab build Canopus.pro.toml --target xiaomi-band-10-pro-3.101.036` 明确选另一变体。只改目标名不能改变模块种类或填补缺少的接口。
- `target` 为每个入选固件构建对应 ELF。`portable` 复用可移植 ELF，每个固件仍有对应回执。初始化省略目标会生成 portable 工程。portable 并不意味着任意固件能加载，需完整 SDK 做范围检查。当前手环 10 Pro 用 `target`。
- 跨版本包的例子为 `velalab build . --target xiaomi-band-11-4.100.179,xiaomi-band-11-4.100.211`。先把两项加入 `targets.include`。用 `velalab inspect 文件.canopus` 列出全部目标。脚本需要逐个读取包内产物时，用 `velalab inspect 文件.canopus --details --json` 读取 `artifacts`。某个版本实测成功只说明这一个版本。

## SDK 与宿主

按实际工程确定来源和版本。显式工具目录 `--tool-path` 指向有 `sdk/sdk.toml`、`sdk/c`、`targets` 的 SDK 根。已有 `CANOPUS_ROOT` 时检查是否选中了外部 SDK。受管版可用 `velalab toolchain list` 查看。安装可写 `velalab toolchain install canopus@0.2.1+cc4eb43 --language rust`，构建时 `--tool-version 0.2.1+cc4eb43`。示例版本和现场 SDK 要分清。

C 需要 Clang 与 LLD。Rust 还使用 Cargo、rustc、llvm-ar 及 `thumbv8m.main-none-eabi`。工具位置可显式用 `CC LD AR CARGO RUSTC`。遇到命令缺失先看 `toolchain check --project .` 输出。工程的 `build.rs` 会执行，按项目既有依赖处理。只读包信息不需要 SDK。

## C、资源和多语言

以下是替换或新增表的片段。同一 TOML 表只声明一次。

```toml
[build]
sources = ["src/page.c", "src/tally.c"]
include_dirs = ["include files"]
defines = ["LIMIT=99"]

[resources]
files = ["assets/goal.txt"]

[resources.targets]
"xiaomi-band-11-4.100.179" = ["assets/band11/goal.txt"]
```

按需要调整 `targets.include`。带点号的目标 ID 必须引号包住。资源清单写来源路径，按有效包内文件名读取，例如 `goal.txt`。同名目标资源要在 `inspect` 核实实际选择，不能把多个同名文件当成不同的运行路径。部分开发环境接受纯 ELF 但拒绝资源传输，先检查设备返回的具体阶段和结果。

`i18n/zh-CN.toml`、`i18n/en-US.toml` 等用相同的键，例如 `TITLE = "计分"`。C 由 `canopus_strings.h` 提供 `STR_TITLE`，使用 `canopus_i18n_tr(ctx, STR_TITLE)`。Rust 保留模板 `include!(env!("CANOPUS_STRINGS_RS"));` 和 `canopus_runtime::i18n`。译文长度以 UTF-8 字节计算。不要手写、复制或提交生成的数字索引。

## Rust 和混合构建

Rust 清单使用 `language = "rust"`、`sources = ["Cargo.toml"]`，Cargo 库写 `crate-type = ["staticlib"]`。保留模板的 `device` feature、与 SDK 对应的 `canopus-abi` 和 `canopus-runtime`。VelaLab 注入临时依赖路径，宿主 Cargo 单跑的解析结果可能不同。

混合变体可在清单顶层、`[module]` 前写 `features = ["native-score"]`，Cargo 的 `[features]` 增加 `native-score = []`。在 `build.rs` 通过 `CARGO_FEATURE_NATIVE_SCORE` 判断是否编译 C。读取 Cargo `TARGET`，将点和短横线换为下划线，再用 `CC_<target>`、`CFLAGS_<target>`、`AR_<target>` 构建目标库到 `OUT_DIR`。仅在启用该 feature 时声明相应 FFI 符号。不要让宿主编译器默认架构混入目标包。

源码树中 `examples/canopus/meter` 演示 portable 与目标变体，`counter` 演示无外置资源，`hydration` 演示翻译和目标资源，`rally` 演示 Rust 和 C 混编。SDK 自身的 `templates/` 及 `sdk/c/*.h` 是当前版本签名的依据。
