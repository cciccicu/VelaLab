# VelaLab Rust 表盘编译器

从 [VelaLab VWF（`.vwf`）](../../docs/WATCHFACE-SOURCE.md)、EasyFace `.fprj`、Vela 表盘 `manifest.xml` 或 GMF `wfDef.json` 生成小米 Vela 表盘。在 Linux、Windows 上共用同一个 Rust 库。生成表盘不需要运行 Windows 编译器、模拟器、Python 或外部图片转换工具。VelaLab 仍可在 Windows 显式选择 EasyFace。

日常开发用[主 CLI](../../docs/CLI.md#表盘素材与-lvgl-图片)的 `velalab build`、`inspect`、`unpack`、`watchface` 和 `lvgl`。下面的 `velalab-watchface` 只供编译器开发和独立验证，需从源码单独构建，不随 VelaLab 安装。

## 先做一个能运行的表盘

以下命令从 VelaLab 工程根目录执行，Rust 1.95 或更新版本。先编译手环 10 的 Mint 自定义字体时钟。下载工程时保留 `fonts` 和 `images`。

```sh
cargo build --locked --release -p velalab-watchface
wf=target/release/velalab-watchface
"$wf" targets --project examples/watchface/mint/Mint.vwf
"$wf" compile --target xmb10 -p examples/watchface/mint/Mint.vwf \
  --id 921736407 -o output/Mint.face
"$wf" inspect --details output/Mint.face
"$wf" unpack output/Mint.face -o output/mint-files
```

VelaLab 主命令使用相同的 Rust 库，可读取工程目录中的 `velalab.json`。`--output` 指定产物目录。

```sh
bin/velalab targets watchface
bin/velalab build examples/watchface/mint --output output/host
bin/velalab inspect output/host/Mint.face
```

新建工程时，在准备好的目录中执行 `velalab init watchface --target xmb11`。它会生成 `main.vwf` 和预览图。源码包含安装 ID、动态时钟和息屏，`velalab.json` 只记录类型和默认目标。省略目标时默认使用 `xmb10`。之后在该目录运行 `velalab build` 即可，`--target` 和 `--id` 可临时覆盖默认值。同一目录可以有多份独立的 `.vwf`，请指定要构建的文件，如 `velalab build Sky.vwf`。默认产物为 `dist/Sky.face`。Windows 上可用 `velalab toolchain install easyface --from <目录>` [导入 EasyFace](../../docs/CLI.md#easyface)。导入后，编译 `.fprj` 时加 `--compiler easyface` 即可。

在 Windows 上可使用 `target\release\velalab-watchface.exe`。设置过 `CARGO_TARGET_DIR` 时相应调整路径。解包目录需要是新目录。查看 `manifest.json` 可定位预览、页面、控件、资源编号、帧和文件偏移。解包不还原原始工程。`inspect` 检查结构，不能代替设备安装和动态验证。

- `--target` 是 [资源 ID](PROFILES.md)，例如 `xmb11`。`DeviceType` 是 EasyFace 的创作格式。相同尺寸的设备可能有不同能力。
- `--id` 是用来安装的 1 至 12 位十进制字符串，保留开头的零。为自己的作品选择不冲突的 ID。发布更新时保持同一 ID，并增大 `version`（FPRJ 的 `v:version`）。更换格式时也要核对新旧版本号。
- 独立编译器只有 `.fprj` 能省略 `--target`。`compile_for_target` 会额外验证机型。当同一种工程格式所涵盖的设备支持情况不同，使用有差异的功能时须指定资源 ID。`target_capabilities` 和 `targets` 返回编译选项。
- `compile --output-dir 路径` 可一次生成同名表盘和字节相同的 `resource.bin`。这两个文件都不包含商店资料。打包、安装、切换表盘和重启设备是独立操作。

## 从项目开始

| 示例 | 可直接使用的目标 | 可以修改的内容 |
|---|---|---|
| [Mint](../../examples/watchface/mint/Mint.vwf)、[Layers](../../examples/watchface/layers/Layers.vwf) | 全部 18 个 | 本地字体和息屏、圆屏表底、原生秒值与 Lua 计数混排（Lua 限 xmb10） |
| [Solstice](../../examples/watchface/solstice/Solstice.vwf) | 全部 18 个 | 用内联及外部 SVG 画山景，位图数字和封面复用路径，按画布重排。低电变色，底部显示可选城市或步数 |
| [Transit](../../examples/watchface/transit/Transit.vwf) | 全部 18 个 | 只需一个文件。内联城市、列车和自绘数字，列车在桥后驶过。构建时指定 `--target` |
| [Flight](../../examples/watchface/flight/Flight.vwf) | 全部 18 个 | 从外部 SVG 选取飞机和图标，复用航线按秒着色，飞机沿切线转向并穿过云层。封面固定取样 |
| [Regatta](../../examples/watchface/regatta/Regatta.vwf) | 全部 18 个 | 复用帆船表盘、时针与分针的图形。封面固定角度，亮屏按秒点亮外圈刻度，息屏保留时标和原生指针 |
| [Deck](../../examples/watchface/deck/Deck.vwf) | 全部 18 个 | 磁带标签和时间按机型换色，双卷轴按秒转动。日期、倒计时、步数和设置各有入口 |
| [Pace](../../examples/watchface/pace/Pace.vwf) | 全部 18 个 | 封面和主屏复用命名内联 SVG，按步数进度移动游标。编译期纵排、变长读数与目标。可选恢复时长，点鞋子打开室内跑步或运动列表 |
| [Pocket](../../examples/watchface/pocket/Pocket.vwf) | 全部 18 个 | 原生时钟、单个脚本内的三个视图、按能力打开独立脚本页。两款 REDMI Watch 5 改用原生读数 |
| [Sky](../../examples/watchface/sky/Sky.vwf) | 全部 18 个 | 双样式共用布局、按画布选择素材、实时秒数与计时入口 |
| [Orbit](../../examples/watchface/orbit/Orbit.vwf) | xmb8p、xmb9p、xmb10p | 封面复用指针、仪表和双进度。主屏另有数字、状态图、动画和倒计时跳转 |
| [Shift](../../examples/watchface/shift/Shift.vwf) | xmb10p | 多样式、配色、位置、条件与自选卡片 |
| [Duo](../../examples/watchface/duo/Duo.vwf) | 支持 `linked_options` 的 6 个目标 | 亮屏与息屏同步编辑 |
| [Skies](../../examples/watchface/skies/Skies.vwf) | xmb10、xmb11 含 NFC、xmws5、xmws541 | 世界时间、斜排时钟、天气日夜图标与缺失状态 |
| [Relay](../../examples/watchface/relay/wfDef.json) | xmb11 | GMF 嵌套、动效、点击和编辑 |
| [Trail](../../examples/watchface/trail/resources/manifest.xml) | xmb11 含 NFC | Vela XML 运动参数、快应用、可点布局和息屏 |
| [Metro](../../examples/watchface/metro/resources/manifest.xml) | xmb11 含 NFC | 两个样式及息屏、配色、组件位置、计时或电量、快捷方式与动画 |
| [Journal](../../examples/watchface/journal/Journal.fprj) | xmb10、xmb11 含 NFC | 实时英文星期弧线、时间、农历与公历轮播、步数 |
| [Kite](../../examples/watchface/kite/Kite.fprj) | xmb10p | Lua 秒表、分段记录、独立息屏时钟与共用图片 |
| [Drift](../../examples/watchface/drift/Drift.fprj) | xmws541 | Rive 矢量动效、系统时间、电量、计时器按钮 |
| [Pulse](../../examples/watchface/pulse/Pulse.fprj) | xmb10、xmb11 含 NFC | 基础 Lua 计数器 |

表中列的是可构建的目标。[工程对照脚本](fixtures/README.md#对照工程构建和独立编译)按工程声明查候选目标，再逐个实际构建。与图形曲线相关的 Trail 是另一份 [VWF 用例](fixtures/trail.xml)。

```sh
"$wf" compile -p examples/watchface/metro/resources/manifest.xml --target xmb11 \
  --id 009217364465 --output-dir output/Metro
"$wf" compile -p examples/watchface/kite/Kite.fprj --target xmb10p \
  --id 009217364412 -o output/Kite.face
"$wf" compile -p examples/watchface/drift/Drift.fprj --target xmws541 \
  --id 009217364428 -o output/Drift.face
"$wf" sources --pretty
"$wf" sources --target xmws5 --pretty
"$wf" workouts --target xmb11 --pretty
```

[Meridian](examples/meridian.rs) 能根据工程编号生成对应画布的完整示例。另有 [Orbit](examples/orbit.rs) 指针表盘生成器、[Relay](examples/relay.rs) 和 [Prism](examples/prism.rs) 多样式工程。后两项需提供本机有权使用的粗体 TTF。生成器要求新建目录。

```sh
cargo run --locked -p velalab-watchface --example meridian -- output/sunset 565 00170620
cargo run --locked -p velalab-watchface --example orbit -- output/orbit 00170621
cargo run --locked -p velalab-watchface --example prism -- output/prism xmb10p /path/to/Bold.ttf
```

## 在 Rust 中调用

```rust
use anyhow::{Result, ensure};
use std::path::{Path, PathBuf};
use velalab_watchface::{CompileRequest, compile_for_target, inspect, resolve_target};

fn build(source: &Path, output: PathBuf, id: String, resource: &str) -> Result<()> {
    let request = CompileRequest {
        project: std::path::absolute(source)?,
        output,
        watchface_id: id,
    };
    let artifact = compile_for_target(&request, resolve_target(resource)?)?;
    let info = inspect(&artifact.path)?;
    ensure!(info.watchface_id == request.watchface_id && info.bytes == artifact.bytes);
    Ok(())
}
```

工程路径应为绝对路径。输出 `.face` 或 `resource.bin`，写入前先回读校验，成功才替换目标。`EntryFormat::detect` 按扩展名或约定文件名识别。`validate_project` 检查工程声明并返回工程根目录，`project_targets` 筛选可选目标，构建时再处理控件和资源。`project_device_type` 只读取 EasyFace 声明。未指定资源目标的 `.fprj` 可以调用 `compile`。`CompileArtifact` 返回原始 `device_type`（只有 .fprj 有）、资源 `target`、安装 ID、版本、字节数和路径。成品没有原工程型号字段，`inspect` 不推测原始设备。

## 创作约定

- [设备与格式](PROFILES.md) 列出画布、预览、机型限制和实测边界。
- [VWF 源码指南](../../docs/WATCHFACE-SOURCE.md) 说明内置源码、样式表、组件、数据绑定及交互。
- [控件和资源](AUTHORING.md) 说明 FPRJ、Vela XML、GMF 入口、实时文字与数据、动画、主题、点击和 Lua。
- [二进制说明](FORMAT.md) 记录表盘、LVGL 图片与分发容器的校验约定。
- 独立程序 `velalab-watchface` 成功向 stdout 写 JSON。业务错误向 stderr 写 JSON，退出码为 1，参数错误为 2。库返回 `anyhow::Result`。主命令 `velalab` 默认输出文本，脚本可加 `--json`。

### 检查和解包

`targets`、`inspect` 和 `lvgl` 的默认结果与主命令的 JSON 摘要对应。加 `--details` 分别查看完整设备能力、表盘清单或图片编码参数与批量文件列表。`--pretty` 只改变 JSON 缩进。独立编译器的 `compile` 保留单文件或双文件的编译回执。

以下命令假设已将程序放入 `PATH`。`inspect` 读取并校验整个文件。`--details` 提供目录、偏移、长度、控件属性、来源编号和引用目标。常规格式的 `unpack` 写出同样的 `manifest.json`、`preview.png`、`normal/images/0000.png`、`normal/atlases/0000/000.png`、`app/…` 及对应的息屏或主题资源。具体路径见清单。解包保留 Lua 字节。RGB565 等有损格式输出按记录还原的 RGBA。不会虚构原工程的文件名或已丢弃的图层。

```sh
velalab-watchface inspect watch.mwz --package --details --pretty
velalab-watchface unpack watch.mwz --package -o distribution
```

`--package` 显式选择 ZIP 分发层。`inspect --package` 返回表盘 ID、版本、路径和包大小，追加 `--details` 后展开 `package` 和 `runtime` 两部分。解包时会保存内层 `resource.bin`。只支持[已识别的有限布局](FORMAT.md#分发容器)，不验证商店许可、签名或安装资格，不生成分发包。

### 字形与 LVGL 图片

```sh
velalab-watchface glyphs ./MyDigits.ttf --size 48 --color FFD061FF -o images/clock
velalab-watchface lvgl encode assets/frames -f i8 -o app/images/frames
velalab-watchface lvgl encode assets/alpha.png --target xmb9 -o app/native.bin
velalab-watchface lvgl encode assets/alpha.png --v9 -f argb8888 --lz4 -o app/v9.bin
velalab-watchface lvgl encode assets/alpha.png -f i8 --helper-palette -o app/images/alpha.bin
velalab-watchface lvgl encode assets/alpha.png -f i8 --rle -o app/images/alpha.rle
velalab-watchface lvgl inspect app/images/alpha.bin
velalab-watchface lvgl transcode app/images/alpha.rle -o expanded.bin
velalab-watchface lvgl transcode expanded.bin -o packed.rle
velalab-watchface lvgl decode packed.rle -o check.png
```

`glyphs` 使用自己有权使用的 TTF 或 OTF 轮廓字体。默认字符 `0123456789-`，可通过 `--chars` 指定顺序。输出等宽、共基线的透明 PNG，JSON 中的 `bitmap_list` 可在输出位于 `images/` 下时直接用于数字控件。

```xml
<Widget Shape="32" Name="minute" X="120" Y="110" Digits="2"
  Alignment="1" Spacing="1" Blanking="0" Value_Src="1011"
  BitmapList="clock/000.png|clock/001.png|clock/002.png|clock/003.png|clock/004.png|clock/005.png|clock/006.png|clock/007.png|clock/008.png|clock/009.png|clock/010.png"/>
```

`lvgl encode` 对目录递归处理 PNG、JPEG 和 BMP，保持相对子目录。目标须为新目录，单文件须给出完整扩展名。默认 I8，`-f auto` 按颜色数选索引位深，`--helper-palette` 可选择 Helper 的 Pillow 量化规则，运行仍只需 Rust 二进制。`transcode` 在 I8 的 `.bin` 与 `.rle` 间转换，保留索引和未使用的色表项。通过 RGBA PNG 重编码可能重新分配色表。

## 验证与边界

[本轮验证](../../docs/WATCHFACE-VALIDATION.md)列出原厂固件上的真实运行结果和限制。GMF 指针、动态数字组和点击区域的输入说明见[工程格式](AUTHORING.md#gmf-wfdefjson)。[实测记录](../../docs/WATCHFACE.md)包含 Watch S3 和小米手环 11 的工程来源、编译命令及原厂固件上的画面与交互结果。

```sh
cargo test --locked -p velalab-watchface
cargo clippy --locked -p velalab-watchface --all-targets -- -D warnings
cargo fmt -p velalab-watchface -- --check
```

普通测试自建数据。使用外部样本集时可另行设置 `VELALAB_FACE_FIXTURES` 为包含 `index.json`、`pairs/` 和 `helper-release/` 的目录，再执行 `cargo test --locked -p velalab-watchface --test reference -- --ignored --nocapture`。这两项测试单独验证原始文件、发布规则以及仅从源 PNG 重建 Helper。构建和默认测试均不需要该目录。

[THIRD_PARTY.md](THIRD_PARTY.md) 列出依赖和算法来源。
