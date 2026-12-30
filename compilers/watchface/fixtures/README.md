# 表盘编译器回归用例

本目录收录表盘编译器的输入样本和复查脚本。源码以实验名保存，避免被工作区扫描成待开发的工程。可先做[离线检查](#用当前编译器离线复查)，再按[安装步骤](#从仓库根目录开始)上机验证。文末第 1～4 节的失败记录来自 `7b3115e` 的 Windows x64 构建。

| 原始输入 | 当前预期 | 固件对照 |
|---|---|---|
| [Swap](swap.xml)、[Color](color.xml)、[Control](control.xml) | 13 个完整条件目标均可编译。观察电量、步数来回切换和 20% → 19% 时的数字颜色 | [活动更新](../../../docs/WATCHFACE-FIRMWARE.md#轮换期间步数增长)与[低电变色](../../../docs/WATCHFACE-FIRMWARE.md#编译器怎样处理) |
| [Card](card.xml) | 绿卡和红卡的动作框均从 (95,145) 开始，尺寸 60×40 | [边界内外点按](../../../docs/WATCHFACE-FIRMWARE.md#偏移后的实际点击范围) |
| [Row](row.xml)、[FPRJ](row.fprj.in) | 旋转后标记均从 (64,220) 开始 | [两种输入的整屏对照](../../../docs/WATCHFACE-VALIDATION.md#最终产物重新安装) |
| [Weather](weather.xml) | 4 个支持 `weather_icon` 的目标可编译。37 显示月亮，38、39 和无数据时隐藏 | [已知、未知和恢复](../../../docs/WATCHFACE-FIRMWARE.md#天气图标的精确匹配) |

## 补充用例

本轮结果另见[原厂固件验证](../../../docs/WATCHFACE-FIRMWARE.md)。新增的 [solo](solo.xml) 与 [cycle](cycle.xml) 分别检验非零读数随分支更新和同一分支的三种面板轮换。可用下方的 `compile_case solo xmb11 87112102` 与 `compile_case cycle xmb11 87112372` 构建。两者需要支持完整条件组的目标。[workouts](workouts.xml) 用同一份工程对比具体运动和运动列表，支持全部目标。用 `compile_case workouts xmws541 87112427` 构建。

[charge](charge.xml) 在全部目标上显示低电量变色和秒个位的变色移位，用 `compile_case charge xmb9 87112446` 构建。它复用 [Mint](../../../examples/watchface/mint/fonts) 的本地字形，保留系统字的电量与秒数作常驻对照。

[seconds](seconds.xml) 用 `compile_case seconds xmb9p 87112565` 构建。观察系统时间、两位秒和下方单个数字，尤其是 29→30、34→35 和 59→00。对比 `xmb11` 的原生条件组与 `xmb9p` 的四条整秒状态图，见[整秒与数位](../../../docs/WATCHFACE-FIRMWARE.md#整秒与数位)。

[twins](twins.xml) 用 [Duo](../../../examples/watchface/duo) 的素材在两套样式间调换电量、日期和时间配色。执行 `compile_case twins xmb11 87112456`，也可以把目标改成 `xmb10`。前者可把日期换成倒计时，后者给出固定卡片。观察方法和各自的息屏表现见[固件对照](../../../docs/WATCHFACE-FIRMWARE.md#多样式息屏与编辑联动)。

[zone](zone.xml) 通过 `compile_case zone xmb11 87112474` 构建。点击中间的卡片选择第二时区，观察缩写、第二时钟与编号。用 `xmrw5xring` 构建时同一位置改为显示日期、打开日历，见[时区实验](../../../docs/WATCHFACE-FIRMWARE.md#直接在表盘选择第二时区)。

[Meridian](meridian.xml) 使用 [orbit.svg](meridian/orbit.svg) 中的 JPEG 和曲线。准备脚本将 Sky 的月夜背景放在 SVG 的同级目录。用 `compile_case meridian xmws4 87112597` 构建，点击中央时钟选择城市，对比所选城市小时数和弧上亮点的移动。用 `xmrw6` 构建时显示本地时间和 `{weekday:abbr} {month:abbr} {day:D2}`，点击打开日历。见[时区与跨年对照](../../../docs/WATCHFACE-SVG.md#meridian-的时区和跨年)。

[edit](edit.xml) 用 `compile_case edit xmws3 87112485` 构建。长按进入编辑，将薄荷色按钮移到下方，确认蓝红色块按秒切换。对比 `xmb11` 的原生记录与 Watch S3 的状态图层，见[首屏安装对照](../../../docs/WATCHFACE-FIRMWARE.md#可编辑首屏的条件组)。

[recovery](recovery.xml) 用 `compile_case recovery xmws5 87112495` 构建，显示训练状态、负荷等级和恢复小时数。点卡片打开原厂训练页。没有 `training_metrics` 时仅显示步数。[测试机的训练记录为空](../../../docs/WATCHFACE-FIRMWARE.md#训练状态和恢复时长)，可用两种文字和状态图集核对初始显示。

[clips](clips.xml) 用 `compile_case clips xmb11 87112510` 构建。计时器循环播放。点击下方数字，等每段播完再点，依次可见 3、8、9。`xmb9` 等目标则编译成 0–3 的单段往返动画。见[分段对照](../../../docs/WATCHFACE-FIRMWARE.md#点按切换动画片段)。

[phases](phases.xml) 用 `compile_case phases xmb11 87112526` 构建。将时间设到 10:18:41。亮屏随秒个位显示 0 A、1 B、2 C，息屏跨分钟依次看到 1 A、2 B、0 A、1 B。需要先在设置里开启息屏显示。见[刷新对照](../../../docs/WATCHFACE-FIRMWARE.md#息屏时钟和帧动画的刷新路径)。

[trail](trail.xml) 用 `compile_case trail xmb11 87112567` 构建。两份内联 SVG 都以 `route` 命名底轨，`path href="#route"` 只跟随同一幅图。观察上方曲线进度按秒增长，中央图钉用尖端贴着曲线从右往左走，每 10 秒回到右端。分别点曲线和下方电量条应打开倒计时和设置。见[路径进度对照](../../../docs/WATCHFACE-FIRMWARE.md#曲线进度与游标)。

[tread](tread.xml) 用 `compile_case tread xmb11 87112577` 构建。两条固定量程的计步进度各有 401 个状态。用 `python3 compilers/watchface/fixtures/walk.py "$v" lab11` 输入一段运动，唤醒后点任意进度条到活动页核对。上条 1600 步走满，下条 6000 步走满。见[分块对照](../../../docs/WATCHFACE-FIRMWARE.md#分块前后的画面与体积)。

[ring](ring.xml) 用 `compile_case ring xmb11 87112635` 构建。渐变圆环每 10 步增长一次，固定上限 8000。点中心进入活动页核对步数。把 `slices="4x2"` 改为 `"2x2"`，比较四象限和八块的图集大小。参见[二维分块](../../../docs/WATCHFACE-FIRMWARE.md#圆环的二维分块)。

[duet](duet.xml) 用 `compile_case duet xmb11 87112579` 构建。校时到 10:04:55，等待自然走过 10:05:03。上卡在秒个位为 8、3 时切换，下卡在分钟个位为 5 时切换。两处电量和步数目标应都保持实际读数。见[四个组合和点击边界](../../../docs/WATCHFACE-FIRMWARE.md#不同条件的相邻卡片)。复查目标初值时，先以 `row` 冷启动，再选 `duet`，最后用 `compile_case stride xmb11 87112538` 的常驻读数对照。见[目标缓存实验](../../../docs/WATCHFACE-FIRMWARE.md#活动目标首次取值)。

## 用当前编译器离线复查

从仓库根目录运行。使用 Python 3.8 以上版本的标准库，输入是一份[准备脚本](prepare.sh)生成的临时工程。不要在保留过旧输入的目录上检查新版本。

```bash
cargo build --locked -p velalab-watchface --bin velalab-watchface
wf=${CARGO_TARGET_DIR:-target}/debug/velalab-watchface
d=$(bash compilers/watchface/fixtures/prepare.sh)
python3 compilers/watchface/fixtures/check.py "$wf" "$d" --target xmb11
# 省略 --target 检查整个目标表
python3 compilers/watchface/fixtures/check.py "$wf" "$d"
```

[检查脚本](check.py)从 `targets` 读取能力，验证本目录的 XML、同目录的两个脚本页对照工程、466 工程的 FPRJ 以及 Solstice、Flight、Pocket、Pace、Regatta、Deck、Transit、Orbit。检查内容包括错误的行列、实际热区、旋转后的横排、天气缺失帧、轮换时保留的订阅、圆环的阈值、Solstice 的主屏和息屏、Flight 的前景、分块与点击组、Regatta 两页的原生指针与 60 根秒刻度、Deck 的背景图、双卷轴和电量阈值、Transit 的两套时分数字与列车遮挡顺序、Orbit 在 336×480 目标的仪表和进度、Pocket 的入口、脚本页和 Lua 原生图字节数，以及 Pace 的步数读数、训练状态和运动入口。脚本统一用带前导零的临时 ID 检查回读，结束后清理产物，不接触设备。需要在模拟器上逐项安装时，使用下方的 `compile_case` 和各案例标出的独立 ID。

### 对照工程构建和独立编译

用同一版的主命令和独立编译器检查[仓库示例](../README.md#从项目开始)以及 `init watchface` 产生的模板。只使用 Python 标准库和临时目录。

```bash
cargo build --locked -p velalab-watchface --bin velalab-watchface
python3 compilers/watchface/fixtures/projects.py bin/velalab "${CARGO_TARGET_DIR:-target}/debug/velalab-watchface"
```

[脚本](projects.py)对 VWF、FPRJ、Vela XML、GMF 分别用 `targets --project` 查候选，再核对两条构建路径的文件字节、安装 ID 和回读长度。VWF 由工程构建读取源码 ID，其他格式指定带前导零的测试 ID。模板在空目录中初始化，再执行无参数的 `build`，核对 `dist/main.face`。

每个目标另建一个带中文和空格的目录，放入五份 VWF，共用一份字体。把 Solstice、Flight、Deck 的外部 SVG 改成命名内联图稿，把 Pace、Transit 的命名内联图稿移到单独的 SVG 文件。保留符号、前景、轨迹和动作引用，不复制原有的 `art/` 和工程配置。用文件名逐个构建，最后检查默认 `dist/` 中的五份产物都还在，且逐字节等于改写前独立编译的结果。

机型和画布符合声明后，控件还要在实际构建时通过能力检查。例如 [Drift](../../../examples/watchface/drift/Drift.fprj) 的布局允许四个候选。只有 `xmws541` 支持其中的 Rive，其余三个要在两条路径上都报 Rive 错误，并且不能产生安装包。

## 从仓库根目录开始

新 Linux 环境先按[构建说明](../../../docs/BUILD.md#linux)执行 `bash scripts/build-linux.sh --release --fetch`。已有对应依赖和 QEMU 时，更新 Rust 程序可用 `bash scripts/build-linux.sh --release --rust-only`。

```bash
v=bin/velalab
cargo build --locked -p velalab-watchface --bin velalab-watchface
wf=${CARGO_TARGET_DIR:-target}/debug/velalab-watchface
d=$(bash compilers/watchface/fixtures/prepare.sh)
echo "$d"
"$wf" targets

compile_case() {
    local name=$1 target=$2 id=$3 entry=main.vwf
    if [ "$name" = fprj ]; then entry=row.fprj; fi
    "$wf" compile -p "$d/$name/$entry" --target "$target" --id "$id" -o "$d/$name-$target.face"
}

compile_case card xmb11 87112001
"$wf" inspect --details "$d/card-xmb11.face"
compile_case row xmb11 87112002
compile_case fprj xmb11 87112003
compile_case control xmb11 87112004
```

[准备脚本](prepare.sh)在新建的临时目录中放入源码，复用 [Sky](../../../examples/watchface/sky/images/Dawn) 的各尺寸封面和 [Skies](../../../examples/watchface/skies/images) 的两幅图。封面仅供选择表盘。修改临时工程做对照即可。以下三条在当前分支上都应成功。用 `7b3115e` 复现旧行为时，三条命令均会返回错误。

```bash
compile_case swap xmb11 87112005
compile_case color xmb11 87112006
compile_case weather xmb11 87112007
```

使用空闲测试 ID。复测同一 ID 时提高版本或先卸载该测试表盘，避免把旧安装当成新结果。以下以新建手环 11 实例为例，已有匹配实例可直接使用。

```bash
"$v" emulator create q66@4.100.179 lab11
"$v" device lab11 start
# 按首次连接说明完成配对，进入表盘后继续。
"$v" device lab11 watchface install "$d/card-xmb11.face"
"$v" device lab11 watchface list
# 若当前项不同，再执行 "$v" device lab11 watchface set 87112001
"$v" device lab11 wake
"$v" device lab11 set-time 10:00:01
"$v" device lab11 screenshot "$d/card-before.png"
"$v" device lab11 tap 125 165
"$v" device lab11 screenshot "$d/card-after.png"
"$v" device lab11 widget-tree
```

[首次连接](../../../docs/BUILD.md#首次连接) · [操作命令](../../../docs/CLI.md) · [上轮原厂固件实测](../../../docs/WATCHFACE-VALIDATION.md#原厂固件实测)。校时适合定位状态，另须观察自然跨越切换点。确认当前页面已实际更新再取证。

## 仪表的零值、缺失帧与热区

[Meters](meters.xml) 用 `compile_case meters xmb10p 87112596` 构建。上方是原生秒针，下面是三行预绘图集。左列用秒个位 0～9，右列用湿度 0～100、步长 10。每行有一对热区。点针尖之外的空白处也应触发。

1. 在没有天气数据的实例上确认右侧写着 `RH --`，下面的仪表、弧线、直线都不可见。
2. 当秒个位为 0 时，左边的指针在起始角，两条底轨和起点的白点仍然可见。到 9 时满格，下一秒回到起点。
3. 点上方秒针的框，确认进入日历。依次点两列的三项，确认每次都能打开倒计时、右滑返回并看到秒数继续变化。右列隐藏图形时热区仍有效。

以画布中心为原点，秒针框中心在 (0,−124)，左右两列中心横坐标为 −46、46。仪表、弧线、直线的中心纵坐标分别为 4、88、148。上方秒针与仪表的图片共用同一个锚点。

## 区分表盘 Lua 入口与独立脚本页

[Portal](portal/Portal.vwf.in)（87112591）和 [GuideOnly](portal/GuideOnly.vwf.in)（87112593）同目录、同版本，共用一份[自写指南](portal/lua/guide.lua)。运行准备脚本后，两个入口都在 `$d/portal`。以已配对的普通手环 10 实例 `lab10` 为例。

```bash
dir="$d/portal"
"$v" build "$dir/Portal.vwf" --target xmb10 --output "$d/guide"
"$v" build "$dir/GuideOnly.vwf" --target xmb10 --output "$d/guide"
"$v" device lab10 watchface install "$d/guide/Portal.face"
"$v" device lab10 files ls /data/app/watchface/market/87112591/v65538/lua
"$v" device lab10 wake
"$v" device lab10 tap 106 260
# 等待画面稳定，核对 Guide 和脚本启动记录
"$v" device lab10 widget-tree
"$v" device lab10 logs --source system -n 300
"$v" device lab10 swipe 6 260 205 260 --duration 700
# 回到 PORTAL 后点下方的 TIMER，检查系统倒计时与右滑返回
"$v" device lab10 tap 106 369
```

回表盘后执行 `"$v" device lab10 watchface install "$d/guide/GuideOnly.face"`。此时脚本是唯一的表盘入口，打开就能看到相同的 Guide。这里的 “Swipe right” 是对照用的固定提示，仅独立页用右滑回到原表盘。

两份工程都是 65538。指南用 `MiSans-Demibold`，避免国际版手环 9 Pro 有控件却无字。核对显示效果要看截图。下面使用准备目录中的副本，只给已核实的 M2402B1 2.1.59 固件生成独立脚本页。

```bash
mkdir "$d/intl"
cp -R "$dir/lua" "$d/intl/"
sed 's/<watchface /<watchface firmware="M2402B1@2.1.59" /' "$dir/Portal.vwf" > "$d/intl/Portal.vwf"
"$v" targets --project "$d/intl/Portal.vwf"
"$v" build "$d/intl/Portal.vwf" --target xmb9p --output "$d/intl/out"
```

在该版本上，中央按钮点 (168, 240)，右滑从 (6, 240) 到 (328, 240)，下方 TIMER 点 (168, 341)。每次操作先确保屏幕已亮。两个版本的 Portal 沿用同一 ID，测试时按目标分别安装。

`check.py` 在所有目标上分别验证两项能力。支持 `lua_entry` 的设备可以构建 GuideOnly。Portal 还要求 `lua_shortcuts`。通用目标只有手环 10 普通版和 NFC 版可以构建，此外单独核对两款[明确声明固件版本](../../../docs/WATCHFACE-SOURCE.md#限定固件版本)的手环 9 Pro。对未开放的目标，检查报错位置和原因。两个案例都没有跨页面的共享变量。脚本自行维护菜单和计数见 [Pocket](../../../examples/watchface/pocket/Pocket.vwf)，不同版本的页面管理器行为见[固件对照记录](../../../docs/WATCHFACE-FIRMWARE.md#pocket-的三个视图与独立指南页)。

## 核对逐秒刷新

[seconds.py](seconds.py) 用 Pillow 离线比对 [Flight](../../../examples/watchface/flight/Flight.vwf)、[Regatta](../../../examples/watchface/regatta/Regatta.vwf)、[Deck](../../../examples/watchface/deck/Deck.vwf)、[Transit](../../../examples/watchface/transit/Transit.vwf) 和 [Trail](trail.xml) 的实机或模拟器截图，编译和 `check.py` 不依赖 Pillow。安装与解包必须用同一个文件。对着亮屏每隔不到一秒用 `"$v" device lab11 screenshot "$d/live001.png"` 取一张原尺寸 PNG，文件名递增，至少覆盖一整分钟。间隔点按时钟，避免息屏和切换页面。

```bash
"$v" build examples/watchface/flight --target xmb11 --output "$d/flight"
"$v" device lab11 watchface install "$d/flight/Flight.face"
"$wf" unpack "$d/flight/Flight.face" -o "$d/frames"
# 采集 live001.png、live002.png 等截图后
python3 compilers/watchface/fixtures/seconds.py "$d/frames" "$d"/live*.png
```

换成 Transit 时，使用 `transit` 和 `Transit.face`。点按时钟保持亮屏。脚本从点击组里取出城市，按顺序叠上四块列车进度和半透明的桥。在第 21、38 秒附近，观察车窗是否被桥柱挡住。

Transit 还会单独识别四位时分。最后三列是 `HH:MM`、四格中最大的单格平均绝对差，以及四格中最小的次优误差差值。用同一段连续截图检查列车从右端回到左端时，分钟是否恰好加一，含 23:59 → 00:00。漏拍整秒与分钟不同步分开列出。例如 10:09:59 后直接拍到 10:10:01，只报漏拍或乱序。两次校时前后的截图要分开运行。见[六款设备的整分和跨日对照](../../../docs/WATCHFACE-SVG.md#transit-的列车和桥梁)。

换成 Regatta 时，将上面目录名和文件名改为 `regatta` 和 `Regatta.face`，点按 12 点附近的时标，避开中央的倒计时和下方的日历热区。

换成 [Deck](../../../examples/watchface/deck/Deck.vwf) 时用 `deck` 和 `Deck.face`。按时钟保持亮屏。脚本读取两根原生指针的图像和轴点，按每秒 6° 在深色轴心上模拟旋转，分别估计左右卷轴的秒数，另报左右不一致的截图。固件旋转插值和取色有差异，对照次优秒值的误差一起看。见[换色、卷轴和电量变化](../../../docs/WATCHFACE-SVG.md#deck-的配色和双卷轴)。

[Trail](trail.xml) 要单独核对两条轨迹。以 `compile_case trail xmb11 87112567` 生成的文件为例，点按顶部时间以维持亮屏。两次运行使用同一批截图。

```bash
"$wf" unpack "$d/trail-xmb11.face" -o "$d/trail-frames"
python3 compilers/watchface/fixtures/seconds.py "$d/trail-frames" "$d"/trail-live*.png
python3 compilers/watchface/fixtures/seconds.py --ones "$d/trail-frames" "$d"/trail-live*.png
```

上方箭头覆盖 0–59 秒，下方反向图钉的 0–9 应与同一张截图的秒个位一致。65540 还会在图钉后留下圆点。`--ones` 对照同一张截图的两个位置，列出不符的文件名。尽量让截图间隔小于设备运行时间的一秒，超过一分钟可检查完整一轮。

脚本仅比较随秒数变化的像素，逐帧报告最接近的秒值、平均绝对差、次近帧的差和跳变位置。检查差值、次序和 59 → 0 的切换。全黑截图单独列出，不计入覆盖率。息屏表盘、弹窗和切换中的画面也可能有最接近帧，不能只看覆盖数。若整屏有固定偏移，注明依据并统一使用 `--offset DX DY`。见[四种画布的对照](../../../docs/WATCHFACE-SVG.md#flight-逐秒核对)。

## 同时核对步数和轨迹

对 [Pace](../../../examples/watchface/pace/Pace.vwf) 65539，`seconds.py` 按 0%–100% 的 101 个位置比对。需要独立核对文字时用 [pace.py](pace.py)，它会从同一文件里提取两组数字字形和固定的 `% OF `，逐行试配步数、百分比和目标，再比较实际轨迹、百分比和按目标折算的整数进度。不需要指定步数目标。两个脚本都只用 Pillow 和 Python 标准库。

```bash
"$v" build examples/watchface/pace --target xmb11nfc --output "$d/pace"
"$v" device lab11nfc watchface install "$d/pace/Pace.face"
"$wf" unpack "$d/pace/Pace.face" -o "$d/pace-frames"
# 等到表盘可见，使用专用测试实例。模拟运动可能计入当天记录
"$v" device lab11nfc wake
python3 compilers/watchface/fixtures/walk.py "$v" lab11nfc --guest-time --seconds 48 --hz 1.13 --pace-dir "$d/pace-live"
python3 compilers/watchface/fixtures/pace.py "$d/pace-frames" "$d"/pace-live/*.png
python3 compilers/watchface/fixtures/seconds.py "$d/pace-frames" "$d"/pace-live/*.png
```

`--pace-dir` 需要一个新目录，先检查所选表盘 ID 和版本、屏幕尺寸、表盘控件与图集。运行时大约每 2.55 秒点时钟保活，每 4.5 秒截一张图。不能同时使用 `--motion-lab`。要检查超过 6000 步的读数，可把时长加到 2860 秒，具体步数取决于固件与输入速率。

任一数字行或轨迹的 RGB 平均绝对差超过 5、缺行或无法识别目标时，`pace.py` 会列出该帧并标为 `unreadable`。有此类帧或读数不一致时，脚本返回非零。检查原图和前后帧，单列遮挡、熄屏等情况。它只适用于这份作品的黑底、居中数字和固定标签。没有按识别结果调整轨迹位置。见[手环 11 NFC 的实测](../../../docs/WATCHFACE-ACTIVITY.md#手环-11-nfc-从零到超过目标)。

## 在轮换期间产生非零步数

[walk.py](walk.py) 用 CLI 给支持加速度的测试实例输入约 48 秒周期运动，默认每秒最多写 16 次。`--seconds 350 --hz 1.03` 可复现较长的室内跑步输入，横轴频率为 1.03 Hz，纵轴为两倍。结束时回到静止的 `0 0 1000` mg。使用专用测试实例，固件可能把运动计入当天记录。脚本使用 Python 3.8 以上版本的标准库。运行期间不要给同一实例同时发送触摸或其他输入。

```bash
"$v" device lab11 watchface install "$d/swap-xmb11.face"
"$v" device lab11 watchface list
python3 compilers/watchface/fixtures/walk.py "$v" lab11
"$v" device lab11 wake
"$v" device lab11 widget-tree
```

若模拟器走时明显慢于宿主，加 `--guest-time`。脚本通过 `status --details` 的「设备运行」时间推进波形，需调试服务。设备运行 48 秒可能花费更长的宿主时间，时钟停滞 10 秒或回退会报错。输出的次数是发送次数，无法得知固件实际采了多少次。

若开启了息屏显示，点按唤回亮屏后再检查。观察几轮自然切换，比较运动前后 `STEP` 的数值。可以用 `compile_case stride xmb11 87112538` 构建常驻读数对照 [Stride](stride.xml)，等待步数送达后再切换到它，点步数行进入系统活动页核对。加速度被读取不能保证固件计步，见[机型和计数对照](../../../docs/WATCHFACE-FIRMWARE.md#轮换期间步数增长)。

要单独确认原厂运行时能否读到加速度，在专用测试实例安装仓库的 [Motion Lab](../../../emulator/examples/xring_motion_app/README.md)。先在后台没有这款应用时跑一次普通输入，再打开它，等出现 `Live` 计数后执行下面的测试。示例用 `watch` 作为实例名。

```bash
"$v" device watch quickapp launch org.velalab.motion
"$v" device watch widget-tree
python3 compilers/watchface/fixtures/walk.py "$v" watch --guest-time --seconds 65 --motion-lab
"$v" device watch button home
"$v" device watch quickapp list
```

`--motion-lab` 每隔约 3.5 秒读取一次控件树并点击标题保活，记录三轴数值和 `Live` 回调计数。找不到正在采集的页面就报错。回调次数和脚本写入次数都不等于健康算法收到的样本数。应用会主动订阅传感器，退出后还应重复一次无应用输入并核对系统活动页。不使用 `--motion-lab` 或 `--pace-dir` 时，脚本不需要快应用，也不会点按屏幕。见[输入条件、样本和限制](../../../docs/WATCHFACE-ACTIVITY.md)。

## 1. 条件组重新创建读数

以下四节对照旧版的故障和预期效果。[当前版复测结果](../../../docs/WATCHFACE-VALIDATION.md#第三轮原厂固件验证)单独记录。

| 输入 | 目标效果 | 13 个声明支持完整条件组的目标在原提交上的编译结果 |
|---|---|---|
| [swap](swap.xml) | 秒个位 0～4 显示电量，5～9 显示步数 | 0/13 通过，拦在 0841 电量读数 |
| [color](color.xml) | 电量低于 20 时数字变红，其余为白 | 0/13 通过，同一诊断 |
| [control](control.xml) | 数字保持不变，仅切换下方色条 | 13/13 通过 |

旧版能把相同读数提到分支外，但移动 8px 就会被拒绝。当前版本先在 [subscriptions.rs](../src/engine/model/subscriptions.rs) 核对整页的订阅，再看 [switch.rs](../src/engine/model/switch.rs) 的 `prepare_slots` 和 `partition`。单数据源图层另见 [selector.rs](../src/engine/model/selector.rs)。

先用条件外读数或系统界面确认已知非零值，再看分支首次出现、A → B → A、下一次数据通知和息屏唤醒后的读数。可比较有无常驻对照读数的两份表盘，防止常驻控件本身改变订阅行为。上轮 o62、o63 的系统电量就是 0，遇到这类情况可另测非零的 `{step_target}`，原数据项仍需单列。若电量难以跨过阈值，可另做按秒切换颜色、保持电量数据源不变的对照，注明实际触发条件。

## 2. 分支点击区域

旧版 [card](card.xml) 在 `xmb11`、`xmws5` 上的回读结果相同。分支色块位于 (95,145)，尺寸 60×40，电量位于 (95,151)，但分支内引用 `tap` 的子记录仍在 (0,0)。注意检查父记录放置子项的位置。

对照 [分支布局](../src/engine/project/source/groups.rs)、[分离读数](../src/engine/model/switch.rs) 和 [热区生成](../src/engine/model/origin.rs)。绿卡中心 (125,165) 应打开倒计时，回到表盘后在秒个位 5～9 点同一位置，红卡应打开闹钟。也要检查卡片外不会触发。可将位置改写到 `choose` 上作为对照。

## 3. 旋转后的布局宽度

[row](row.xml) 与 [fprj](row.fprj.in) 均用 `xmb11`。20×60 的黄色组顺时针旋转后为 60×20，间隔 4px，紫色 8×8 标记应从 (64,220) 开始。旧版自有格式正确，FPRJ 写到了 (24,220)，标记压在黄色组上。还可对照逆时针和 180°。

核查 [Shape 39 测宽](../src/engine/project/fprj/labels.rs)、[Shape 34 分组](../src/engine/project/fprj/controls.rs) 和 [旋转变换](../src/engine/model/turn.rs)。比较实际占位和显示，不要求不同格式的二进制相同。

## 4. 显隐和精确匹配的天气图集

旧版 [weather](weather.xml) 在 `xmb11`、`xmws5` 上只显式匹配 37，却报 38 与未知天气冲突。移除 `group` 的 `available` 并给 `atlas` 加 `hide-missing="true"` 后，手环 11 可编译。将两处 `weather_icon` 改成 `weather` 并把 37 改为 98，可复现对 99 的误判。

对照 [帧解析](../src/engine/project/source/frames.rs)、[精确匹配展开](../src/engine/model/images.rs) 和 [显隐](../src/engine/generated/availability.rs)。月亮和太阳只是易辨认的实验图形。匹配与默认帧应保持可见，未知码 38、39（普通天气为 99）和无数据应隐藏。检查默认帧在未知区间之后能恢复，并保留作者显式冲突的诊断。
