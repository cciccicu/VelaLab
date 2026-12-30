# 表盘编译器验证

## VWF 图稿、交互和读数

本轮从 `d94e008` 开始。选用原厂固件模拟器，在 [SVG 作品](WATCHFACE-SVG.md)里核对逐秒轨迹、跨日、息屏与点击，在 [Pocket](WATCHFACE-FIRMWARE.md#pocket-的三个视图与独立指南页)里区分脚本内切页和独立入口，在[运动记录](WATCHFACE-ACTIVITY.md)里核对表盘、系统页和固件日志。没有实体设备结果。

在仓库根目录按 [Linux 构建说明](BUILD.md#linux)准备环境。以下使用已有的 QEMU 和依赖。Windows 目标检查需要先安装对应 Rust target。

```bash
bash scripts/build-linux.sh --release --guest --rust-only
packages=(-p velalab-watchface -p velalab-images -p velalab-project -p velalab-cli)
cargo fmt "${packages[@]}" -- --check
cargo clippy --locked -p velalab-watchface --all-targets -- -D warnings
cargo test --locked -p velalab-watchface
cargo test --locked --release -p velalab-images -p velalab-project -p velalab-cli
cargo check --locked --target x86_64-pc-windows-msvc "${packages[@]}" --all-targets
cargo build --locked -p velalab-watchface --bin velalab-watchface
wf=${CARGO_TARGET_DIR:-target}/debug/velalab-watchface
d=$(bash compilers/watchface/fixtures/prepare.sh)
python3 compilers/watchface/fixtures/check.py "$wf" "$d"
python3 compilers/watchface/fixtures/projects.py bin/velalab "$wf"
```

- [记录检查](../compilers/watchface/fixtures/README.md#用当前编译器离线复查)在 18 个目标上有 540 组通过、63 组按预期拒绝。包含同一目标 `xmb9p` 的两种固件声明。检查成功时回读资源，拒绝时核对原因和输出目录。
- [工程检查](../compilers/watchface/fixtures/README.md#对照工程构建和独立编译)比较两条入口。21 份示例有 211 个组合逐字节相同。Drift 在 3 个布局匹配、缺少 Rive 的候选上得到预期诊断。另有 18 个新建模板，以及在同一目录互换内联与外部图稿的 5 × 18 个组合，产物均相同。几种检查有交集。
- 用 [seconds.py](../compilers/watchface/fixtures/README.md#核对逐秒刷新) 或 [pace.py](../compilers/watchface/fixtures/README.md#同时核对步数和轨迹) 复核截图时另需 Pillow。输入要用同一安装文件的解包结果。屏幕被系统提示遮挡、正在切换应用或有固定坐标偏移时，请对照原图与设备日志。

### 实装文件与最终构建

用本轮最终发行版重新构建，保持表盘 ID、版本、资源目标和可选的固件声明一致。逐字节比较新文件与有安装成功回执的留存文件。若曾在安装后重建原路径，另用 `watchface install --if-changed` 在线核对设备上的内容，Meridian 三台均返回「安装已跳过，内容一致」。以下按预设、作品、版本各计一次，排除旧版、实验修改和不开放的独立跳页负对照。不同版本的运行结果仍按各自实际版本记录。

| 最终源码或注明的声明 | 常规组预设 | 相同文件数 |
|---|---|---:|
| Pocket 65538 | [全部 22 个预设](WATCHFACE-FIRMWARE.md#对照组的最终复查) | 22 |
| Pocket 65539，分别[声明两种固件](WATCHFACE-SOURCE.md#限定固件版本) | n67、n67gl | 2 |
| GuideOnly 65538 | n67、n67gl、o66、o66nfc、q66nfc | 5 |
| Portal 65538 | n67gl、o66、o66nfc | 3 |
| Solstice 65539 | n67gl、o62gl、p65gl、q66 | 4 |
| Flight 65540 | n66、n66nfc、n67gl、o62、o62gl、p62、p65gl、p67、q66 | 9 |
| Transit 65540 | n62、n66、o65、p62、p67、q66 | 6 |
| Regatta 65538、Deck 65539 | 各在 n66、p62、p67、q66 | 8 |
| Meridian 65538 | n66nfc、o62gl、p65gl | 3 |
| Trail 65540 | n66、p67、q66 | 3 |
| Pace 65539 | q66、q66nfc | 2 |
| Meters 65537 | p67、q66 | 2 |
| Orbit 65539、Shift 65540 | 各在 p67 | 2 |
| Recovery 65537 | p62、q63、q66、q66nfc | 4 |
| Stride 65537、Swap 65537 | 各在 o62、o63、p62、p62lte、p65、q63、q66、q66nfc。另有 o62gl 的 Swap | 17 |

常规组共 92 个组合。[独立调试组](WATCHFACE-ACTIVITY.md#如何复查)另有 12 个相同组合，包括 o62、o63、p62、p65、q63 的 Stride 和 Swap，以及 o62 的 Flight、q63 的 Recovery。文件一致可用于把已有截图对应到最终产物。实测到的动作和取值范围以各作品记录为准。

在 q66 4.100.179 上额外复查了[同目录互换图稿](../compilers/watchface/fixtures/projects.py)。把 Solstice、Flight、Deck 的外部图稿转为命名内联，把 Transit、Pace 的命名图稿转为相对路径。用带空格的中文目录和默认 `dist/`，逐个在设备核对前四款，分别为 167,700、241,161、213,165、94,504 字节，都返回内容一致。Transit 与只复制一份 VWF 到空目录的构建也一致。将最后一款 Pace 从 65538 升到 65539，核对 199,503 字节，显示 1760 步、29% 和目标 6000。

保持这份外置轨迹的 Pace 在前台，按[步数和轨迹复查步骤](../compilers/watchface/fixtures/README.md#同时核对步数和轨迹)输入 102 个设备秒、1.13 Hz，成功写入加速度 892 次后恢复静置。23 张采集图里前 8 张仍为 1760 步，随后出现 1828、1861、1930 步，分别进入 30%、31%、32%，最后一张为 1977。文字、目标、轨迹位置和按步数计算的整数进度在 23 张中全部相符。静置唤醒后为 1988 步、33%，活动 13 分钟。点轨迹进入系统活动页，读数一致。右滑返回后两项数字和轨迹仍相符。再切换到 Transit，仍为 1988 步。

| q66 系统活动页 | 右滑回到 Pace | 切换至 Transit |
|---|---|---|
| ![1988 步、13 分钟](screens/watchface/q66-activity-1988.png) | ![轨迹位于 33%](screens/watchface/q66-pace-1988.png) | ![状态行显示 1988 步](screens/watchface/q66-transit-1988.png) |

## 历史记录

下文为独立编译器分支截至 `e1189d1` 的验证记录。复现命令和样例路径已按主线更新。

## 第三轮原厂固件验证

[逐机型记录与复现命令](WATCHFACE-FIRMWARE.md)列出 16 个资源目标的原厂固件模拟器实验、[两款 eSIM 版的补充对照](WATCHFACE-FIRMWARE.md#同一资源目标的-esim-版)和两份离线 OTA。没有实体设备测试。涉及读数刷新、条件表达式、轮换、点击范围、旋转、面板上限、天气和健康显隐时，请先看这份记录。下文保留前两轮结果供对照。

### 发布构建与回归

从 `c95cc33` 开始，最终编译器代码截至 `ec8aa04`。Linux x86-64，Rust 1.101.0。首次构建见[构建说明](BUILD.md#linux)。复用已有 QEMU 和依赖时，在仓库根目录执行以下命令。

```bash
bash scripts/build-linux.sh --release --rust-only
packages=(-p velalab-watchface -p velalab-images -p velalab-project -p velalab-cli)
cargo fmt "${packages[@]}" -- --check
cargo test --locked "${packages[@]}"
cargo check --locked --target x86_64-pc-windows-msvc "${packages[@]}" --tests
d=$(bash compilers/watchface/fixtures/prepare.sh)
cargo build --locked -p velalab-watchface --bin velalab-watchface
python3 compilers/watchface/fixtures/check.py "${CARGO_TARGET_DIR:-target}/debug/velalab-watchface" "$d"
```

- 四个包共 296 项通过。按现有标记跳过 4 项，分别依赖外部表盘对照集（两项）、EasyFace 原始和发布文件对、完整 Canopus SDK 与交叉编译工具。Windows x64 只做了目标类型检查，未在 Windows 链接或运行。编译器的 Clippy 检查包含测试，按错误处理警告，放行 Rust 1.101 新提示的 `chunks_exact_to_as_chunks`。
- [离线回归](../compilers/watchface/fixtures/README.md#用当前编译器离线复查)覆盖 22 份 XML、Solstice 各 18 个目标，加上 4 个 466 目标的 FPRJ，共 418 组。374 组生成并回读。其余 44 组均有源码行列且未写出文件。其中 5 个缺少完整条件组的目标各拒绝 Card、Swap、Color、Solo、CycB、Duet，14 个目标拒绝 Weather 的昼夜图标。另用原实验 ID 重编检查，包含 `0x1263`、`0x1283` 两个动作和 `7832` 的缺失帧。
- 从 `init watchface` 新建工程与[示例表](../compilers/watchface/README.md#从项目开始)的全部适用组合，共 115 组。分别用 `velalab build` 和 `velalab-watchface compile` 指定相同目标及带前导零的 ID，成对比较两条入口的结果，逐份核对版本、ID 和页面。四种输入的两条入口产物均相同。Solstice 的 18 组与上面的离线回归有重叠，两个数字不能相加计数。

### 最终产物重新安装

以下都以原始案例 ID 安装，逐个核对设备的 `watchface list`。此前的隔离构建只用于定位原因。

- q66 的 [Card](../compilers/watchface/fixtures/card.xml)（87112001 / 65537）在 02 秒显示绿色的 79，点 (94,165) 仍在表盘，随后 (125,165) 进入倒计时。06 秒红色，点 (155,164) 无动作，中心进入闹钟。切回表盘后，FPRJ（87112003 / 2560）与 XML（87112002 / 65537）在 y=220 的整屏截图相同，第二项 x=64。
- 同机 Solo（87112102 / 65537）在 01、05、10 秒依次显示 A、B、A，始终为 79 / 6000，常驻步数为 2150。Swap（87112005 / 65537）在 69 秒、650 次加速度输入期间交替显示 BAT 79% 和 STEP 2150、2158、2175、2190、2201、2204、2221。恢复静止并唤醒后读到 2230，切换 Ring 和点入原厂活动页均为 2230。
- q66nfc 在[隔离伴侣输入](WATCHFACE-FIRMWARE.md#天气数据与隐藏)下重装 Weather（87112007 / 65537），昼夜分见太阳和月亮。天气未知时只剩 20、30 秒的数字。WTop（87112610 / 65538）在 16 与 36 或 37 时两列都显示图案，99 与 38 或 39 时只隐藏右列的天气两项。
- n66 重新安装 Seconds（87112565 / 65537），28 秒中央青色 28、左下红色 8，30、33、34 秒中央黄色秒值、右下青色 3。Ring（87112635 / 65537）中心为 92 / 8000，点 (91,239) 到活动页读到 92 / 6000。

## 前两轮构建

Linux x86-64，Rust 1.95，分支 `agent/watchface-compiler-v1`。18 个[编译目标](../compilers/watchface/PROFILES.md)全都做了命令行构建和产物核对。下表中 16 个在 VelaLab QEMU 上运行了对应的原厂全量 OTA。没有使用实体手表。每行只代表列出的版本和场景。

## 补充验证 · 设备差异

本节更新下文的早期记录。版本均为设备读回的十进制版本。验证被限制的功能时用独立测试构建放宽能力开关。保留原厂固件和模拟器，天气测试单独使用下文说明的伴侣输入。表盘均通过虚拟蓝牙安装。没有实际佩戴或实机功耗数据。

| 目标和工程 | 观察与结论 |
|---|---|
| 手环 9、10、10 NFC、11、11 NFC · Signal 86002175/65538 | 在下表同版 OTA 上使用 VWF 的 `<rect visible="{charging}" style="left:50%;translate:-50% 0;top:290px;width:82px;height:10px;background-color:#50ff33"/>`。执行 `device 实例名 hardware power on`，退出系统充电页后，表盘横条出现。换成 `off` 后横条消失。只看顶部系统闪电不能验证控件。四款 466 输出与正式编译器逐字节相同。手环 9 的组合测试还包含未开放的系统数字字形。 |
| S5 46mm · p62@4.103.055 | Wave 86001039/65538 在主屏插入 `<rive src="app/wave.riv"/>`，使用 Drift 的原始资源，秒数 35 → 36 时三颗球分别移动。Bnative 86002981/65538 在 `lua-images="native"` 下同时展示普通图片和 Lua 加载的 .bin。两次对照 144×60 像素全部相同，Lua 计数独立刷新。两份输出均与正式编译器一致。 |
| S5 46mm · SkyTest 87110201/65540 | p62 上通过虚拟蓝牙切换天气并校时。中间的 `weather_icon` 在晴天 12:13 / 21:13 返回 5 / 7，小雨 09:13 / 22:13 返回 16 / 17，无数据时返回 38 / 39。两侧为当天预报，晴雨两轮分别是 5、6 和 7、8。点按后进入系统天气，显示南京小雨 20℃。已开放 `xmws5`，用正式版本重编去掉底部四行实验读数的工程，与同内容的测试构建逐字节相同。 |

| 接电 / 断电 · o66nfc | Rive · p62 | 真彩透明图 · p62 |
|---|---|---|
| ![接电](screens/watchface/charge-on.png) ![断电](screens/watchface/charge-off.png) | ![波点 35](screens/watchface/s5-wave-a.png) ![波点 36](screens/watchface/s5-wave-b.png) | ![上为原生，下为 Lua](screens/watchface/s5-lua-native.png) |

| S5 · 晴天中午 | S5 · 夜间小雨 |
|---|---|
| ![中间为太阳](screens/watchface/s5-weather-day.png) | ![中间为夜雨](screens/watchface/s5-weather-night.png) |

## 按机型复查原来受限的功能

以下与下表使用同一批 16 个预设和 OTA。手环 8 Pro 和 REDMI Watch 4 仅核对工程、编译产物及原厂文件，见[兼容目标](../compilers/watchface/PROFILES.md)。不把模拟器中一次点击无响应推断成整个系列永远不支持。

### 条件切换

- 手环 9、9 Pro 的 Atlas 86001584/65538 使用完整条件分组，文件偏移 16 的格式号为 `0x900`。两台安装时都在系统日志输出 `[wf] loader_create: cannot find this version parser`。改用 `0x800` 后可以安装。
- 普通 REDMI Watch 5 的 Fresh 86001581/65538 只保留系统时钟和按秒个位切换的两个系统文本。新装后的第一次切换，控件树里时钟从 12:45:03 到 12:45:07，原来的 FIRST 被移走，条件槽变空，LAST 没有出现。画面连同秒值停在 03，重新唤醒也没有恢复。没有给普通版开启完整条件分组。eSIM 版另有实测，见下表。
- 同三台设备安装 Flags 86001564/65538。按顺序匹配秒个位，`<= 3 or == 9` 为绿，`!= 6 and < 8` 为橙，默认红。新编译器输出 `0x800`，两层一起切换，6 和 8 变红，7 变橙，9 回到绿色。手环 9、9 Pro 再装 Beacon 86003175/65538，接电和断电时色条与本地字体 OFF → ON → OFF，电量分别保持 80% 和 88%。手环 10 的 Lamps 86004125/65539 用 `visible` 和 `hidden` 切换整组及单独题字，点击仍能进入倒计时。
- 手环 9 和普通 Watch 5 在 Steps 86001641/65542 切换两层、一层和三层图形，位置及尺寸都改变。下图选自两次校时，未选分支消失，电量常驻。前述替代路径只需一个整数源，不能用于切换不同的按钮或任意动态读数。

| 手环 9 · 02 秒 | 05 秒 | 07 秒 | 手环 10 · 接电 | 断电 |
|---|---|---|---|---|
| ![左侧两层](screens/watchface/band9-first.png) | ![中间一层](screens/watchface/band9-middle.png) | ![右侧三层](screens/watchface/band9-last.png) | ![接电](screens/watchface/lamps-plug.png) | ![断电](screens/watchface/lamps-cell.png) |

### 多样式、图片与旋转

| 工程与目标 | 第一画面 | 切换或刷新 | 点击 |
|---|---|---|---|
| [Sky](../examples/watchface/sky) · REDMI Watch 6 · 86991367/65539。长按进入设备编辑，上滑切换，保存后点击 BMP 图标 | ![日出](screens/watchface/sky-dawn.png) | ![月夜](screens/watchface/sky-dusk.png) | ![倒计时](screens/watchface/sky-tap.png) |
| Twin · 手环 10 · 86004129/2560。Dawn.fprj 和 Dusk.fprj 同目录、同标题，自动合并，样式菜单切到第二套 | ![两项样式](screens/watchface/twin-edit.png) | ![保存后继续走秒](screens/watchface/twin-dusk.png) | ![倒计时](screens/watchface/twin-tap.png) |
| Quartet · 手环 11 · 87110103/65537。用 Orbit 素材将指针、圆弧、数字、进度条、状态和动画按 0°、90°、−90°、180° 显示。点击旋转后的局部热区 | ![25 秒](screens/watchface/quartet25.png) | ![26 秒](screens/watchface/quartet26.png) | ![倒计时](screens/watchface/quartet-tap.png) |

- Dawn 0081184101/2560，FPRJ 直接用 JPEG 背景、PNG 数字和 BMP 按钮。手环 9 和 10 均看到 03 → 07、点击进入倒计时。手环 10 默认编码从 1,211,228 缩至 74,472 字节，手环 9 保持 63,136 字节。两机各自用等像素 PNG 替换 JPEG、BMP，产物与混合格式工程逐字节一致。压缩率取决于素材。
- 手环 11 另测 FPRJ 87110104/2560，`group_rot_90` 与 `group_rot_m90` 跨秒，点 (133,318) 打开倒计时。Pace 87110106/65537 验证旋转后的本地数字从 9 到 10 及无数据时隐藏单位。
- S3 与 S5 46mm 原生层和 Lua 同屏显示一幅 144×60 的透明色块图，LVGL 9 的 ARGB8888 无压缩、RLE 及 I8 无压缩、RLE，依次为 86004863、86009049、86001173、86003421。S5 另测 LZ4 的 ARGB8888 和 I8，分别为 86008473、86003091。均为 65538。10 个组合各两次取景，每次 8,640 个像素全部相同。S3 I8 无压缩头两帧计数都为 00，重选后拉开间隔才观察到 00 → 01。

### 天气与其他限制

[天气读数表](watchface-weather.csv)含 16 款设备的晴昼、晴夜、雨昼、雨夜各一条，S5 46mm 另测两次未知天气。输入方式见下文。空白单元格表示未测，0 是实读值。S4 41mm 的雨昼从截图读取，其余来自控件树。SkyTest 87110201 额外显示了几行实验编号，用来判定是否值得开放。

- 各机型当日最高、最低温从 25/11 到 27/13，当天两路预报从 5/6 到 7/8，空气质量从 86 到 88。只有手环 11 两版和 S5 两款的 `7832` 日夜图标变化，另外 12 款的当前天气有更新，该字段四次都为 0。相同雨天输入在 S5 41mm 返回 14/15，在普通 S5 和手环 11 两版返回 16/17。不能把当前天气编号当成日夜图标编号。
- 送入多日预报后，表中明后日的两路天气、图标和空气质量实验编号仍为 0。明日高低温仅加测六款，均为 0。这些编号暂不作为已确认的数据源。
- [Skies](../examples/watchface/skies) 921736413/65541 新增 S5 46mm，安装最终版后复测晴雨、昼夜、无数据和点击。预览取自设备的 10:08 画面，息屏只做编译验证。

| 晴昼 | 夜雨 | 点击进入天气 |
|---|---|---|
| ![晴](../examples/watchface/skies/images/xmws5.png) | ![夜雨](screens/watchface/skies-s5-night.png) | ![南京小雨](screens/watchface/skies-s5-app.png) |

| 测试 | 实测或文件依据 | 处理 |
|---|---|---|
| 系统文字旋转 | Vista 86001590、Tilt 86001082（版本 65538）的 −24° 仅在手环 10 Pro、11 两版与两种 S5 生效，其余受测版本仍是水平字。S4 41mm 首次向导停在表冠步骤，手动重启并跳过教程后完成观察 | 其余可用本地字体。S3、手环 10 Pro 的长文本测试见到折行或裁切，未见滚动 |
| 点击内置 Lua 页 | Vista、Solo 86001073/65538。手环 10 普通及 NFC 版打开秒表，其余测试没有看到脚本页 | 通用资源目标只对这两版开放原生 Lua 点击入口。另见[明确限定固件的手环 9 Pro 国际版](WATCHFACE-FIRMWARE.md#手环-9-pro-的两个固件版本)。表盘本身运行 Lua 是另一项能力 |
| 打开应用或运动 | Apex 86001072/65538 对已有应用执行跳转，手环 10 两版、Watch 5 两版、S3、S4 普通及玄戒版仍停在表盘。Tilt 在手环 9 和 9 Pro 点击骑行只进入运动列表 | 各自保留限制。没有推断其他应用或其他版本的行为 |
| Rive 和跨页联动 | 16 份 OTA 的 262 份内置表盘中，仅普通 S5 的 3 份、S5 41mm 的 2 份含 Rive，两个固件也有 `rive-runtime`。41 份含联动记录，分布在两种 S5、Watch 6、手环 10 Pro 和手环 11 两版，恰好这六个目标带 `sync watchface all slot` | 维持这批目标。没有样本只能说明缺少依据 |
| LVGL 9 LZ4 | 两种 S5 均有实际压缩资源。其余使用该代解码器的 12 个目标在图片解码处有 `LZ4 decompress is not enabled`，手环 9 两款为旧解码器 | 仅两款 S5 开放表盘 Lua 图片 LZ4 |

## 从源码到表盘

- [工程发现](../crates/project/src/lib.rs)和独立程序共用 [EntryFormat](../compilers/watchface/src/engine/entry.rs)。扫描读取声明，`project_targets` 筛选机型。GMF 只读头并跳过控件内容。未知控件不妨碍查目标，构建选中它时会报错。
- [build](../compilers/watchface/src/engine.rs) 经 `entry::load` 调用 [四个前端](../compilers/watchface/src/engine/project)。前端解释源码、默认值、页面、预览和脚本归属，产生 [Project / Page / Widget](../compilers/watchface/src/engine/model.rs)。资源引用、绑定、文本、条件和几何有各自的类型。诊断保留来源文件、行列或控件序号。
- 共用处理检查所选能力，排版，整理分组、联动和持续订阅。[控件写入](../compilers/watchface/src/engine/widgets.rs)生成记录，`layout` 和 `themes` 安排各表与页面，`runtime::parse` 回读通过后才发布。GMF 也用读回侧的分组与属性解析，重新分配资源编号。
- 新机型先在 [catalog.rs](../compilers/watchface/src/catalog.rs) 登记资源 ID，在 [profiles.rs](../compilers/watchface/src/profiles.rs) 核对画布、预览、能力和编码。已有布局可直接复用。新布局如早期短目录在对应读写模块各实现一次。FPRJ 没指定机型时取同工程号的共同能力。设备预设独立维护。

## 复现

在仓库根目录执行。固件和配对见[设备表](DEVICES.md)和[首次连接](BUILD.md#首次连接)。已配对的实例从 `install` 开始操作。重装同一 ID 时请提高版本或先卸载测试表盘。

```sh
bash scripts/build-linux.sh --release --fetch
cargo test --locked -p velalab-watchface -p velalab-images -p velalab-project -p velalab-cli
v=bin/velalab
cargo build --locked -p velalab-watchface --bin velalab-watchface
wf=${CARGO_TARGET_DIR:-target}/debug/velalab-watchface
"$v" targets --project examples/watchface/layers
"$v" build examples/watchface/layers -o output/layers
"$wf" compile -p examples/watchface/layers/Layers.vwf --target xmb10 \
  --id 921736408 -o output/direct.face
cmp output/direct.face output/layers/Layers.face
"$wf" inspect --details output/direct.face
"$v" emulator create o66@3.1.33 lab10
"$v" device lab10 start
# 按设备画面完成首次配对，进入表盘
"$v" device lab10 watchface install output/direct.face
"$v" device lab10 watchface list
# 若尚未选中，执行 "$v" device lab10 watchface set 921736408
"$v" device lab10 wake
"$v" device lab10 set-time 09:59:58
"$v" device lab10 screenshot output/a.png
sleep 2
"$v" device lab10 screenshot output/b.png
"$v" device lab10 widget-tree
"$v" device lab10 stop
```

换用 [Mint](../examples/watchface/mint/Mint.vwf) 并分别 `set-time 09:59`、`set-time 10:00`，可检查冒号位置。观察息屏需在系统设置中启用息屏显示并等到实际变暗。点击、长按和滑动命令见 [CLI](CLI.md)。例如在 q66 安装 [Relay](../examples/watchface/relay/wfDef.json)，点下方卡片，再右滑返回，长按表盘进入编辑，换成 POWER 并保存，再点同一位置。

## 修复核对

| 场景 | 原先的表现与复测 |
| --- | --- |
| FPRJ 横排 | Shape 39 内放 X=0 的 Shape 43，原生指针测宽报错。现用声明框排版。`Render_Height_Quality_En` 为 0 时保留动态指针，为 1 时采样，右侧色块均从 x=138 开始。o66 实测见下图。 |
| 分派 | 56 个公开 FPRJ 中的 319 个控件没有 Shape 35–38、40。此前 EasyFace 4.51 的五个探针输出完全相同（4528 字节），且首屏引用类型错误，不能证明有对应功能。移除失效登记并明确拒绝。数字、状态、动画各自处理。 |
| 容量 | 255 个顶层控件后接两成员组曾被误拒，前置却通过。改为按实际写入表检查，普通表 256、索引表 65535、单组成员 255，换序及边界均已测试。 |
| 进度 | 直线用起终点，圆弧用圆心、半径、起始角和扫角。统一原生、预绘和读回的标记语义。另修复 1×1 纯色笔刷只显示一个点，o66 对照动态轨道。 |
| 入口与能力 | 查询 GMF 不再先构造全部控件。`@charging` 由目标能力决定。最初只对 Pro 开放，现按上方补测结果开放非 Pro，带目标和不带目标均测试。 |

## 原厂固件实测

表内按 **安装 ID / 读回版本** 记录。用 `watchface list` 核对当前项，首次引导、运动或设置页挡住表盘时先退出再截图。版本为测试当时的构建，包含修复前后的对照。实验工程以 VWF 为主，仓库中可直接运行的工程见[示例索引](../compilers/watchface/README.md#从项目开始)。

| 目标 · 预设及 OTA | 输入与观察 |
| --- | --- |
| xmb10 · o66@3.1.33 | Mint 921736407/65537 设时和自然跨时均为 09:59 → 10:00，冒号框 x=91–119、y=182–253，息屏 10:00。Layers 921736408/65538 两个计数各自更新。Pulse FPRJ 87010004/2560 秒 46 → 48，TICK 0 → 2。横排 FPRJ 87010001/65539 指针和进度同步变化。 |
| xmb10nfc · o66nfc@3.1.33 | Portal 87010037/65538 从原生时钟跨分，点按启动 Kite 的 Lua 秒表，START、LAP 1 到 00:03，右滑回表盘。 |
| xmb9 · n66@3.1.32 | Mint 921736407/65537 自然跨时。Prism 87010016/65537 宽 220、x=−14 的 RGB565+A8 图两侧各裁 14 像素，I8 底、透明色阶和进度可见，秒 35 → 37。 |
| xmb9p · n67@3.1.190 | Orbit 921736409/65538 秒 27 → 29，指针、仪表、圆弧、直线、状态和动画同屏，点 TIMER 进入倒计时，进入息屏。Kite FPRJ 87010007/70120 主屏及息屏工程号都改为 367，秒表分段和独立脚本息屏生效。Tilt 的旋转系统字、条件在编译时拒绝。 |
| xmb10p · p67@3.101.043 | 同 ID/版本的 Orbit 布局一致，倒计时和息屏均到达。原版 Kite 同 ID/版本可用。Tilt FPRJ 87010008/65537 斜排 −24°，03 → 05 触发 FIRST → LAST。Shift 921736410/65537 进入 Gold 息屏，编辑位置曾把条件移到 y=0。65539 重测换色、置顶后条件留在 y=268，日期切成秒，改用 PULSE 可打开心率。 |
| xmb11 · q66@4.100.179 | Journal FPRJ 009217364427/4 农历 → 公历，点进活动页。Metro Vela XML 009217364465/65540 滚动和帧动画，切 Express、橙色、置顶，息屏 10:10。Relay GMF 87010009/65538 嵌套指针、进度、数字 27 → 29，点击进倒计时，选 POWER 保存后点进设置。Trail Vela XML 921736411/65537 打开已安装的 PulsePad、户外骑行和息屏。 |
| xmb11 · 同上 | 模板「拾光 & Wave」000087010084/65537 从空目录新建，亮屏 09:59 → 10:00，开启定时息屏后 10:07 → 10:08。65538 从模板添加本地字体秒数、进度和电量，11:59:58 → 12:00:00，点击秒数进入倒计时。故意拼错属性或遗漏字体时指出行列，原有产物不变。Duo 921736412/65537 两项编辑后亮屏、息屏同步。Skies 921736413/65541 世界时 01:59 → 02:00，斜排主钟 09:59 → 10:00，息屏跟随。Roll 87010062/65548 弧形日期从 2026-12-31 23:59:58 跨到 2027-01-01，与系统一致。Signs 87010078/65545（新入口）、65546（FPRJ）在无数据时整行隐藏，温度 −07 → −13 → 000 → 024，天气过期再唤醒后标签和单位同时消失，电量 080% 保留。 |
| xmb11nfc · q66nfc@4.100.211 | Air 87010030/65544 温度 −07、−13、000、024，天气失效后隐藏数字及后缀。Zones 87010044/65566 气温 22 → −7，AQI 84 → 90，预报 3/4 → 9/10。见下方天气输入说明。 |
| xmws541 · q63@4.101.020 | Layers 921736408/65538 圆形刻度、居中、跨分。Drift FPRJ 87010017/3 可见 Rive 波点及秒 27 → 28，原生工程同 ID 版本 4 另测倒计时和息屏。Meter 87010002/65538 → 65539 见下图。Skies 921736413/65541 冰雹 −7°、AQI 72，点击进入系统天气核对。 |
| xmrw5xring · o65m@3.110.078 | 玄戒 T1 上 Mint 921736407/65537 跨时，Arc 87010022/65540 系统弧字和本地数字刷新。Meter 87010023/65539 从 WALK 切 RIDE，点进户外骑行 GNSS 准备页。 |
| xmrw5 · o65@3.100.105 | Arc 同 ID/版本跨时，点进倒计时。Meter 87010023/65540 无条件版可滚动并打开骑行。有条件的 Pilot 87010025/65537 新装后首次切换会卡住，手动重启后恢复，已限制此目标。 |
| xmws4xring · o62m@3.1.115 | Glint 87010020/65537 紫色 Lua 和原生秒值同屏。Meter 87010023/65539 切换到 RIDE，点击进入骑行。 |
| xmws4 · o62@3.201.79 | Meter 87010023/65540 文字滚动，RIDE 进入骑行。系统自身也显示电量 0%，无法据此验证非零读数。 |
| xmws441 · o63@3.100.032 | Meter 87010024/65544 滚动，步数目标保持 6000，点进健走。系统电量同样为 0%。 |
| xmws3 · n62@4.8.0 | Meter 87010023/65540 可折行，进入骑行。[Sweep](WATCHFACE-SOURCE.md#连续秒针) 87010061/65547 本地字和指针，10:02:52 同一秒内采到 8 个角度。16 ms 是刷新请求，未测得实际帧率。 |
| xmrw6 · p65@3.100.043 | [日历](https://github.com/maga32/RedmiWatch6-watchface-calendar) FPRJ 465 显式指定 `--target xmrw6`，87010026/2560 点按 12 → 01 → 12，Lua 跨时。用 [Simple](https://github.com/nohimazin/VelaWatchFaceEditor/tree/HEAD/examples/Simple) 的 Vela XML 编出 87010049/65536，与作者成品分别在 09:59 和 10:00 对照，两组像素差均为零，点击打开天气。Duo 921736412/65537 编辑后息屏跟随。 |
| xmws5 · p62@4.103.055 | Duo 921736412/65537 编辑切换，87010038/65537 跨时和息屏。Meter 87010024/65544 斜排 −12°，切到 RIDE 打开骑行。用[点阵表盘](https://github.com/AbelDuan/watchface-s5-dotmatrix)的原脚本和图片编写入口，Dotted 87010036/65537 亮屏秒值变化，Lua 叠层和原生息屏数字 10:08 → 10:09。 |
| xmb8p · M67 1.6.113、xmrw4 · N65 1.6.161 | 各核对 11 份内置表盘，编译公开工程，详见[依据](../compilers/watchface/PROFILES.md#证据边界)。两款均无模拟器预设，未安装，无设备 ID 回执。 |

## 模拟器中的原厂固件截图

PNG 为 CLI 抓取的固件帧。下表将不同时刻的画面并排，点击可查看原图。

| 观察点 | 画面一 | 画面二 | 画面三 |
| --- | --- | --- | --- |
| o66 · Layers | ![原生 32，Lua 00](screens/watchface/layers-start.png) | ![原生 33，Lua 02](screens/watchface/layers-tick.png) | 上方原生秒值，下方透明 Lua 层单独计数 |
| o66 · 横排两种指针 | ![第 15 秒](screens/watchface/row-15.png) | ![第 40 秒](screens/watchface/row-40.png) | 上方两根针的轴心和右侧色块不动，底部是原生与预绘的进度对照 |
| q66 · 自动排版 | ![旧 FPRJ 轴心下移，电量两行](screens/watchface/flow-before.png) | ![修复后 FPRJ 第 13 秒](screens/watchface/flow-after.png) | ![新入口第 38 秒](screens/watchface/flow-turned.png) |
| q66 · Span GMF 87010013 | ![65536 错误量程](screens/watchface/span-before.png) | ![65537 改正量程](screens/watchface/span-after.png) | 同为 30 秒。修复后上针指向 6000/10000，与进度条一致。下针指向 10–50 的中点 |
| q63 · Meter | ![分支新建后归零](screens/watchface/meter-zero.png) | ![蓝色计时器](screens/watchface/meter-timer.png) | ![自动切到闹钟，82 和 6000 保持](screens/watchface/meter-alarm.png) |
| q66 · Duo | ![编辑第二项](screens/watchface/duo-edit.png) | ![保存电量和计时器](screens/watchface/duo-home.png) | ![息屏保留选择](screens/watchface/duo-dim.png) |
| q63 · Skies | ![冰雹图标与温度](screens/watchface/skies.png) | ![点击进入原厂天气](screens/watchface/weather.png) | 系统显示冰雹、−7° 和空气 72 |

### 故障定位和复测边界

- **切换时读数归零**。仅在对照编译器中关闭原限制，o66 和 q63 的 Meter 87010002/65538 均复现。分支外数据正常，分支内连数字、状态图和进度也归零，加快刷新到 100 ms 无效。现在把各分支相同的动态控件保持常驻，按绘制顺序拆开它上下的变化层。65539 在两机复测。q63 从 TIMER 切到 ALARM，点原位能进入对应应用。不能保持的非时钟读数仍诊断，详见[实时条件](WATCHFACE-SOURCE.md#排版交互与实时条件)。
- **固件自动排版**。q66 的 Wave 87010081/65545（FPRJ）原本只按 8 像素宽的针图占位。65546（FPRJ）和 65547（新入口）按 112 像素表盘框占位，两侧标记和轴心稳定。新版电量文字同时启用无数据隐藏。Flow 87010080/65545、65546 的本地时钟、秒数和单位跨分后仍对齐，点进倒计时。Turn 87010082/65547 同屏三组图集按 0°、90°、180° 随秒更新。
- **GMF 数据丢失**。Java 导出器将指针的上限 10000 写成 16，并丢失起点。仅在字段吻合截断特征时从完整记录恢复，保留用户后来改写的上限。另用 7 个工程导出再编译，比对除 ID 和版本外的内容。并非所有结构都能经外部工具往返，Shift 导出异常，Tilt 的中间数据无效。
- **小数排版**。q66 上的 Point 0087010083/65540–65543 依次用 Vela XML、新入口、FPRJ、GMF（用前者的数字记录填充 `prop7Raw`）安装并选中。12 组距离数字的四张截图和四份控件树完全相同。六个 14 像素格，字距 0，小数点偏移 0、−4、+4 时控件实际宽 84、80、88 像素。字距 3 时各增加 15 像素。按实测修正横排和宽度检查。
- **系统文字与秒针**。q66 和 p65 安装 Vela XML Letters 0087010065/65540，六个字体编号跨过 09:59 → 10:00，0、1、2、5 显示效果相同。Cadence 87010064/65537 对照 0、16、60、100、250、500、1000 毫秒的文字参数，百分秒同时变化。Sync 87010070/65537 只显示时分时，16 ms 秒针两机各 13 帧有 13 个不同角度。加系统秒值（87010071/65538）后 p65 只剩 2 个，q66 仍为 13 个。p65 改用本地文字并同设 16 ms（87010077/65544）恢复 13 个。Cadence 在自制表盘中改写文字参数作对照，Letters 和上述 Sync 版本直接从源码构建。
- **其他开发问题**。修复重复图片消耗过大、紧凑数字字体要求不存在的字形、带负坐标的组改变点击区域等问题。公开[锦鲤 GIF](https://github.com/AIR-pixel/miband11-watchface-maker/tree/HEAD/docs/images/showcase/demo-gifs)的 49 帧交替用 80/90 ms，精确表示需 408 格，超过 255。显式设 `tolerance-ms="20"` 后每帧 83 ms，单轮累计偏差最大 19 ms。q66 的 Pond 87010048/65538 观察到 7 个不同源帧、息屏、唤醒和倒计时。
- **天气输入**。只在独立宿主副本中让 companion 在校时后通过虚拟蓝牙发送 AstroBox 的 SetConfig、UpdateCityKeys、LatestWeather 和 DailyForecast。用于检查负温、缺失值、预报和日夜图标。没有改固件、QEMU 或表盘显示逻辑。仓库不含该实验工具，普通实例无天气时显示缺省状态，未验证真实手机同步。
- **固件差异与未解现象**。Glint 在 o65、o65m 的原生秒值刷新，整个 Lua 控件缺失。相同脚本在 o62m 正常，两种 Watch 5 均限制 Lua。p67 从 AstroFace 直接装测试盘 Link 时出现过一次超时和复位，改选 Orbit 后安装成功，原因未确定。没有将重启加入安装流程。未做真实运动采样、续航或长期稳定性评估。

## 自动化与外部样本

- 四个包的 200 项常规测试通过。另跑 3 项外部对照，包含 33 份控件参考文件、LVGL 图片和发布版配对。对手环 10 的 5 份工程分别核对显式未压缩时的参考字节和默认自动编码后的控件、解码像素及脚本。一项需要 Canopus SDK 的非表盘测试未跑。
- 四个包通过格式与 Clippy 检查（工程和总命令使用 `--no-deps`）。Linux 发布版构建成功，Windows 只做了 `cargo check --locked --target x86_64-pc-windows-msvc -p velalab-watchface --all-targets`。
- 对 18 个目标分别构建 `init watchface`、Mint、Layers、Sky，加上其他示例适用组合，共 97 组，覆盖四种输入。两套命令都能查到目标，独立编译与主命令输出逐字节相同，回读页面、版本和 ID。另将 30 份模拟器安装样本与发布版重编结果对照，字节一致，含 10 份 Lua 图片测试。
- 59 份外部源码（48 FPRJ、7 GMF、4 Vela XML）中，范围内的 43 份全部构建成功，日历指定 xmrw6。其余 16 份使用范围外的工程号 7、12、3651、3652、66590。与 `be1bbdd` 相比，7 份产物缩小，核对控件、像素与脚本后未发现内容差异。
- 本轮回读 16 个目标的 262 份内置表盘。此前另用 `inspect --details` 读回 387/387 份 OTA 内置表盘、69/79 份其他成品，两批样本有重叠。10 份未通过的文件中，3 份为旧型号或单独的头部模板，7 份来自同一 S3 项目的不同版本和副本，含重复记录、缺失引用等问题。
