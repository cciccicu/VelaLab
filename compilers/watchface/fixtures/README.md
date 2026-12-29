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

[edit](edit.xml) 用 `compile_case edit xmws3 87112485` 构建。长按进入编辑，将薄荷色按钮移到下方，确认蓝红色块按秒切换。对比 `xmb11` 的原生记录与 Watch S3 的状态图层，见[首屏安装对照](../../../docs/WATCHFACE-FIRMWARE.md#可编辑首屏的条件组)。

[recovery](recovery.xml) 用 `compile_case recovery xmws5 87112495` 构建，显示训练状态、负荷等级和恢复小时数。点卡片打开原厂训练页。没有 `training_metrics` 时仅显示步数。[测试机的训练记录为空](../../../docs/WATCHFACE-FIRMWARE.md#训练状态和恢复时长)，可用两种文字和状态图集核对初始显示。

[clips](clips.xml) 用 `compile_case clips xmb11 87112510` 构建。计时器循环播放。点击下方数字，等每段播完再点，依次可见 3、8、9。`xmb9` 等目标则编译成 0–3 的单段往返动画。见[分段对照](../../../docs/WATCHFACE-FIRMWARE.md#点按切换动画片段)。

[phases](phases.xml) 用 `compile_case phases xmb11 87112526` 构建。将时间设到 10:18:41。亮屏随秒个位显示 0 A、1 B、2 C，息屏跨分钟依次看到 1 A、2 B、0 A、1 B。需要先在设置里开启息屏显示。见[刷新对照](../../../docs/WATCHFACE-FIRMWARE.md#息屏时钟和帧动画的刷新路径)。

[trail](trail.xml) 用 `compile_case trail xmb11 87112567` 构建。观察上方曲线进度按秒增长，中央箭头每 10 秒回到起点。分别点曲线和下方电量条应打开倒计时和设置。见[路径进度对照](../../../docs/WATCHFACE-FIRMWARE.md#曲线进度与游标)。

[tread](tread.xml) 用 `compile_case tread xmb11 87112577` 构建。两条固定量程的计步进度各有 401 个状态。用 `python3 compilers/watchface/fixtures/walk.py "$v" lab11` 输入一段运动，唤醒后点任意进度条到活动页核对。上条 1600 步走满，下条 6000 步走满。见[分块对照](../../../docs/WATCHFACE-FIRMWARE.md#分块前后的画面与体积)。

[ring](ring.xml) 用 `compile_case ring xmb11 87112635` 构建。渐变圆环每 10 步增长一次，固定上限 8000。点中心进入活动页核对步数。把 `slices="4x2"` 改为 `"2x2"`，比较四象限和八块的图集大小。参见[二维分块](../../../docs/WATCHFACE-FIRMWARE.md#圆环的二维分块)。

[duet](duet.xml) 用 `compile_case duet xmb11 87112579` 构建。校时到 10:04:55，等待自然走过 10:05:03。上卡在秒个位为 8、3 时切换，下卡在分钟个位为 5 时切换。两处电量和步数目标应都保持实际读数。见[四个组合和点击边界](../../../docs/WATCHFACE-FIRMWARE.md#不同条件的相邻卡片)。复查目标初值时，先以 `row` 冷启动，再选 `duet`，最后用 `compile_case stride xmb11 87112538` 的常驻读数对照。见[目标缓存实验](../../../docs/WATCHFACE-FIRMWARE.md#活动目标首次取值)。

## 用当前编译器离线复查

从仓库根目录运行。使用 Python 3.8 以上版本的标准库，输入是一份[准备脚本](prepare.sh)生成的临时工程。不要在保留过旧输入的目录上检查新版本。

```bash
wf=libexec/velalab-watchface
d=$(bash compilers/watchface/fixtures/prepare.sh)
python3 compilers/watchface/fixtures/check.py "$wf" "$d" --target xmb11
# 省略 --target 检查整个目标表
python3 compilers/watchface/fixtures/check.py "$wf" "$d"
```

[检查脚本](check.py)从 `targets` 读取能力，验证本目录的 XML、466 工程的 FPRJ 和 Solstice。检查内容包括错误的行列、实际热区、旋转后的横排、天气缺失帧、轮换时保留的订阅、圆环的阈值以及 Solstice 的主屏和息屏。脚本统一用带前导零的临时 ID 检查回读，结束后清理产物，不接触设备。需要在模拟器上逐项安装时，使用下方的 `compile_case` 和各案例标出的独立 ID。

## 从仓库根目录开始

新 Linux 环境先按[构建说明](../../../docs/BUILD.md#linux)执行 `bash scripts/build-linux.sh --release --fetch`。已有对应依赖和 QEMU 时，更新 Rust 程序可用 `bash scripts/build-linux.sh --release --rust-only`。

```bash
v=bin/velalab
wf=libexec/velalab-watchface
d=$(bash compilers/watchface/fixtures/prepare.sh)
echo "$d"
"$wf" targets

compile_case() {
    local name=$1 target=$2 id=$3 entry=watchface.xml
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

## 在轮换期间产生非零步数

[walk.py](walk.py) 用 CLI 给支持加速度的测试实例输入约 48 秒周期运动，默认每秒最多写 16 次，结束时回到静止的 `0 0 1000` mg。使用专用测试实例，固件可能把运动计入当天记录。脚本使用 Python 3.8 以上版本的标准库。运行期间不要给同一实例同时发送触摸或其他输入。

```bash
"$v" device lab11 watchface install "$d/swap-xmb11.face"
"$v" device lab11 watchface list
python3 compilers/watchface/fixtures/walk.py "$v" lab11
"$v" device lab11 wake
"$v" device lab11 widget-tree
```

若模拟器走时明显慢于宿主，可在确认采样率后添加 `--sample-hz 25`（例如 Watch S3），让波形随设备采样次数前进。此时 1200 次采样约对应设备上的 48 秒，命令耗时可能更长。计数停滞 10 秒或回退会报错。若开启了息屏显示，点按唤回亮屏后再检查。观察几轮自然切换，比较运动前后 `STEP` 的数值。可以用 `compile_case stride xmb11 87112538` 构建常驻读数对照 [Stride](stride.xml)，等待步数送达后再切换到它，点步数行进入系统活动页核对。加速度被读取不能保证固件计步，见[机型和计数对照](../../../docs/WATCHFACE-FIRMWARE.md#轮换期间步数增长)。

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
