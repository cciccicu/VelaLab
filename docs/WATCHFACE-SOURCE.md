# VelaLab 表盘源码（VWF）

VWF 使用 UTF-8 编码的 XML，扩展名是 `.vwf`。每份文件定义一个独立表盘，可包含多种样式和息屏。编译器把布局、数据绑定和素材编成原厂固件使用的 `.face`。不需要设备运行 CSS 或 JavaScript。已有 `.fprj`、Vela `manifest.xml`、GMF `wfDef.json` 可继续[直接编译](../compilers/watchface/README.md)。

[新建工程](#从空目录开始) · [多设备条件编译](#一份表盘适配三种屏幕) · [字体](#数据与字体) · [SVG](#完整-svg) · [交互](#排版交互与实时条件) · [设备端编辑](#设备端编辑) · [Lua 和 Rive](#lua-和-rive)

## 从空目录开始

若想先看一个不依赖外部素材的例子，可以直接构建[晨线](../skills/velalab-watchface/references/dial.md)。它用一份 VWF 定义完整 SVG、封面、动态时钟、电量弧和息屏。

将 `bin` 目录加入 PATH，在空目录执行以下命令。

```sh
velalab init watchface --target xmb10 --id 0000921
velalab targets --project .
velalab build .
velalab inspect dist/main.face
```

新建的 `main.vwf` 内含安装 ID、系统时钟和息屏，封面放在 `images/cover.png`。省略 `--id` 时会生成一个九位数字 ID 并写入源码，以后构建沿用这个值。改动后重新构建，用 [CLI](CLI.md) 安装到已配对的实例。也可在仓库根目录直接执行 `velalab build examples/watchface/mint`。用 `velalab inspect dist/main.face --details` 查看编译后的表盘结构。

| 想做的表盘 | 可直接修改的工程 |
| --- | --- |
| 从几何图形做一套亮屏、息屏和封面 | [Solstice](../examples/watchface/solstice/Solstice.vwf) 用 `path` 画数字，用内联和外部 SVG 画山景，按画布重排。同一份低电变色适配 18 个目标，点底部卡片选时区或查看步数 |
| 将运动读数排在一列，按实际位数调整文字间距 | [Pace](../examples/watchface/pace/Pace.vwf) 用 `column` 组合时间、步数和运动按钮，用[多段读数](#本地字体的多段读数)显示百分比、目标和恢复时长 |
| 单文件完成数字时钟和动态风景 | [Transit](../examples/watchface/transit/Transit.vwf) 内联整座城市、列车和自绘数字。可直接复制这一个文件，运行 `velalab build Transit.vwf --target xmb11` |
| 沿风景中的曲线移动图标 | [Flight](../examples/watchface/flight/Flight.vwf) 在同一份 SVG 内画航线、纸飞机和前景云层。封面选定进度，亮屏按秒飞行，点击天空打开倒计时 |
| 在一圈刻度上显示秒数，亮屏和息屏共用指针 | [Regatta](../examples/watchface/regatta/Regatta.vwf) 将帆船、浪花和固定刻度合成一张底图。外圈按秒点亮，封面复用两根原生指针的图片和轴点 |
| 在 Lua 控件中切页、返回并保留计数 | [Pocket](../examples/watchface/pocket/Pocket.vwf) 用一个脚本控制主页、菜单和详情。时钟与底部入口由固件绘制，按能力选择独立脚本页、倒计时或纯原生布局 |
| 自定义字体或 Lua 混排 | [Mint](../examples/watchface/mint)、[Layers](../examples/watchface/layers) 均附 18 个目标的封面。Layers 只在 `xmb10` 加载计数脚本 |
| 指针、仪表、状态、动画与透明按钮 | [Orbit](../examples/watchface/orbit/Orbit.vwf) 用同一布局适配三款 336 × 480 的手环 |
| 同一套布局切换昼夜图案 | [Sky](../examples/watchface/sky/Sky.vwf) 用 7 种画布的图片适配 18 个目标，点击 TIMER 进入倒计时 |
| 多样式、配色、候选组件与位置 | [Shift](../examples/watchface/shift/Shift.vwf) 适用于 `xmb10p`。在设备端长按进入编辑 |
| 一份 SVG 局部换色、复用图标 | [Deck](../examples/watchface/deck/Deck.vwf) 用设备配色改变磁带标签和时间，共用一张卷轴图驱动两个秒针 |
| 换卡片时让息屏跟着变 | [Duo](../examples/watchface/duo/Duo.vwf) 按 `linked_options` 能力选择目标 |
| 圆屏和胶囊屏共用世界时钟、天气、倾斜时钟 | [Skies](../examples/watchface/skies/Skies.vwf) 含无气象数据、日夜图标和倾斜息屏布局 |

## 一份表盘适配三种屏幕

[Flight 源码](../examples/watchface/flight/Flight.vwf)里的日期、航线和步数共用同一套素材。时间在手环 9 上分两行显示，在手环 10 Pro 和圆表上横排。先把三台模拟器的时间都设到 10:08，就能直接对比三种布局。

<p align="center">
  <img src="screens/watchface/flight-n66.png" width="15%" alt="小米手环 9，10 和 08 分两行显示">
  &nbsp;&nbsp;&nbsp;
  <img src="screens/watchface/flight-p67.png" width="27%" alt="小米手环 10 Pro，时间横排，底部并列显示步数和电量">
  &nbsp;&nbsp;&nbsp;
  <img src="screens/watchface/flight-p62.png" width="38%" alt="小米 Watch S5 46mm，航线横跨圆形屏幕">
</p>

| 设备 | 编译目标 | 画布 | 创建设备时的机型与固件 |
| --- | --- | --- | --- |
| 小米手环 9 | `xmb9` | 192 × 490 | `n66@3.1.32` |
| 小米手环 10 Pro | `xmb10p` | 336 × 480 | `p67@3.101.043` |
| 小米 Watch S5 46mm | `xmws5` | 480 × 480 | `p62@4.103.055` |

决定时间排版的是主屏中的三行声明。

```xml
<text media="(min-width:300px)" class="clock">{hour24:D2}:{minute:D2}</text>
<text media="(shape:pill)" class="clock">{hour24:D2}</text>
<text media="(shape:pill)" class="clock minutes">{minute:D2}</text>
```

编译器根据 `--target` 选取元素。手环 9 的屏幕宽度不足 300 像素，形状为 `pill`，保留后两行。其余两个目标只保留第一行。元素上的 `media` 决定生成哪些控件，样式中的 `@media` 决定如何排列它们。

```css
@media (shape:pill) {
  .clock {top:27%;height:22vh;font-size:58vw}
  .minutes {top:46%;color:#97f3e4}
}
```

从仓库根目录执行以下命令，各目录都会生成一份对应目标的 `Flight.face`。固件直接加载该文件，时分、步数和电量在运行时更新。

```sh
velalab build examples/watchface/flight --target xmb9   --output out/band9
velalab build examples/watchface/flight --target xmb10p --output out/band10pro
velalab build examples/watchface/flight --target xmws5  --output out/watchs5
```

这里的两个条件是独立判断的。扩展到其他尺寸时，先检查是否会同时命中或同时落空。更多条件见[布局与条件编译](#布局与条件编译)，需要随电量等读数变化时看[实时条件](#排版交互与实时条件)。

## Mint 自定义字体时钟

`velalab.json` 记录工程类型和默认构建目标。同目录的作品共用这份设置。

```json
{
  "type": "watchface",
  "target": "xmb10"
}
```

`Mint.vwf` 里，主屏用自己的字体显示时间，用设备字体显示步数。息屏复用时钟的样式。宽屏自动换大字。

```xml
<watchface id="921736407" name="Mint" version="65537">
  <screen preview="images/{target}.png">
    <text class="clock">{hour:D2}:{minute:D2}</text>
    <text id="steps">{steps} 步</text>
  </screen>

  <aod>
    <text class="clock" id="dim">{hour:D2}:{minute:D2}</text>
  </aod>

  <style>
    @font-face {
      font-family: Dial;
      src: url("fonts/Dial.ttf");
    }

    text { text-align: center; }

    .clock {
      top: 35%;
      height: 72px;
      font-family: Dial;
      font-size: 56px;
      color: #7EE6C5;
    }

    #steps { top: 55%; height: 36px; font-size: 24px; }
    #dim { top: 50%; translate: 0 -50%; color: #61706B; }

    @media (min-width: 300px) {
      .clock { height: 100px; font-size: 80px; }
    }
  </style>
</watchface>
```

为手环 10 构建时提供 `fonts/Dial.ttf` 和 `images/xmb10.png`。要同时支持手环 10 Pro，增加 `images/xmb10p.png`。只做一种尺寸时直接写 `preview="images/cover.png"` 即可。初始模板用 `system` 字体和随工程生成的封面，创建后就能构建。模板的 `screen media` 限定了这张封面的画布尺寸，查询目标时会列出同尺寸机型。要增加其他尺寸，可为每种尺寸各写一张带 `media` 的主屏，也可像 Mint 一样使用 `{target}` 路径并去掉尺寸条件。还可以[直接声明位图](#页内位图)，用全画布尺寸生成各目标的封面。目标查询只读声明，不扫描图片。

| 构建目标 | 画布 | 主屏时间框 | 步数框起点 | 息屏时间框 |
| --- | --- | --- | --- | --- |
| `xmb10` | 212 × 520 | y = 182，高 72，字号 56 | y = 286 | y = 224，高 72 |
| `xmb10p` | 336 × 480 | y = 168，高 100，字号 80 | y = 264 | y = 190，高 100 |

这里的 y 指文字框上沿。系统字体的实际字面由固件排版。

## 工程与页面

- 文件名自行决定。目录里只有一个入口时可直接 `velalab build`。同时有 `Mint.vwf` 和 `Blue.vwf` 时，用 `velalab build Blue.vwf` 选中后者，默认生成 `dist/Blue.face`。两个作品可以引用同一套素材，各自指定安装 ID，互不合并。
- 根元素用小写 `watchface`。`id` 是安装 ID，使用 1 至 12 位十进制数字，保留前导零。更新同一作品时沿用 ID 并递增 `version`，默认版本码为 `65537`。`name` 是显示标题。
- `velalab build` 可用 `--id` 临时覆盖或补充安装 ID，用 `--target` 指定[资源目标](../compilers/watchface/PROFILES.md)。无 `velalab.json` 时也可直接执行 `velalab build Mint.vwf --target xmb10`。画布由目标决定。
- 根下放一个或多个 `screen`、可选的 `aod` 和至多一个 `style`，也可以声明共用的 [`bitmap`](#页内位图)。第一张主屏是默认样式。单样式可省略 `theme`。多样式时每张主屏写唯一的 `theme="Mint"` 等名称。无息屏、一个无 `theme` 的共用息屏、每个样式各一个同名息屏，三选一。按名字关联，顺序调整不会错配。
- 每张主屏指定 `preview`，尺寸遵循目标允许的预览规格。封面仅供表盘列表展示，息屏无独立封面。资源用相对路径，起点为 `.vwf` 所在目录，可在该目录及其子目录中自行组织。封面、图片和动画、字体、Lua 和 Rive 入口、Lua 点击路径均可用 `{target}` 代入本次资源 ID，`{canvas}` 代入画布尺寸（例如 `212x520`），`{theme}` 代入当前样式名。
- 页面内按 XML 顺序输出原生控件。`group` 提供局部坐标和共用文字样式，编译时展开，保持子项顺序，不引入裁剪、滚动或运行时容器。

根元素还接受 `lang-zh-cn="薄荷"` 等本地化名称和 `images`。默认 `auto` 按图片或整套图集选真彩与无额外量化损失的索引色。可指定 `truecolor-raw`、`truecolor-rle`、`i8-raw` 或 `i8-rle`，强制 I8 时超过 256 色会量化。这些设置不改变页面布局。手环 8 Pro 与 REDMI Watch 4 使用短目录，多样式只能共用一个息屏。单样式的配色差异见[设备端编辑](#设备端编辑)。

### 限定固件版本

同一资源目标的不同固件可能包含不同的系统页面。如果作品只发布给确定的型号和版本，可以在根元素上声明 `firmware="型号@版本"`。目前用于区分两种手环 9 Pro 固件，两个版本的画布、资源 ID 和格式相同。

| `xmb9p` 声明 | 目标查询的型号 | `lua_entry` | `lua_shortcuts` | Pocket 底部 |
| --- | --- | --- | --- | --- |
| 省略 `firmware` | M2401B1、M2402B1 | 是 | 否 | TIMER |
| `firmware="M2401B1@3.1.190"` | M2401B1 | 是 | 否 | TIMER |
| `firmware="M2402B1@2.1.59"` | M2402B1 | 是 | 是 | GUIDE |

要复现，可以复制 [Pocket 工程](../examples/watchface/pocket)，只修改首行。保留原来的 `media` 和 `action`。

```xml
<watchface id="921736416" name="Pocket" lang-zh-cn="随手记" version="65539"
           firmware="M2402B1@2.1.59" lua-images="native">
```

在副本目录执行 `velalab targets --project Pocket.vwf` 和 `velalab build Pocket.vwf --target xmb9p`。原工程的默认目标是手环 10，需要显式选择 `xmb9p` 或更改副本的默认目标。项目查询、`media`、`@media` 和最终检查都按同一套能力处理。其他资源目标、未列出的型号与版本组合、通配符都会报错。

声明仅约束这份源码的构建。它不会读取连接的设备，也不能限制成品的安装范围。分发或安装前需单独核对[机型和固件](DEVICES.md)。需要一份成品覆盖两种手环 9 Pro 时请省略该属性，按通用能力提供倒计时或在脚本内切页。

### 多个样式共用布局

用 `themes` 按顺序展开多个样式。例如下例先构建 Dawn，再构建 Dusk，两页都保留实时秒数和倒计时入口。为每种样式准备同名目录，分别放入 `cover.png`、`sky.png` 和 `moon.png`。可以把 `images/{theme}/` 换成 `images/{target}/{theme}/` 分机型放图。

```xml
<watchface id="86991367" name="Sky">
  <screen themes="Dawn|Dusk" preview="images/{theme}/cover.png">
    <image src="images/{theme}/sky.png" action="timer"/>
    <text style="top:46%;text-align:center">{hour:D2}:{minute:D2}:{second:D2}</text>
  </screen>
  <aod>
    <image src="images/{theme}/moon.png"/>
    <text style="top:46%;text-align:center">{hour:D2}:{minute:D2}</text>
  </aod>
</watchface>
```

`screen` 和 `aod` 均可用 `themes`，同一元素只能写 `theme` 或 `themes`。编译器先按 `media` 筛选，再展开名称和匹配息屏。模板里的控件 id 只声明一次。若用 `{theme}` 拼路径，名称应适合作为单个文件名，不能含斜杠、反斜杠或花括号。手环 8 Pro 和 REDMI Watch 4 多样式时共用一张息屏，上例需把月亮改成固定路径，例如 `images/moon.png`。

### 让每个样式有自己的控件和配色

[Twins](../compilers/watchface/fixtures/twins.xml) 用一个 `screen themes="Amber|Blue"` 和一个 `aod` 表达两套布局。两个样式都读实时数据，可以把日期和电量对调、换时间配色、调整点击动作，息屏上也能另选文字。下面的片段分别放在 `aod` 和 `style` 内。

```xml
<text media="(theme: Amber), (lacks: per_theme_aod)" class="clock">{hour:D2}:{minute:D2}</text>
<text media="(theme: Blue)" class="clock">{minute:D2}/{hour:D2}</text>
```

```css
@media (theme: Blue) {
  .power { translate: -50% 88px; }
  .date { translate: -50% -164px; }
  @media (page: screen) { .hours { color: #88cafd; } }
}
```

- `(theme: Blue)` 按主屏声明的样式名匹配，区分大小写。未命名单主屏使用表盘标题。名称可以含空格，为便于在条件中引用，避开逗号和括号。`(page: screen)` 与 `(page: aod)` 分别选择主屏和息屏。
- 这两个条件只写在页内元素的 `media` 或 CSS 的 `@media`，可与设备条件组合。外层 `screen` 与 `aod` 的 `media` 先按设备筛选，展开页面后才有当前样式。未选中分支不读取字体和图片。样式名拼错会报错，同一文件为其他机型声明的样式可以引用。
- `per_theme_aod` 判断是否可以为每个样式输出不同息屏。手环 8 Pro 和 REDMI Watch 4 的多样式共用息屏不匹配任何 `theme`，示例给它们保留 `时:分`。设备端可编辑卡片的跨页联动另查 `linked_options`。

## 数据与字体

用 `velalab watchface sources --target xmws5 --json` 查当前目标可编译的字段。省略目标会列出全集。设备还要有相应传感器输入、授权或同步数据。跨目标工程用 `media` 选择内容。

只关心某个读数时，可以直接按它的名字选择。以下两个分支都能用在节点的 `media` 和样式表的 `@media`。同一目标的可选字段与 `sources --target` 一致，名称区分大小写，省略 `@`、花括号和格式。拼错字段会报错。

```xml
<text media="(source: recovery_hours)">恢复 {recovery_hours:F1} 小时</text>
<text media="(lacks-source: recovery_hours)">运动 {exercise_minutes} 分钟</text>
```

`source` 判断编译器是否接受该字段。设备运行时的空值用 `available`、`missing` 等处理。[Pace](../examples/watchface/pace/Pace.vwf) 在封面和主屏用相同的条件保留或移除恢复一行。要一起选择多个相关字段时，也可用 `(supports: training_metrics)` 这样的能力条件。

| 能力条件 | 字段 | 用法 |
|---|---|---|
| 全部目标 | `weekday`、`month` | 本地字体用 `<text value="{weekday}" labels="abbr"/>` 显示三字母英文星期。0–6 对应 SUN–SAT。改用 `{month}` 后 1–12 对应 JAN–DEC，第 0 帧为 `---`。可从 `sources` 的 `abbreviations` 查索引 |
| `timezone_picker` | `world_city` | 第二时区编号 0–42，`text` 使用本地字体和 `labels="abbr"` 可显示系统缩写，见[点按选择时区](#点按选择时区) |
| `wrist_attitude` | `wrist_roll`、`wrist_pitch` | 手腕横滚、俯仰角。可以直接驱动指针、进度或状态图，例如给 `line` 设 `value="{wrist_pitch}" min="-90" max="90"`。保持读数常驻，条件组可拿角度作判断 |
| `training_metrics` | `training_state`、`training_load_level`、`recovery_hours` | 体能状态、近 7 天训练负荷等级、恢复所需小时数。最后一项为小数，可写 `{recovery_hours:F1}h`。见[训练卡片](../compilers/watchface/fixtures/recovery.xml) |
| `uv_exposure` | `uva_today`、`uvb_today` | 当日个人 UVA、UVB 读数。建议用 `available`、`hide-missing` 或缺失帧。天气预报的紫外线指数另用 `uv` |
| `solar_hours_12` | `sunrise_hour12`、`sunset_hour12` | 日出日落的 12 小时制小时，配合 `sunrise_minute`、`sunset_minute`。24 小时制用 `sunrise_hour`、`sunset_hour` |

训练卡片用 `<panel action="trainingstatus">` 打开原厂页。Watch S5 内置图集的体能状态 0–4 对应占位、下降、保持、提升、过度。训练负荷等级 0–3 对应占位、低于、符合、超出。没有记录时这两个字段仍可能返回有效的 0，`missing` 只处理实际缺失。状态词可以用 `<frame>--</frame>` 为零值单独留位。`recovery_hours` 与 `recovery_time` 是两种不同的原厂字段。建议三个训练读数放在常驻区，在目标设备上核对读数。

`text` 的内容是一行文字，去掉首尾排版空白，保留中间空格。花括号只包字段和可选格式，字段名取自 `velalab watchface sources` 的别名去掉开头的 `@`。复用[数据源表](../compilers/watchface/src/sources.rs)及其类型，区分大小写。禁止在字段中求值或执行脚本。

| 源码内容 | 编译语义 |
| --- | --- |
| `{hour:D2}:{minute:D2}` | 两组补零整数，中间为常量冒号 |
| `{month:D2}/{day:D2}` | 两组补零整数，中间为常量斜线 |
| `{weekday:abbr} {month:abbr} {day:D2}` | 用本地字体显示 `THU DEC 31`，星期、月份、日各自刷新 |
| `{world_city:abbr} {world_hour24:D2}:{world_minute:D2}` | 有 `timezone_picker` 时用本地字体显示所选城市和时刻 |
| `{steps} 步`、`{battery}%` | 变长整数加单位 |
| `{second:D2}` | 绑定固件的秒值，由固件刷新 |

- `D` 后的数字是整数补零的最小位数，例如 `{minute:D2}`。系统字体接受 `D1` 到 `D255`，本地数字最多 15 格。`F1`、`F2` 用于小数。每条系统文字最多有 15 个动态字段，重复引用分别计数。写入表盘的格式串最多 255 个 UTF-8 字节。缺省格式按数据源类型处理，整数不补零，小数保留一位，字符串原样显示。
- `@font-face` 把名字绑定到本地 TTF 或 OTF。常量预绘，多组 `D` 字段编成独立的原生数字控件，共用等宽数字格，分隔符固定。`09:59` 变成 `10:00` 时冒号不移动。时间和日期可以仅用包含 `0–9` 和分隔符的字体子集。其他整数需负号，小数还需小数点。
- 本地字体显示一个变长数字时用 `<text style="font-family: Dial" cells="5">{steps}</text>` 预留五格。可在字段后附固定单位。`cells` 可设为 1–15，计入符号和小数点，单位另算。动态字符串用 `system`。本地字形缺失时，编译器会指出缺少的字符。
- 系统文字的 `font-size` 为 1–255px。本地字体按渲染后的图像尺寸和资源占用检查。`font-family` 可选 `system`（`misans`）、`misanslatin`、`misansw`、`misanstc`、`notosans`。同一台设备上的几种名称可能对应同一套字形。部分机型还提供等宽数字字体 `system-digits`，可显示数字和部分符号。
- 按目标使用 `font-weight: normal | medium | bold`、`text-overflow: wrap | dots | scroll | scroll_circular | clip`，默认的 `dots` 可显式指定。`line-gap` 仅用于折行。`text` 可用 `rotate` 倾斜。系统旋转需 `rotated_system_text`，本地复合时钟按列生成字形并保留刷新。
- `arc-text` 以布局框内的 `center`、`radius` 和 `start-angle`、`sweep-angle` 定位。写明外框宽高，给字面留白。系统字的半径为 1–1023px，可用 `radial-align: top | center | bottom`。多色弧文写成 `<arc-text style="height:200px;radius:70px">BAT <span style="color:#ffb460">{battery}%</span></arc-text>`，`span` 仅设固定颜色。也可用自有字体渲染定长时间、日期或有限种状态。

### 本地字体的缩写

`:abbr` 按数据源的 `abbreviations` 生成一列状态。星期和月份使用固定的英文大写缩写，第二时区使用固件编号对应的城市代码。每列按最长的词预留宽度，字形与同一行的数字共用基线。只有缩写的行无需字体包含数字。系统文字不支持 `:abbr`。需要一整框的状态图时可以继续使用 `labels="abbr"`。

```xml
<text style="font-family:Dial;text-align:center">
  {weekday:abbr} {month:abbr} {day:D2}
</text>
```

在 `text` 和 `arc-text` 中可以组合缩写、文字常量与定长数字，也可以旋转定长的行。缩写不占 `cells`。如果还要混排步数等变长数字，只能水平排列。例见 [Meridian](../compilers/watchface/fixtures/meridian.xml)。

### 本地字体的多段读数

一行中有多个变长数字时，在 `cells` 中按从左到右的顺序写每个数最多占的格数，用空格分开。固定文字、单位和有 `D` 位数的字段不用预留。下面三行分别为两个变长整数、固定时刻加变长整数、带前后缀的变长小数。假设 `Dial` 已用 `@font-face` 注册。

```xml
<column style="font-family:Dial;font-size:20px;text-align:center;gap:8px">
  <text cells="3 5">{step_progress}% OF {step_target}</text>
  <text cells="3">{hour24:D2}:{minute:D2}  {battery}%</text>
  <text cells="5">DIST {distance_km:F1} KM</text>
</column>
```

本地文字和位图数字按声明的布局框对齐，内容可以超出边界。请在目标屏幕上检查是否被裁切。一个变长数加单位仍只生成一条数字记录。多个数字或带前缀的变长数会放进一个原生横排面板，随实际位数一起对齐，接受 `text-align` 和 `letter-spacing`。`refresh-ms` 作用于其中的每个读数。含变长数字的组合文字只支持水平排版，自动排版最多有 10 个直接成员。沿弧或旋转组合文字里的数字需要固定宽度。不同数据源的缺失状态各自处理，不要在一行混合读数上写 `hide-missing`。

## 布局与条件编译

画布直接取目标屏幕像素，原点在左上。常规控件采用绝对定位。下表给出基础样式，扩展组件沿用相同的坐标、单位和层叠规则。

| 对象 | 属性与默认行为 |
| --- | --- |
| `group`、`text`、`image`、`rect`、`path` | `left`、`top` 默认 0。`translate` 接受水平和垂直两个位移，默认 `0 0` |
| `group` | `width`、`height` 默认占父框的 100% |
| `text` | `width` 默认 100%，`height` 默认等于字号。`text-align` 取 `left`、`center`、`right`，默认左对齐 |
| `text` 和 `group` 上的文字样式 | `font-family: system`、`font-size: 24px`、`color: #FFFFFF`、`letter-spacing: 0`。这些属性和 `text-align` 可继承 |
| `bitmap` | 在根元素或页面内声明命名图片，不在表盘上占位，见[页内位图](#页内位图) |
| `image` | `src` 指定图片文件或 `#id`，使用原图尺寸 |
| `vector` | 放一份[完整 SVG](#完整-svg) 或用 `src` 指向外部文件。宽高默认占满父框，图内坐标按 `viewBox` 映射 |
| `path` | 用 [SVG 路径数据](#路径绘图)画图标和曲线。显式设置 `width`、`height`。绑定 `value` 可画[曲线进度和游标](#曲线进度和游标) |
| `ticks` | 画[径向刻度](#径向刻度)，默认占满父框。用 `count` 指定数量，可按读数依次点亮 |
| `rect` | 显式给出 `width`、`height`，至少设置一种填充或边框。可画[圆角和轮廓](#圆角和轮廓) |

- 坐标与尺寸用 `px`、`%` 或[视口单位与长度算式](#视口单位与长度算式)，零可省略单位。百分比按父框相应轴计算，`translate` 按自身宽高计算。先算尺寸，再算位置和位移，累加父级偏移，输出时取最近整数，半像素向远离零的方向取整。居中用 `left: 50%; top: 50%; translate: -50% -50%`。字号和字距计算后取整，颜色写 `#RRGGBB` 或 `#RGB`，如 `#f3a` 等同于 `#ff33aa`，调色板也按展开后的颜色查重。透明度单独设置。`rect`、`path`、`text`、`arc-text` 可加 `opacity: 0.5`。
- 样式选择器支持单个标签、`.class`、`#id`。可用逗号列出多个。控件可带多个空格分隔的 class。id 在本次构建中唯一，用于源码定位、样式选择和位图引用。逐属性比较，行内 `style` 优先于 ID、类、标签，同级后写覆盖先写，最后才取继承值或默认值。需用 `@media` 调整的属性宜放在样式表。
- `@media` 调整属性，节点的 `media` 决定是否输出该节点及子树。两处用同一个条件解析器。支持 `width`、`height` 及其 `min-`、`max-` 形式，单位为像素，边界包含等号。还支持 `(shape: pill)`、`(shape: rounded-rect)`、`(shape: round)` 和 `(target: xmb10)`，多个条件用 `and`，逗号表示或。可用 `(supports: linked_options)`、`(lacks: weather_icon)` 等匹配 `velalab targets watchface --details` 中的布尔字段。数量用 `(min-branches: 33)`、`(min-choices: 20)`、`(min-positions: 4)` 查询原生条件分支、编辑候选和位置上限，单位为个。形状和能力来自[目标配置](../compilers/watchface/PROFILES.md)。
- `media` 可用于页面和页内节点。先解析文档和条件，再选节点、匹配样式、解析有效引用、检查目标能力。页面配对和名称唯一性按选中结果判断。未选中的树不读资源，也不占运行时控件。屏幕尺寸条件针对整块屏幕，`media` 不能读取电量或步数。相同尺寸也可能有不同能力，例如 `xmb9p` 和 `xmb10p`，最终由目标能力表决定。

### 视口单位与长度算式

`1vw`、`1vh` 各为整个画布宽、高的 1%。`1vmin` 和 `1vmax` 取短边、长边的 1%。组内仍按整块画布算，所以可以让不同卡片的标题使用同一字号。百分比则按当前属性原有的参照框计算。字号、字距、行距和 `gap` 接受视口单位和像素值，没有局部百分比参照。

`calc()` 里可用加减、乘除和小括号，乘除优先。加减号两侧留空格。长度只能乘无单位数，除数须为非零无单位数。加减和比较要使用相同量纲，式中的零长度写 `0px`。`min()`、`max()` 支持多个值，`clamp(下限, 期望值, 上限)` 限制取值范围，参数里也可写算式。只在构建时计算，不能读取实时数据。

例如将倒计时按钮水平居中，两边至少留 16px。在 212×520 的手环上得到 180×60、字号 19。在 480×480 的圆表上得到 240×80、字号 26。按钮和点击范围使用同一套坐标。

```xml
<panel action="timer" style="left:50vw; top:50vh; translate:-50% -50%;
       width:min(100% - 32px, 240px); height:clamp(60px, 25vw, 80px)">
  <rect style="width:100%; height:100%; background-color:#134866"/>
  <text style="top:calc(50% - 4px); translate:0 -50%; height:40px;
               font-size:clamp(18px, 9vmin, 26px); text-align:center">TIMER</text>
  <line value="{second}" max="59" style="left:8px; top:calc(100% - 15px);
        width:calc(100% - 16px); height:8px; from:4px 50%; to:calc(100% - 4px) 50%;
        stroke-width:4px; background-color:#0B2032; color:#5BEFD4"/>
</panel>
```

### 圆角和轮廓

```xml
<rect action="timer" style="width:160px; height:48px; border:2px solid #4CF4BC; border-radius:24px"/>
<rect style="top:56px; width:42px; height:42px; background-color:#ED665A; border-radius:50%"/>
```

- `background-color` 设填充。`border` 的语法是「宽度 solid 颜色」，也可以用 `none` 去掉边框。不写填充时中央透明。边框向内绘制，宽度可以是短边的百分比，最大为短边的一半。
- `border-radius` 用一个非负长度。百分比分别按宽、高计算，`50%` 在正方形上画圆，在长方形上画椭圆。相邻圆角相遇时会等比缩小。要做两端半圆的按钮，可写高度的一半或 `999px`。
- `opacity` 作用于整个图形。填充或边框可用 `palette`，同一个图形混用固定色和可换色时请拆成两个 `rect`。形状按最终尺寸在编译时生成，可参与旋转、显隐和状态图。点击范围仍是矩形，含透明中心和四角。

### 线性渐变

```xml
<rect style="width:172px; height:72px; border-radius:28px; border:1px solid #F9DF87;
             background-image:linear-gradient(123deg,#15255D,#983057 67%,#F98748)"/>
<line value="{second_ones}" max="9"
      style="top:84px; width:162px; height:18px; stroke-width:12px; from:6px 50%; to:156px 50%;
             stroke:linear-gradient(90deg,#49EEA6,#F6BB3F,#FF496A); background-color:#182639"/>
```

- `rect` 的 `background-image` 与 `background-color` 二选一。`line`、`arc` 的 `stroke` 与前景 `src` 二选一，底轨可另设颜色或图片。用 `none` 清除前面的渐变声明。
- 第一个参数可写方向，`0deg` 向上，`90deg` 向右，默认 `180deg` 向下。至少两项 `#RRGGBB` 或 `#RGB` 固定色，位置用递增或相等的 0% 到 100%。省略首尾位置时取 0% 和 100%，中间连续省略的区间均分。要画分色条，可用 `linear-gradient(90deg,#887AFF 50%,#FF7A55 50%)`。
- 渐变按整个框的像素中心采样。进度变化时会露出更多颜色，圆弧也按这条直线的方向取色。默认只生成一张前景纹理，仍由固件刷新进度。显式选用 `render="frames"` 时，每帧按同一坐标取色。

### 完整 SVG

从绘图软件复制整个 `<svg>…</svg>`，直接放在主屏、息屏、组或 `bitmap` 里即可填满当前布局框。要指定位置、调整大小、设置动作或按设备选择图案，用 `vector` 包住它。同一图稿的图标可按 [symbol 选取](#从同一份图稿选取符号)。保存成单独的 `.svg` 时，改用同一个 `vector` 的 `src`。例如以下两张图各占 60×40 像素。

```xml
<vector style="left:30px;top:100px;width:60px;height:40px" action="weather">
  <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 30 20">
    <defs><circle id="sun" r="7" fill="#ffd572"/></defs>
    <g transform="translate(15 10)"><use href="#sun"/></g>
  </svg>
</vector>
<vector src="art/moon.svg" style="left:110px;top:100px;width:60px;height:40px"/>
```

- `src` 相对于 `.vwf`，可用 `{target}`、`{canvas}`、`{theme}`。内联只贴根元素及内容，省略 XML 声明。需要将图案用在封面、图集或指针时，放进[命名位图](#页内位图)，再用 `#id` 引用。
- `vector` 外框决定最终像素尺寸。有 `viewBox` 时直接映射到这个框，缺省 `preserveAspectRatio="xMidYMid meet"` 等比居中，`none` 分轴缩放，`xMidYMid slice` 模式可裁掉超出的部分。没有 `viewBox` 时按原 SVG 宽高建立坐标系，缺少的轴取布局框尺寸。
- 每份 SVG 有独立的 ID 和样式表。SVG 内部的 `style`、`class`、`id` 和选择器不会与 VWF 或另一份图相互影响。命名空间可省略，也可保留标准 SVG 和 XLink 声明。不同图中可以有同名的 `sun`，同一图内 ID 必须唯一。
- 文档可先引用后定义。`id` 和 `xml:id` 可以使用，两个属性都写时必须相同。多处 `use` 可以共用一个图形。若 `use` 引用了渐变、在组内引用所在组，或渐变的 `href` 互相引用，编译会指出有问题的引用和位置。
- 会检查 `href`、`xlink:href` 和属性、行内样式、样式表里的绘制、裁剪、蒙版、滤镜和标记引用。例如 `fill="url(#sky)"` 需要本图内对应的渐变或图案，写成 `fill="url(#sky) #356699"` 则允许缺失时使用备用颜色。为避免漏画，样式表里未用到的规则也请保持引用完整。
- 用 Rust 的 resvg 在编译期栅格化静态几何、分组变换、透明度、渐变、裁剪和文档内的 `defs`、`use`。支持范围以 usvg 的静态 SVG 和 CSS 子集为准。支持[图内位图](#svg-图内位图)。不加载宿主字体、网络内容、脚本或动画。单份外部文档和整份 VWF 各限 4 MiB，不使用 DTD。只将生成的图像按目标原有格式写入表盘。
- 静态 `text`、`tspan` 可保留。字体文件由 VWF 的 `@font-face` 提供，SVG 用 `font-family` 指定同名的字体，例如 `<text x="72" y="215" font-family="Dial" font-size="40">9</text>`。内联、外置都按当前页面的声明查找，文件相对于 VWF，支持按机型或样式选择。可列多个名字，找不到可用的本地字体或缺字会报错。每个名字对应一份文件，粗体请另起名字指定实际字体。单文件上限 64 MiB，单页 SVG 使用的字体文件合计上限 128 MiB。
- VWF 的 `text` 样式不会套用到 SVG 上。图内文字仍然是图的一部分，花括号不会触发数据绑定。需要随固件变化的数字、星期或其他读数，请用图外的 [VWF 文字](#数据与字体)。

一份内联图要用在多处时，可以像 [Pace](../examples/watchface/pace/Pace.vwf) 一样，直接在 `watchface` 下用 `vector id` 声明。每处使用时用 `vector src="#名称"` 选择文档，再用 `path href="#元素名"` 选择画面内的图形。

```xml
<!-- 声明放在 watchface 下，只写 id、可选的 media 和一份完整 SVG -->
<vector id="course">
  <svg viewBox="0 0 100 40">
    <path id="line" d="M5 30Q50 -10 95 30" fill="none" stroke="#42536b" stroke-width="4"/>
  </svg>
</vector>
<!-- 在封面 bitmap 和主屏分别使用，同一几何按各自的宽高映射 -->
<vector src="#course" style="width:125px;height:50px">
  <path href="#line" progress="75%" style="stroke:#76dace"/>
</vector>
<vector src="#course" style="width:200px;height:80px">
  <path href="#line" value="{battery}" style="stroke:#76dace;stroke-width:4px"/>
</vector>
```

声明本身不占页面位置。VWF 的 `id` 写在包装元素上，SVG 自带的根 ID 也保留在图内。引用时会按当前目标、主题和页面检查声明的 `media`。`image src="#名称"` 仍用来取已定尺寸的 `bitmap`。

### SVG 跟随配色

把图中需要变色的部分画成标准 SVG 的 `currentColor`。下面的小标牌随主屏配色变化，中间的白点保持原色。做固定封面时可把 `color:palette` 换成 `color:#f63`。

```xml
<screen preview="#cover" colors="#f63 #09c #8965ee">
  <vector style="width:48px;height:24px;color:palette">
    <svg viewBox="0 0 48 24">
      <rect width="48" height="24" rx="12" fill="currentColor"/>
      <circle cx="24" cy="12" r="6" fill="white"/>
    </svg>
  </vector>
</screen>
```

- 只在 `vector` 上明确设置的 `color` 会传给 SVG。编译器为所选的根或符号补上缺省的 `color`，图内已有的颜色和 CSS 规则优先。父级 VWF 文字颜色不会透进图中。外置文件、命名内联与直接内联都可用。
- 支持图片配色的机型按页内每种颜色绘图，保留渐变、透明度和固定色。配色共用前景裁切边界和动态轨迹，选择器不能使引用的路径移动或消失。一个 `vector` 的各配色前后层展开为 RGBA 后合计上限 128 MiB。
- 手环 8 Pro 的全局换色要求每个变色图层都是单色蒙版。像上面的白点要拆到另一个固定图层。编译器用黑白两次渲染检查蒙版和透明度。[页内位图](#页内位图)与预览保持固定配色。
- `vector` 的 `opacity` 在图形合成后生效。指定 `foreground` 时底图和前景各自应用一次。VWF 轨迹仍使用自己的颜色和透明度。

[Deck 的磁带图](../examples/watchface/deck/art/tape.svg)把标签和固定色外壳画在一起，两个卷轴单独用 `symbol`。

### SVG 图内位图

可以直接保留绘图工具导出的 `<image>`，包括放在 `defs` 后用 `use` 复用、裁剪或变换的图片。例如下图把一张横向照片裁成圆形并加描边。

```xml
<vector style="width:72px;height:72px">
  <svg viewBox="0 0 100 100">
    <defs><clipPath id="crop"><circle cx="50" cy="50" r="46"/></clipPath></defs>
    <image href="images/hill.jpg" width="100" height="100"
           preserveAspectRatio="xMidYMid slice" clip-path="url(#crop)"/>
    <circle cx="50" cy="50" r="46" stroke="#f8d391" stroke-width="4" fill="none"/>
  </svg>
</vector>
```

- `href` 和 `xlink:href` 均可。若同时提供，按 SVG 2 优先使用无前缀的 `href`。接受 PNG、JPEG 和 BMP 的单帧图片，也支持内容匹配的 `data:image/png;base64,…` 等 data URL。动画要用 VWF 的 `animation`。
- 路径相对于**这幅图所在的文件**。上图内联时使用与 VWF 同级的 `images/hill.jpg`。若把整个 `<svg>` 存到 `art/avatar.svg`，则从 `art/images/hill.jpg` 读取。可用前缀 `./`，不用 `../`、绝对路径、文件链接或 `xml:base`。SVG 内的路径是文件名，不展开 VWF 占位符。不能通过 `image` 再加载 SVG，也不支持 `feImage`。
- 文件图片上限 32 MiB，单张上限 4,194,304 像素。一份 SVG 按不同文件引用和内嵌内容累计，解码为 RGBA 后最多 128 MiB。内嵌数据本身也计入文档 4 MiB 上限。参与构建的图稿会检查全部图片，包括 `defs`，缺失或损坏会指出文档和原始行列。图片只参与编译期合成，设备不需要访问这些文件。

### 从同一份图稿选取符号

绘图工具导出的图标可以保留在一份 SVG 里。在 `vector` 上写 `symbol="#名称"` 单独选取一个 `<symbol>`。这里的 [sky.svg](../examples/watchface/flight/art/sky.svg) 还包含整幅山景。下面只把飞机作为游标绘制，原图里的山和云不会出现在游标上。

```xml
<bitmap id="plane" style="width:24px;height:24px">
  <vector src="art/sky.svg" symbol="#plane"/>
</bitmap>
<vector src="art/sky.svg" foreground="#cloud" style="width:240px;height:100px">
  <path href="#course" marker="#plane" marker-orient="auto"
        value="{second}" max="59" slices="5"/>
</vector>
```

- `symbol` 查 SVG 的 ID，`marker` 查 VWF 位图的 ID。外置、命名内联和直接内联的图稿都可以选符号。省略 `symbol` 时照常绘制整张 SVG。
- 编译器把选中的 `symbol` 当作独立的 SVG 根元素，按它自己的 `viewBox` 和 `preserveAspectRatio` 映射到布局框。请把需要继承的颜色等属性放在符号本身或内部，外层画布的变换和样式属性不参与布局。可以继续引用本文件的样式表、渐变和 `defs`。依赖原始祖先层级或标签名 `symbol` 的 CSS 选择器可能不再匹配。
- 符号里也能画轨迹。在同一 `vector` 下用 `path href` 选取该符号里可绘制的图形或 `use` 实例，仍按符号内部坐标定位。文档内的 ID 应保持唯一，包括不同符号的子元素。

### 按元素 ID 复用轨迹

在 `vector` 内先画一幅完整的图，随后用 VWF 的 `path href="#元素名"` 叠加进度或游标。下例中底轨和电量进度共用一条曲线。把整个 `<svg>…</svg>` 保存为 `art/route.svg` 后，可以删除内联部分，把开头改成 `<vector src="art/route.svg" style="width:180px;height:60px">`。引用和数据绑定保持不变。

```xml
<vector style="width:180px;height:60px">
  <svg viewBox="0 0 90 30">
    <g transform="translate(5 5)" fill="none" stroke="#273149" stroke-width="4" stroke-linecap="round">
      <path id="route" d="M0 20C24 20 32 0 50 0S66 20 80 20"/>
    </g>
  </svg>
  <path href="#route" value="{battery}" step="5" action="settings"
        style="stroke:#68fac8;stroke-width:4px"/>
</vector>
```

- `href` 在当前这一个 SVG 内查找。绘图软件把路径放在 `defs` 里时，给画面上对应的 `use` 起名，引用这个实例。直线、折线等基础图形也可以用。组须能解析成一条路径。多个子路径的提笔规则同[曲线进度和游标](#曲线进度和游标)。重复 ID、找不到实例、引用到多个图形的组都会报错。
- 各条 VWF `path` 依次叠在图上，只读取变换后的几何，使用自己的样式和可见条件。SVG 的填色、裁剪、蒙版和透明度只作用于 SVG 自己的内容。动态笔画按最终画布像素计宽，弧长和切线计入 `viewBox`、实例偏移和各层变换，超出 `vector` 的像素会裁去。
- 在 `vector` 上定位、缩放，子路径不要另写 `d`、`viewBox` 或改变布局框。路径可按 `media` 选择，省略 `value` 可以静态着色。动态路径的 `hide-missing` 只隐藏这一层。整个框至多设置一个 `action`，可写在底图或路径上。见 [Trail](../compilers/watchface/fixtures/trail.xml) 的两份同名轨迹和两种游标方向。

如果原图中有桥梁、云等遮挡物，在 `vector` 上用 `foreground="#元素名"` 指定前景从哪里开始。[Flight](../examples/watchface/flight/Flight.vwf) 让飞机从[云层](../examples/watchface/flight/art/sky.svg)后穿过，封面也沿用同一个图层顺序。

```xml
<vector src="art/sky.svg" foreground="#cloud" style="width:240px;height:100px">
  <path href="#course" value="{second}" max="59" slices="5"
        style="stroke:#6effce;stroke-width:2px"/>
</vector>
```

按 SVG 绘制顺序，指定元素及其后面的内容都会盖在所有 VWF 路径上。省略 `foreground` 时整张图都在路径下面。前后两层各自只画一次，透明边缘可以裁去，点击框仍是完整的 `vector`。见 [Transit](../examples/watchface/transit/Transit.vwf) 的 `#rail` 和 `#bridge`，列车沿渐变底轨行驶，经过桥柱时会被挡住。若所有路径都被 `media` 排除，只生成一张图。

可以在平移、缩放或旋转的组内指定分界。带整组透明度、裁剪、蒙版或滤镜的组需要整体保留。把 ID 放在组上，或直接引用其中第一个绘制的图形，编译器会把整个组连同效果移到前景。若组内还有需要留在底图的内容，会提示重新选择分界。前景不支持依赖底图的混合模式。分界两边的水平线或竖直线也能保留渐变和图案描边。此类线条没有填充面积，建议设置 `gradientUnits="userSpaceOnUse"` 或 `patternUnits="userSpaceOnUse"`。编译器会按需让 usvg 单独渲染这些笔画。若图内样式显式取消了隔离并收到分层提示，可给该线加一层 `<g>`。

### 路径绘图

`path` 的 `d` 使用 SVG 路径命令。可以用直线、贝塞尔曲线、椭圆弧和多个子路径绘制图标、山脊或刻度。下例的三角形留空，底下的曲线用圆头描边。

```xml
<path viewBox="0 0 16 12" d="M1 10 L6 2 9 7 11 4 15 10 Z M5 8 H7 L6 6 Z"
      style="width:160px;height:120px;fill-rule:evenodd;
             fill:linear-gradient(120deg,#FFCF49,#FF4170,#6557DD)"/>
<path viewBox="0 0 16 12" d="M1 11 Q4 10 8 11 T15 11"
      style="width:160px;height:120px;stroke:#93DFF4;stroke-width:3px"/>
```

- 必须以 `M` 或 `m` 起笔。支持 `L H V Q T C S A Z` 和小写相对命令。`viewBox` 可省略，默认按最终像素绘制。同完整 SVG 一样，用空格或逗号分隔原点 x、y 和正的宽、高，例如 `viewBox="0,0,24,16"`。只写四个数，不带单位。两轴各自缩放到外框，保持长宽比时设相同比例的宽高。超出的部分裁掉。映射后控制点和端点各坐标范围为 −4096..4096 像素。
- `fill`、`stroke` 各取 `#RRGGBB`、`#RGB`、`palette`、`linear-gradient(…)` 或 `none`。默认无填充也无描边，静态路径至少指定一项。同一路径用配色时不能混入固定色。`fill-rule` 默认 `nonzero`，需要按奇偶挖孔可设 `evenodd`。
- `stroke-width` 按最终外框计算，默认 4px，取整后 1–1024 像素。`stroke-linecap` 取 `round`、`butt` 或 `square`。后两种为平头和方头，方头在端点外再延伸半个线宽。游标位置始终按路径本身的长度计算。`stroke-linejoin` 取 `round`、`bevel` 或 `miter`。端点和连接处默认圆形。先填充再描边，整层共用一次 `opacity`。
- `stroke-dasharray` 按“线长、间隔”交替指定一组非负长度，用空格或逗号分隔。奇数项重复一遍，全零或 `none` 画实线。`stroke-dashoffset` 指定开始时已走过的长度，默认 0，可为负。只用于 VWF 的 `path`。两者都按最终尺寸计算，纯数字和 `px` 表示像素，也可用视口单位或 `calc()`。百分比以外框对角线长度除以 √2 为基准。每条路径展开后最多 16,384 条绘制指令。
- 静态图案在编译时生成，可合入 `bitmap`、随组旋转或按条件显隐。单独指定 `action` 时点击区域为整个矩形。固件无需 SVG 解析器。

### 页内位图

`bitmap` 把静态图层合成为一张可复用的透明图片。下例可以直接保存为 `Glow.vwf`，不需要其他文件。列表封面画圆盘，主屏复用它并加上点击动作和原生时钟。

```xml
<watchface id="87112514" name="Glow">
  <screen preview="#cover">
    <bitmap id="star" class="disc">
      <rect class="disc" style="border-radius:50%;background-image:linear-gradient(#FFD67A,#FF3856)"/>
      <row style="top:70%;gap:6px">
        <rect class="shade"/><rect class="shade"/><rect class="shade"/>
      </row>
    </bitmap>
    <bitmap id="cover" style="width:100%;height:100%">
      <rect style="width:100%;height:100%;background-color:#000000"/>
      <image src="#star" class="sun"/>
    </bitmap>
    <image src="#star" class="sun" action="settings"/>
    <text style="top:55%;font-size:52px;height:70px;text-align:center">{hour24:D2}:{minute:D2}</text>
  </screen>
  <style>
    .disc {width:144px;height:144px}
    .sun {left:50%;top:48%;translate:-50% -100%}
    .shade {width:44px;height:4px;background-color:#000000}
  </style>
</watchface>
```

- 声明直接放在 `watchface`、`screen` 或 `aod` 下，写明 `id`、`width`、`height`。坐标起点是位图左上角，尺寸百分比相对屏幕，子元素的百分比相对父框。超出边缘的部分会裁掉。空位图全透明。
- 每次按目标、样式和页面选完节点后，先按顺序合成根元素下的位图，再按顺序合成本页的位图，最后处理预览和可见控件。位图可以引用已经合成的图片。普通控件可以放在声明前。只在某页声明的图片不能跨页引用。
- 根元素下的位图按每页的 `media` 和 CSS 重新绘制。例如将 `<bitmap id="n0" class="cell">…</bitmap>` 到 `n9` 写在 `watchface` 下。亮屏和息屏分别用 `<digits value="{minute}" cells="2" leading-zero="true" src="#n{digit}"/>`，在 `@media (page:aod)` 下调小 `.cell` 和笔画宽度，即可共用一套路径。只用于一页的大幅图片宜在页内声明，或给它指定 `media="(page:screen)"`，减少构建时的绘制。
- 内容可以用 `group`、`row`、`column` 布局，绘制无动作、无数据绑定的 `rect`、`path`、`image`、`ticks`、固定角度的 `hand`、固定进度的 `line`、`arc`、`gauge`、完整 SVG 和本地字体静态文字。系统文字、固件面板、配色变量和运行时显隐都不能合入位图。需要更新的读数直接叠在主屏或息屏上。点击动作写在使用处。
- `#id` 可以代替一张静态图片的路径，包括 `preview`、图片数字的各个字形、图集或动画的 `frame`、指针、进度条素材、编辑缩略图和焦点图。原有的尺寸与帧数要求照常检查。GIF 和 APNG 容器仍使用文件路径。
- 编译时按绘制顺序合成并复用相同像素的图片，不写中间文件。把多层固定装饰做成一张可以减少控件数，合成范围过大时也会增加解码内存。尽量按内容设定尺寸。

### 按目标选择图层

下面的圆形表底只在圆屏构建时读取。手环 10 仅保留时钟和脚本入口。其他目标保留时钟及各自命中的节点。

```xml
<watchface id="921736408" name="Layers">
  <screen preview="images/{target}.png">
    <image media="(shape: round)" src="images/ring.png"
           style="left: 50%; top: 50%; translate: -50% -50%" />
    <text style="top: 25%; height: 66px; font-size: 48px; text-align: center">{hour:D2}:{minute:D2}</text>
    <lua media="(target: xmb10)" src="lua/main.lua" />
  </screen>
</watchface>
```


## 图片数字、状态和动画

封面、普通图片、数字、指针、单位、状态图、动画单帧等静态素材可以混用 PNG、JPEG（`.jpg`、`.jpeg`）和 BMP。比如用 `<image src="images/dawn.jpg"/>` 铺背景，前景用带透明通道的 PNG。按文件存储的像素尺寸排版，不应用照片 EXIF 方向或 ICC 色彩变换。单份编码文件最多 32 MiB，单图最多 4,194,304 像素。

`value` 接受单个字段，如 `value="{second}"`。这种绑定不写 `:D2`。图片数字用格数和开关控制格式。下例可直接使用 Orbit 的图片。

```xml
<group style="left: 16px; top: 160px">
  <digits value="{second}" cells="2" leading-zero="true" src="images/n{digit}.png"/>
  <atlas value="{second_ones}" style="top: 52px">
    <frame at="0" src="images/timer0.png"/>
    <frame at="3" src="images/timer1.png"/>
    <frame at="6" src="images/timer2.png"/>
    <frame at="9" src="images/timer3.png"/>
  </atlas>
  <animation interval-ms="280" play="ping-pong" style="top: 112px">
    <frame src="images/pulse0.png"/>
    <frame src="images/pulse1.png"/>
    <frame src="images/pulse2.png" duration-ms="560"/>
  </animation>
</group>
```

- `digits` 预留 `cells="1"` 到 `"15"`。`{digit}` 展开为 0 到 9，符号依次用 `minus` 和 `point` 指定，`unit` 为尾部图片。气温、体感温度、预报温度、海拔和手腕角度可能为负，必须提供负号图。也可按此顺序逐个写 `<frame src="…"/>`。独立数字位只需要覆盖可能出现的数值，例如 `hour24_tens` 用 0、1、2。`leading-zero` 默认关闭。小数数据源可设 `decimals="1"` 或 `"2"`，需要完整 12 帧和足够格数。去掉末尾零用 `trailing-zero="false"`。`point-spacing="-4"` 让小数点和它右边的数字一起向左移 4 像素，正数向右，范围 −128..127。排版宽度计入一次这个偏移。支持 `text-align`、`letter-spacing` 和 `rotate`。按温标匹配的温度数字或原生进度可加 `match-unit="true"`。
- `atlas` 的每帧图片使用相同尺寸。无键时按从零开始的序号选图。上例用递增 `at` 指定每段的起点，0–2 显示第一帧。低于首个 `at` 的数值也使用第一帧。若要单独指定某些值，每帧写 `value="整数"` 并加 `<default src="…"/>` 处理其余数值。三种方式选一种。无读数可另给 `<missing src="…"/>`。在扩展格式中，连续序号可省略阈值表。若有缺失图，编译器会先确认正常帧能覆盖读数上界，否则保留映射表，防止较大的有效读数落入缺失帧。`rotate` 接受整数度，可设 `transform-origin`。
- 本地字体也能做状态词。`<text value="{temperature}" style="font-family:Dial"><frame value="0">ZERO</frame><default>OTHER</default><missing>NONE</missing></text>` 使用同样的匹配方式，也可换成 `arc-text`。须备齐用到的字形。
- `hide-missing="true"` 隐藏无数据状态，和 `missing` 互斥。天气额外处理 `weather` 的 99 和 `weather_icon` 的 38、39。图片数字和本地文字隐藏读数时用单个整数（旋转限 90 度的整数倍）、完整十个数字和等高尾标。负温度需负号。定宽本地文字如 `AIR {temperature:D3} C` 会连同前后的文字一起隐藏。同一行只能绑定同一个读数。此路径不能再加 `match-unit`。
- 对同源的图集和本地状态文字，外层 `group available="{weather_icon}"` 与控件上的 `hide-missing="true"` 效果相同。例如只写 `value="37"` 和 `default` 时，37 命中指定帧，38、39 和无数据透明，40 起恢复默认帧。若还写了 `value="40"`，40 使用指定帧。显式用 `at` 或 `value` 指定需要隐藏的未知码会报错。`weather` 的 98、99、100 同理。

可给图片、矩形、路径、本地字体固定文字或含这些内容的 `group` 加一条显隐规则。状态开启时显示用 `visible="{charging}"`，关闭时显示用 `hidden="{charging}"`。要区分读数为零和收不到数据，用 `available="{temperature}"`、`unavailable="{temperature}"`。`available` 组内还可以放使用同一读数的图片数字、本地数值或图集。每层只能由一个信号控制，系统文字和按钮不能这样隐藏。需要常驻点击区时另写 `tap`。

```xml
<group visible="{charging}" style="top:180px;height:72px">
  <image src="plug.png"/>
  <text style="font-family:Dial;top:22px">ON</text>
</group>
<image hidden="{charging}" src="battery.png" style="top:180px"/>
```
- `animation` 可用上面的图片序列，也可写 `<animation src="images/intro.gif"/>` 或 APNG。帧上的 `duration-ms` 优先于父级 `interval-ms`。容器默认取文件计时和循环设置。`repeat="0"` 表示持续循环。`play` 可选 `forward`、`reverse`、`ping-pong`。固件使用统一帧间隔，重排和补帧后上限 255 帧。默认要求精确表达。若时长不齐导致超限，可显式设置 `tolerance-ms` 放宽一轮内累计时间点允许的偏差。

### 在图片帧内直接绘制

一次性图案可以写在帧内。下面的图集每秒在空心圆和实心圆之间切换，固件按秒个位选图。把它放在任一亮屏里即可使用。

```xml
<atlas value="{second_ones}" period="2">
  <frame style="width:24px;height:24px">
    <svg viewBox="0 0 24 24">
      <circle cx="12" cy="12" r="9" fill="none" stroke="#ff7546" stroke-width="3"/>
    </svg>
  </frame>
  <frame style="width:24px;height:24px">
    <rect style="left:2px;top:2px;width:20px;height:20px;border-radius:10px;background-color:#ff7546"/>
  </frame>
</atlas>
```

- 同一个列表中，每帧可以独立选 `src` 或内联绘制。适用于 `atlas` 的 `frame`、`default`、`missing`，也适用于 `digits`、`animation` 和 `clip` 的 `frame`。带 `src` 的帧只引用现成图片，不写子控件、`class` 或 `style`。状态词的帧仍然只写文字。
- 内联帧和[页内位图](#页内位图)一样需要明确的宽高。可用类、行内样式或 `frame,default,missing` 标签选择器统一设置。百分比按整个控件所在的父布局框计算。以帧左上角为原点，定位写在外层控件。选中后帧内至少要有一个静态图层，可按顺序叠加 SVG、图片、路径、本地字体文字等。文字继承外层字体。
- 静态图层在编译时合成，不能带数据绑定、动作、动态显隐或配色变量。把绑定写在 `atlas` 或 `digits` 上，动画由固件播放。见 [Deck](../examples/watchface/deck/Deck.vwf) 的电量图标，六个档位共用外框，满格图也用在封面。图集的阈值、缺失值、时长、尺寸限制与逐个引用图片一致。

### 按读数循环帧

给 `atlas` 或本地字体的逐帧 `text`、`arc-text` 加上 `period`，就能让几帧素材随读数重复。例如每五秒循环三个状态，或者在息屏时每分钟换一张图片。图片也能引用[页内位图](#页内位图)。

```xml
<text value="{second_ones}" period="5" style="font-family:Dial">
  <frame>A</frame><frame>B</frame><frame>C</frame>
</text>
<atlas value="{minute}" period="4">
  <frame at="0" src="low.png"/>
  <frame at="1" src="mid.png"/>
  <frame at="3" src="high.png"/>
</atlas>
```

- 先取读数除以 `period` 的余数。默认用 `floor(余数 × 帧数 / period)` 选帧，序号从 0 开始。第一例的秒个位从 0 到 9 显示 A A B B C A A B B C。若自行分段，每帧都写 `at`，从 0 起严格递增，小于周期。第二例每四分钟分别显示 low、mid、mid、high。
- 使用有明确上限的非负整数源，如 `hour24`、`minute`、`second_ones`、`battery`。常规帧至少 2 张，最多等于周期。周期是整数，最多为该源上限加 1。不能和逐帧 `value`、`default` 或 `labels` 混用。`missing`、`hide-missing` 仍单独处理无读数。
- 周期从读数 0 开始，读数回零时也回到第一帧。每 2 或 5 分钟重复可用 `minute_ones` 缩小图集，周期为 4 要用 `minute`，否则从 9 到 0 会提前重置。日期从 1 开始，按实际数值取余。
- 编译器生成一条原生状态图记录，按数据源本身的刷新节奏变化。息屏请选分钟或更慢的读数，实际频率由固件决定。见[完整示例](../compilers/watchface/fixtures/phases.xml)。

### 点按切换动画片段

想让角色每次被点击时换一组动作，可以在 `animation` 里面按顺序放 `clip`。下面的两段共享计时器。点数字会轮流播 0、1 和 2、3。完整的三段示例见 [Clips](../compilers/watchface/fixtures/clips.xml)。

```xml
<animation media="(supports: animation_clips)" interval-ms="240" repeat="1">
  <clip pause-frame="1">
    <frame src="images/n0.png"/>
    <frame src="images/n1.png"/>
  </clip>
  <clip play="reverse">
    <frame src="images/n3.png"/>
    <frame src="images/n2.png"/>
  </clip>
</animation>
<animation media="(lacks: animation_clips)" interval-ms="240">
  <frame src="images/n0.png"/>
  <frame src="images/n1.png"/>
</animation>
```

- `clip` 用 `src` 引入 GIF 或 APNG，也可以放 `frame`。不同段允许不同数量的帧，所有帧的宽高要一致。段上可写 `media`，也可用 `play` 覆盖父级顺序。`clip` 与 `frame` 不能直接并列。
- 分段时 `repeat` 统一由 `animation` 指定，默认每次播 1 遍，0 为持续循环。每次触发只播放选中的那一段，播放完不会顺序接到下一段。触摸范围由动画图片的矩形决定。亮屏、回到表盘也可能使固件播放或切换片段，不能用来保存用户选择。
- `pause-frame` 可选。单段写在 `animation`，多段写在各自 `clip`。用**输入**的帧序号，从 0 起。编译器会处理倒放和补帧后的编号。它指定固件收到暂停事件时可取用的画面。有限循环自然结束时仍停在末帧。仅在部分暂停场景中观察到该帧。
- `interval-ms` 与 `tolerance-ms` 在父级设置，每帧仍可指定 `duration-ms`。每段至少两帧，共用 1–65535 毫秒的间隔，每段补帧后最多 255 帧。编译器对各段的换帧时间点一起求解。比如两段各两帧，一段每帧 170 毫秒，一段 173 毫秒。精确表达超过 255 帧，容差 3 毫秒时可用 7 毫秒、每段 49 帧，容差 4 毫秒时可用 171 毫秒、每段 2 帧。
- 多段或指定暂停帧时，整份表盘使用 `0x903`，其他样式的普通动画也会按这一版写入。`inspect --details` 中每条 `animation` 的 `clips` 依序给出图集 ID 和实际编码的暂停帧。旧版只有一个图集，不含暂停帧。

## 指针和进度

`hand` 显示时针、分针或秒针，`gauge` 把数据映射到一段角度。两者都需要 `src`。`center` 相对于表盘控件的框，`transform-origin` 相对于指针图片，默认均为 `50% 50%`。原点重合，图片在零度时应指向正上方。

```xml
<gauge value="{battery}" src="images/needle.png"
       style="width:144px; height:124px; center:72px 69px; transform-origin:4px 42px;
              start-angle:-108deg; sweep-angle:216deg"/>
<line value="{steps}" max="{step_target}"
      style="width:160px; height:16px; from:4px 50%; to:156px 50%;
             stroke-width:6px; color:#7EE6C5; background-color:#41434C"/>
<arc value="{second}" max="60" marker="images/bead.png"
     style="width:200px; height:200px; radius:90px; color:#FF7655"/>
```

- `hand` 绑定 `hour`、`hour12`、`hour24`、`minute`、`second` 或对应的 `world_` 字段。`gauge`、`arc` 的 `start-angle` 默认 0 度，`sweep-angle` 默认 360 度，正值顺时针，精度 0.1 度。仪表超界时默认 `outside="clamp"` 停在端点，可用 `"hide"` 隐藏。
- 要在封面复用时针图片和锚点，把 `value="{hour}"` 换成 `angle="-55deg"`，即 10 点 10 分的时针位置，分针用 `angle="60deg"`。固定角度取 −360 到 360 度，绕同一个 `transform-origin` 旋转，超出控件框的像素裁掉。该图层只生成一张静态图片，不能同时指定 `value` 或 `refresh-ms`。实时时钟继续用绑定数据的原生指针。
- 仪表和两种进度都支持 `min` 和 `max`，默认 0 和 100。动态下限需要动态上限。默认由固件连续绘制。固定范围可用 `render="frames"` 在构建时预绘，各帧仍由固件按数值选择。`step="5"` 等大于 1 的步长隐含预绘。选择步长时考虑帧数、画布和存储空间。
- `line`、`arc` 显式设置宽高。线段的 `from`、`to` 默认 `0 50%`、`100% 50%`。圆弧用 `center`、`radius`。线宽 `stroke-width` 默认 4px，端点 `stroke-linecap` 取 `round` 或 `butt`。用 `color` 或 [`stroke` 渐变](#线性渐变)设置前景，`background-color` 绘制底轨。也可用 `src`、`background` 指定 1×1 或与外框等大的图片。`marker` 指定游标图，直线用 `marker-offset` 微调，圆弧用 `marker-radius` 指定轨迹半径。
- 给 `hand`、`gauge`、`line`、`arc` 加 `action`，整块布局框可点击。仪表转动、图集分块和指针图片偏移都不会移动或拆分热区。要缩小范围可单独放 `tap`。
- 仪表和两种进度条支持 `hide-missing="true"`。这会选择预绘图集，缺失状态单独用透明帧，真实的 0 仍用量程对应的画面。量程须固定，不能同时要求原生绘制、按单位隐藏或 `outside="hide"`。点击区不随缺失状态消失。要保留一条常亮底轨，可以把它单独写成 `progress="100%"`。

### 在封面指定进度

把 `line`、`arc`、`gauge` 的 `value` 和量程换成 `progress`，即可与 `path`、`ticks` 一样绘制静态图层。百分比允许小数，范围是 0%–100%。直线或圆弧在 0% 时仍保留底轨和起点处的游标，仪表按起始角和扫过角确定指针方向。绘制方式与 `render="frames"` 的对应位置相同，超出控件框的部分裁掉。固定画面用固定配色，不接受 `min`、`max`、刷新、分块或采样属性。

[Orbit](../examples/watchface/orbit/Orbit.vwf) 把 10:08:29 和 80% 电量画进封面，主屏按实际时间和电量变化。两处用同一组样式和图片。例如在 `bitmap` 里写前两行，在主屏写后两行，给 `.rail` 设置宽高和颜色，给 `.meter` 设置中心、角度和锚点。

```xml
<line class="rail" progress="80%"/>
<gauge class="meter" progress="80%" src="images/needle.png"/>

<line class="rail" value="{battery}"/>
<gauge class="meter" value="{battery}" src="images/needle.png"/>
```

### 径向刻度

`ticks` 以 12 点为零度，按指定方向画等距刻度。叠两层可以加长整点标记。下面是 60 根分刻度和 12 根时刻度，内圈用 20 格表示电量。

```xml
<group style="width:180px;height:180px">
  <ticks count="60" style="stroke:#64778e;stroke-width:2px;tick-length:5px"/>
  <ticks count="12" style="stroke:#ffffff;stroke-width:4px;tick-length:12px"/>
  <ticks count="20" value="{battery}" action="settings"
         style="start-angle:-60deg;sweep-angle:120deg;radius:48px;tick-length:9px;
                stroke-width:3px;stroke:#7ee6c5;background-color:#354653"/>
</group>
```

- `count` 为 1–3600。整圈不重复起点，局部弧段包含两端，单根总在起点。角度用 `start-angle` 和 `sweep-angle`，顺时针为正。中心用 `center`，默认居中。布局默认占满父框。
- `radius` 是刻度外端到中心的距离，默认抵达短边并为圆头或方头留空间。`tick-length` 向内量，默认 8%，不能大于半径。两者百分比都按短边计算。线条用 `stroke`、`stroke-width`、`stroke-linecap` 和 `opacity`。可用渐变或 `palette`。超出布局框的像素会裁掉。
- 省略 `value` 时全亮。封面用 `progress="75%"` 可以只点亮 15 格。绑定数据时，`min` 和 `max` 取固定整数，默认 0 和 100。按进度乘格数向下取整，范围外保持全灭或全亮。未亮的底色由 `background-color` 指定，默认透明。整格更新无需 `step`。20 格电量在 0、5、10…100 变化，20 格 10,000 步则每 500 步变化一次。
- 每次变化由固件选择原生图集帧。支持 `refresh-ms`、`hide-missing` 和[分块](#分块存储预绘进度)。点击区域是完整布局框。要把点击限制在某个位置，用单独的 `tap`。

[Regatta](../examples/watchface/regatta/Regatta.vwf) 把外圈未亮的 60 条刻度合进表盘底图，动态层只画从 1 秒起依次亮起的橙色刻度。两处共用 `.seconds` 的几何样式。这样底色只存一次。每分钟回到 0 秒时，只看见深色底轨。搭配 4 列 2 行的 `slices`，每块只在自己的刻度变化时切图。

### 曲线进度和游标

给 [`path`](#路径绘图) 加上 `value`，可以沿曲线移动图片、显示任意形状的进度，或两者一起用。下例把电量画成五段，每降 5% 退回四分之一段。用 `M` 提笔，空隙不占进度。

```xml
<path value="{battery}" step="5" action="settings"
      d="M6 12h28 M40 12h28 M74 12h28 M108 12h28 M142 12h28"
      style="width:176px;height:24px;stroke:#68FAC8;stroke-width:8px;
             background-color:#273149;stroke-linecap:butt"/>
```

- `min`、`max` 是固定整数，默认 0、100。`step` 默认 1。非整除时最后一帧恰好到终点。编译器按 `viewBox` 映射后的像素弧长取样，闭合边也计入长度。为避免已经走过的长曲线跟着端点抖动，描边时按固定参数拆成较短的贝塞尔曲线。游标位置和方向仍按原曲线计算。先画完整 `fill`、`background-color` 底轨，再按进度描 `stroke` 和绘制 `marker`。后两项至少选一项。渐变坐标固定在外框上。
- `direction` 默认是 `forward`。用 `direction="reverse"` 可以从原图终点反向描边，提笔分隔的几段也从最后一段走起。闭合轮廓从原来的起点沿闭合边反向走。适用于静态 `progress` 和实时 `value`，不影响 SVG 底图、填充和渐变的坐标系。
- 虚线同时用于 `stroke` 和 `background-color`，不改变原 SVG、填充或游标。间隔计入弧长，游标连续走过间隔。每次 `M` 重新开始虚线，反向时从各段的另一端开始。[Trail](../compilers/watchface/fixtures/trail.xml) 用 `stroke-dasharray:0 11px; stroke-dashoffset:-3px` 沿底轨每隔 11 像素画一个圆点。零长度的短划线需要圆头，`butt` 看不到点。
- `marker` 使用图片路径或 `#位图名`，默认中心对齐进度端点。`transform-origin` 按游标自身的宽高指定锚点。例如地图图钉用 `style="transform-origin:50% 100%"` 让底部尖端落在路径上。`marker-orient` 默认 `fixed`。用 `auto` 时准备朝右的图，游标会沿切线旋转，恰好到拐角时沿到达方向。游标不能随配色变化。外框要为图案和旋转留出空间，框外会被裁掉。示例见 [Trail](../compilers/watchface/fixtures/trail.xml)。
- 固件用数值选择预绘图集，`render` 只接受 `frames`，可省略。单图集最多 255 个采样值。较大的图案可以缩小外框、增大 `step` 或[分块](#分块存储预绘进度)。`refresh-ms`、`hide-missing` 规则同状态图集。隐藏无数据帧时会连底轨一起隐藏。`action` 生成常驻的整框热区。若点击也要随数据改变，使用[实时条件](#排版交互与实时条件)控制动作。绑定数据的路径不能并入静态 `bitmap`。

在静态图标或封面中，可以用 `progress="42%"` 指定一帧，百分比范围 0%–100%，允许小数。描边、游标和方向与实时轨迹共用绘制过程。它只生成图片，不接受 `value`、`min`、`max`、`step`、`slices` 或刷新选项。[Flight](../examples/watchface/flight/Flight.vwf) 的封面与主屏共用同一个外部文件，主屏用 `value="{second}" max="59"` 让设备逐秒选帧。

### 分块存储预绘进度

只有一小段轨迹变化时，可以让固件每次只换这部分的图。`path`、`line`、`arc`、`gauge` 和 `ticks` 都接受 `slices="auto"` 或指定分块。下例把 6000 步分为 400 段，包含起点共 401 个状态。每 15 步增加 0.4 像素，端点有抗锯齿。若需要跟随用户自己的目标，应使用原生 `line` 或 `arc` 和 `max="{step_target}"`。

```xml
<path value="{steps}" slices="4" max="6000" step="15" d="M8 12H168"
      style="width:176px;height:24px;stroke:#54FAC1;background-color:#243048;
             stroke-linecap:butt;stroke-width:8px"/>
```

- 省略 `slices` 时保留原有绘制方式。设置它会启用 `render="frames"`，需要固定整数上下限。先画完整一帧，再按整数边界裁切，整体仍是一个排版单元。路径上的点击区也只有一个。
- 不确定运动方向，或同一份作品要适配不同画布时，可先用 `slices="auto"`。编译器额外绘制一遍所有采样值，按实际变动的像素比较 1–8 块的等分网格。排除单块帧数超限的布局，估计每块裁边后的宽 × 高 × 帧数并求和。在面积距最小值 10% 以内的布局中优先选订阅数少的。需要更多分块或希望省去这次绘制时，可以手动指定网格。
- 复用 SVG 的路径常只占大图的一小部分。编译器按这条路径全部采样帧的不透明及半透明像素，裁去每块始终空白的边缘，跳过整块空白。未分块时也会裁边。选用 `auto` 的其他控件同样裁边。整幅画面都透明时仍保留一份绑定。位置、渐变坐标、点击区和排版仍按原框计算。
- 单个整数表示沿长边等分，正方形默认分成列。也可指定列数和行数，例如 `slices="3x3"` 将圆环按九宫格存储，`slices="1x12"` 强制分成十二行。每列至少 1 像素宽，每行至少 1 像素高。手动分块可以超过 8 块，生成的控件与同页其他控件共用表项。
- 优先让常常一起变化的像素落在同一块里。例如圆环按四列拆分时，边缘两列需要频繁换图，容易先到 255 帧。按四象限划分可以平摊变化，再改为四列两行可进一步减小文件。
- 对整圈进度，两个圆头可能在达到上限前就相接。若最后几档仍需分得清，可像[8000 步的渐变圆环](../compilers/watchface/fixtures/ring.xml)一样用 `stroke-linecap:butt`。该例预绘的 801 个采样位置相邻画面都不同。
- 每块一条原生状态图。分块时，画面连续相同的采样值共用一帧，画面变化时才写入新的数值阈值。按合并后的实际帧数计算，每块最多 255 帧，缺失帧也占一个位置。若变化集中在某一块，可调整分块方向或增大 `step`。
- 编译时逐帧绘制。裁边或分块时，保留的各帧按裁边、分块去重后的 RGBA 数据合计，单控件上限 128 MiB。每块写出前再补齐到共同边界，单页去重后的生成图片合计仍须在 128 MiB 内。计算量另按原框宽 × 高 × 采样值数估计，最多 2²⁸ 像素，既不裁边也不分块时最多 2²⁵ 像素。
- 增加分块会增加控件和更新成本。小图、整幅都变化的指针通常不值得拆开。请用 `inspect --details` 比较实际文件大小和图集帧数。`images="auto"` 在手环 9 上会保持同一个图案的真彩混色方式。

### 连续秒针

在 Watch S3 和 REDMI Watch 6 上，同屏绑定秒值的系统文字或慢速控件会让连续秒针变成一秒一跳。可让系统文字只显示时分，或在本地字体数字和指针上使用相同的 `refresh-ms`。手环 11 的 4.100.179 固件上同屏显示系统秒值也能连续走针。数字、状态图、进度、指针、动态本地文字和系统文字均可用 `refresh-ms` 请求 1–65535 毫秒的刷新间隔。省略时使用默认值。实际刷新率取决于固件，系统文字也可能只在数据变化时更新。

复现时复制 Mint 工程，把 Orbit 的 `hour.png`、`minute.png`、`second.png` 放入副本的 `images/`，将下文保存为 `Sweep.vwf`，执行 `velalab build Sweep.vwf --target xmws3`。

```xml
<watchface id="87010061" name="Sweep" version="65547">
  <screen preview="images/xmws3.png">
    <hand value="{hour}" src="images/hour.png" style="transform-origin: 7px 74px"/>
    <hand value="{minute}" src="images/minute.png" style="transform-origin: 5px 105px"/>
    <hand value="{second}" refresh-ms="16" src="images/second.png" style="transform-origin: 3px 118px"/>
    <text refresh-ms="16">{hour:D2}:{minute:D2}:{second:D2}</text>
  </screen>
  <style>
    @font-face { font-family: Dial; src: url("fonts/Dial.ttf"); }
    hand { center: 50% 40%; }
    text { top: 69%; height: 60px; text-align: center; font-family: Dial; font-size: 40px; color: #7EE6C5; }
  </style>
</watchface>
```

## 排版、交互与实时条件

| 元素 | 适用场景 |
| --- | --- |
| `row` | 编译期横排。`justify-content` 控制整行水平位置，`align-items` 控制每个子项的垂直位置，均可选 `start`（默认）、`center`、`end` |
| `column` | 编译期纵排。`justify-content` 控制整列垂直位置，`align-items` 控制每个子项的水平位置 |
| `panel` | 运行时保留的局部坐标框。可设置整组点击，可嵌套。固定布局超过 10 个成员时自动拆成子组 |
| `tap` | 独立的透明按钮，显式设置宽高，例如 `<tap action="timer" style="width:96px; height:72px"/>` |
| `choose` | 固件按当前数据选择分支。单数据源图层也可用于缺少 `conditional_groups` 的机型。放在页面顶层，或经 `group` 展开后位于顶层 |
| `options` | 顶层的可编辑组件。用户长按表盘进入编辑，按机型选择候选内容或位置 |

`when`、`otherwise` 和 `choice` 的位置相对外层 `choose` 或 `options`，成员位置相对该分支或候选项。分支的点击范围随它的布局框移动，子项仍可单独点按。例如[卡片](../compilers/watchface/fixtures/card.xml)在 (95, 145) 放一个 60×40 的分支，两种动作都只覆盖 x=95…154、y=145…184。共用的电量文字在 (95, 151)。

`row` 和 `column` 先按 `media` 选择子项，再沿排列方向累加各自的宽度或高度和中间的 `gap`。默认框和父框一样大，也可以显式设置宽高。两者可以嵌套，也可用于 `bitmap`。下面将时钟、仅在圆屏出现的星期和带点击动作的步数在整屏居中。去掉星期时，不会留下空行或多余的间距。

```xml
<column style="justify-content:center;align-items:center;gap:8px">
  <text style="height:64px;font-size:54px;text-align:center">{hour24:D2}:{minute:D2}</text>
  <text media="(shape:round)" style="height:32px;text-align:center">{weekday_cn}</text>
  <panel action="steps" style="width:164px;height:36px">
    <text style="height:100%;text-align:center">{steps} / {step_target}</text>
  </panel>
</column>
```

仪表按布局框占位，和指针图宽无关，旋转组用旋转后的外框。子项的 `left`、`top` 和 `translate` 只移动该项，不改变占位。内容超出时仍按指定边缘或中心对齐。点击区和各套可选位置一同移动。固件不会在数字变化时重新计算行列。

`panel`、`when`、`otherwise`、`choice` 可写 `flex-direction: row` 或 `column`，让固件按实时内容自动排版。`justify-content`、`align-content`、`align-items` 分别控制主轴、交叉轴和成员对齐，支持 `start`、`center`、`end`，`gap` 范围为 -511 到 511px。固件自动排版限 10 个直接成员，每个成员从 (0, 0) 开始。更多成员可以写在子面板中，或用 `row`、`column` 和固定坐标在编译期定位。`group` 仍会展开。多段本地文字按一个文字框排版，`gap` 不会插到冒号或单位两侧。指针按整个表盘框占位，建议给它和文字明确的宽高。旋转后的图集锚点若超出左上边界，请放进有足够余量的固定尺寸 `panel`。

`action` 可写在 `tap`、`image`、`rect`、`vector`、`path`、`ticks`、`hand`、`gauge`、`line`、`arc`、`panel`、`choice`、`when` 和 `otherwise` 上。息屏不接受点击动作。常用动作有 `steps`、`hrm`、`weather`、`timer`、`stopwatch`、`settings`、`alarm`、`calendar`，更多见[动作表](../compilers/watchface/src/engine/project/actions.rs)。`app:org.vela.keytrial` 打开已安装快应用。`lua:lua/Stop.lua` 打开表盘内的独立脚本页。请核对目标对应的 `workout_shortcuts`、`quick_app_shortcuts`、`lua_shortcuts` 和设备上实际安装的应用。

```xml
<choose style="top: 40%; height: 48px">
  <when test="{second_ones} &lt; 5">
    <text>{month:D2} / {day:D2}</text>
  </when>
  <otherwise>
    <text>{second:D2} SEC</text>
  </otherwise>
</choose>
```

从上往下匹配，最后一个必须是 `otherwise`，源码共 2–255 个分支。每组的原生分支数上限是 `targets` 的 `max_branches`，含默认项。超过上限或目标没有原生条件组时，编译器会尝试把这一组转为[单数据源图层](#单数据源图层)，不影响同页其他组。不能等价表示时会指出源码位置。

开启表盘编辑时，`conditional_editing` 表示第一套样式的主屏可以保留原生条件组。Watch S3 固件 4.8.0 安装时会拒绝这个组合。编译器对首屏尝试单源图层，例如[移动倒计时按钮和变色块](../compilers/watchface/fixtures/edit.xml)。要在多样式工程使用轮换或多字段比较，可将它写在后续样式，首屏用 `media="(theme: A) and (lacks: conditional_editing)"` 配一套不同内容，`A` 换成第一套样式名。不开编辑的单主屏可直接使用原生条件组。增加配色、可移动组件或第二套样式都会启用编辑。

用整数值比较，支持 `==`、`!=`、`<`、`<=`、`>`、`>=`，`and` 优先于 `or`。小于号在 XML 中写 `&lt;`。括号可改变优先级。例如按**当天**的星期判断，周一到周五在 22 点后或 6 点前显示 Quiet。`weekday` 的 0 是周日，1–6 是周一到周六。

```xml
<choose style="top:60%;height:50px">
  <when test="{weekday} &gt;= 1 and {weekday} &lt;= 5 and ({hour24} &gt;= 22 or {hour24} &lt; 6)">
    <text>Quiet</text>
  </when>
  <otherwise><text>{hour24:D2}:{minute:D2}</text></otherwise>
</choose>
```

同一套语法也用于单数据源图层。原生条件记录只有两层，每行最多 16 个比较。编译器会计算两种等价写法，尽量减少记录数。连续的 `and` 或 `or` 可以跨行，多个 `!=` 可以各用一行。若两种写法都超出设备容量，请拆成更小的条件。

### 按应用选择入口

`(app: 包名或路由名)` 检查目标固件能否转发这个应用请求。`(lacks-app: 包名或路由名)` 用于另一套布局。编译时无法得知用户装了哪些应用，缺少应用时固件可能留在表盘。需要换标签时把整个面板放在 `media` 内。

```xml
<panel media="(app: com.vela.calculator)" action="app:com.vela.calculator"
       style="left:50%;translate:-50% 0;top:140px;width:144px;height:56px">
  <text>计算器</text>
</panel>
<panel media="(lacks-app: com.vela.calculator)" action="timer"
       style="left:50%;translate:-50% 0;top:140px;width:144px;height:56px">
  <text>倒计时</text>
</panel>
```

- `targets` 的 `quick_app_shortcuts` 表示支持普通包名。`quick_app_routes` 列出固件内的短名称和目标包名。两者均可写在 `app:` 后，区分大小写。
- `action="app:wechat"` 和 `action="app:com.tencent.wechatrtos"` 写出原厂短名称 `wechat`。S4 41mm 只能按这个名称找到微信客户端。单写 `action="wechat"` 指向系统支付入口。
- `app:micar` 在不同目标上会解析成不同包名。`app:appsMarket`、`app:watchfaceMarket` 只见于 S5 41mm。三种路由都有解析证据，尚未验证抵达目标页面。

### 点按选择时区

`action="timezone"` 在当前表盘打开系统时区列表。用户选好后，`world_city`、`world_hour24`、`world_minute` 和 `world_second` 会一起变化。`worldclock` 仍然用于启动世界时钟应用。以下片段放在正常页，`Dial` 用 [Mint](#mint-自定义字体时钟) 的 `@font-face` 声明。

```xml
<panel media="(supports: timezone_picker)" action="timezone"
       style="left:50%;top:50%;translate:-50% -50%;width:176px;height:84px">
  <rect style="width:100%;height:100%;background-color:#132A40"/>
  <text value="{world_city}" labels="abbr"
        style="height:40px;font-family:Dial;font-size:30px;text-align:center"/>
  <text style="top:44px;height:32px;text-align:center">{world_hour24:D2}:{world_minute:D2}</text>
</panel>
```

- 把点击区放在页面顶层，可写在 `panel`、`image`、`rect`、`path` 或独立的 `tap` 上。无需长按、缩略图或编辑入口。跨设备的日期卡片替代方案见 [Zone](../compilers/watchface/fixtures/zone.xml)。
- `labels="abbr"` 生成 43 帧状态图集。`sources --target xmb11` 里 `4014` 的 `abbreviations` 数组按同一编号排列。自绘图标可用 `atlas`，需要自定义地名时改用逐帧的 `text`。同一城市可能有多个编号，不能用缩写反推时差。部分固件的列表时差与第二时钟实际读数有出入。

### 按运动项目选择入口

单写 `action="workout"` 打开列表。`workout:cycling` 与 `workout:6` 都直接打开户外骑行。查询 `velalab watchface workouts --target xmb11 --json` 可得该目标接受的 `name` 和 `id`。不指定目标时列出全集。登山用 `climbing`（4），徒步用 `hiking`（15），跳水用 `diving`（110），浮潜用 `snorkeling`（112）。具体行为由设备决定。例如游戏（811）在一款 S5 固件上会直接进入计时，请给按钮标明用途。

`(supports: workout_shortcuts)` 表示能带运动参数。要确定具体项目，用 `(workout: 项目)` 或 `(lacks-workout: 项目)`，支持名称和十进制编号。无此运动时可以换成另一种运动或普通列表。节点和 CSS 使用相同的测试。见[跨设备运动入口](../compilers/watchface/fixtures/workouts.xml)。

```xml
<tap media="(workout: track_run)" action="workout:track_run"
     style="left:20px;top:140px;width:144px;height:56px"/>
<tap media="(lacks-workout: track_run)" action="workout"
     style="left:20px;top:140px;width:144px;height:56px"/>
```

### 再次进入分支时轮换面板

给 `when` 或 `otherwise` 加 `cycle`，直接列出至少两个 `panel`。例如在分钟的前半段轮换三个快捷入口，后半段持续显示时间。设备只需一个条件，分支里的所有面板都能使用原生文字和动作。

```xml
<choose style="left:50%;translate:-50% 0;top:42%;width:164px;height:54px;text-align:center">
  <when test="{second} &lt; 30" cycle="forward">
    <panel action="timer"><text>Timer</text></panel>
    <panel action="alarm"><text>Alarm</text></panel>
    <panel action="stopwatch"><text>Lap</text></panel>
  </when>
  <otherwise><text>{hour24:D2}:{minute:D2}</text></otherwise>
</choose>
```

- `forward` 正序，`reverse` 逆序，`random` 由固件抽取，允许重复。在只有一个判断和默认分支的情况下，持续满足条件不会每秒轮换。进入另一分支后再回来，原分支会接着转。
- 每个分支单独记序号。刚创建条件组时，当前分支先显示第一个面板。后续切换先改变目标分支的序号，再取面板，包括首次进入一个尚未显示过的分支。例如刚创建时显示时间，下一次进入上例的正序分支会从 Alarm 开始。休眠或切换表盘后设备可能重建条件组。要让画面严格对应某个秒数，用普通 `when` 直接判断。
- 面板位置相对分支，可分别设置 `action`、旋转或自动排版。每个轮换分支的面板数上限也为 `max_branches`。计数在 `media` 过滤后进行。轮换依赖 `conditional_groups`。必须用状态图的页面请用 `media` 另选内容。
- 一次随机选择对应整个面板。若常驻读数把面板分成上下两层，独立的随机记录无法保证同时选中同一项，编译器会要求把共用读数移到组外。

### 切换时的读数

电量、步数等读数可以只出现在部分分支，也能换颜色、换位置或改变显示方式。最简单的做法是把同一读数的所有用途放进**同一个** `choose`。以下两种写法都适用于有 `conditional_groups` 的目标。

```xml
<!-- 电量是唯一的切换条件。切到红字时，读数本身也在更新。 -->
<choose style="top:45%;height:52px;text-align:center">
  <when test="{battery} &lt; 20"><text style="color:#ff4433">{battery}%</text></when>
  <otherwise><text>{battery}%</text></otherwise>
</choose>
```

[轮换电量和步数](../compilers/watchface/fixtures/swap.xml)改用秒个位控制。在这种写法中，同一组内可以多次使用电量，例如同时放数字和进度条。若还要在别处显示电量，优先让它也属于这次切换。固件换组时会重建控件。若旧订阅还在，未变化的数据可能不会重新推送，新控件就会显示 0。

- 编译器按页面检查文字里的每个字段、数字、图集、进度、指针、量程上下限和其他分支的条件。个位、十位和完整数值共用同一读数。可选组件的每种选择都要成立。
- 两张卡片可以分别设位置、大小和动作。把两个 `choose` 连续写在同页，共享电量、步数等需要重新采样的读数时，编译器可以把它们放入同一个原生条件组。判断和顺序相同就逐项合并。判断不同也可以共用，例如 [Duet](../compilers/watchface/fixtures/duet.xml) 上卡按秒个位变化，下卡按分钟个位变化。两卡的四种组合都保留各自的动作和绘制顺序。
- 不同判断的组合要能放进目标的 `max_branches` 和条件表。若都比较同一个有界时钟字段，可以只写可能出现的组合和默认项。中间插入其他控件、使用 `cycle`，或判断不同且有滚动文字、动画或应用控件时，不会合并。常驻的第三处订阅仍会影响读数。
- 唯一的条件源是电量时，同页面还可有常驻电量。若条件同时依赖电量和秒数，秒数的变化也可能重建控件，此时不能依赖电量通知。
- 活动数据（步数、距离、热量、站立、运动分钟）与活动目标（步数、热量、站立、运动时长）使用两份缓存。只显示目标不能让步数持续更新，反过来也一样。四种活动进度都能保持两份缓存更新。
- 若某类读数只在分支里短暂出现，编译器会从这一类中挑选未占用的字段，生成一张 1×1 透明的单帧状态图维持订阅。两类都需要时优先共用一条进度记录。常驻控件或条件已经保持相应缓存时，不重复生成。没有空闲字段时，请将一个读数或进度放在条件组外。
- 时钟可以反复使用。蓝牙状态、闹钟等读数缺少可靠的切换初值，请放在分支外。各分支相同位置、样式、顺序的读数可以保持常驻，前后图层仍按原顺序绘制。自动排版的容器会整体处理。参见 [Shift](../examples/watchface/shift/Shift.vwf)。
- 当前天气与条件组同页时查 `conditional_weather`。Watch S3 和 REDMI Watch 5 eSIM 的部分固件在换组时把 23°C 读成 5888，即使条件只看时间。编译器对含当前天气的这类页面改用下文的状态图。需要动态切换文字或动作时，按 `media="(supports: conditional_weather)"` 选择布局。单独的预报、日出日落及其他页面不受这项限制。

### 单数据源图层

**按数值切换图片或颜色**也可用于 `conditional_groups=false` 的机型。所有条件引用同一个整数，变化的部分可用图片、矩形、路径、本地字体固定文字，或**同一数据源的图集及位图数字**。各分支可以用不同的层数、位置和尺寸。编译器按绘制顺序合成原生状态图，用透明帧隐藏其他分支的内容，无数据时显示 `otherwise`，实际的 0 仍参加比较。每个分支中位置、样式、顺序都相同的时钟、电量、步数、点击区或整个面板可以夹在图层中，编译器会让它们保持常驻。例如把[卡片](../compilers/watchface/fixtures/card.xml)的两个动作都写成 `action="timer"`，在手环 9 上也可换底色、读电量并打开倒计时。按条件更换动作、移动系统动态文字或使用多个数据源判断仍需完整条件能力。

```xml
<choose style="left:40px;top:160px;width:80px;height:8px">
  <when test="{battery} &lt; 20">
    <rect style="width:80px;height:8px;background-color:#ee4455"/>
  </when>
  <otherwise>
    <rect style="width:80px;height:8px;background-color:#38dd99"/>
  </otherwise>
</choose>
```

低电量时数字变红，或把秒个位移到另一侧，可直接在分支里写 `digits` 或指定本地字体的 `text`，见 [Charge](../compilers/watchface/fixtures/charge.xml)。这里允许使用电量、湿度、降水概率、时分秒、月日等有明确小范围的非负整数，也可用独立数字位，像 `{steps_ones}`。每个分支可达的数值都要放得下。例如低于 20 的电量只用两格即可，其余时候要三格。

同一个有明确上界的两位读数，可以在条件和图层中混用整值、十位与个位。例如 [Seconds](../compilers/watchface/fixtures/seconds.xml) 用 `{second_tens} == 3 and {second_ones} &lt; 5` 将 30 至 34 秒的整秒数字改成金色，再按 `{second} &lt; 30` 决定另一行显示个位还是十位。编译器用整值索引图片，只在跨数位时展开有效范围。时、分、秒、百分秒、月和日等带对应数位的字段适用。`hour` 与 `hour24` 是两个不同字段。年和步数总值超出这套枚举范围，不能把它们的不同位组合成一个状态表。

编译器按每个字形可能出现的位置生成状态图。数字和单位直接复用原图，保留对齐、前导零、字距、刷新间隔和缺失值显示。位图单位需与数字等高，数字间距需让下一个字形向右前进。此方式不支持旋转数字、小数、负数或任意步数总值。保持读数不变、只变背景可减少记录数。系统字体不允许在这类分支里变色，可用 `media="(supports: conditional_groups)"` 选择完整条件组，另给其余设备指定本地字体。

同源图集可以改位置、旋转角度和帧表。例如判断湿度小于 20，低湿时把图标放左边并在 7 处换帧，其余时候放右边，只给湿度 55 一幅特殊图。没有湿度时进入 `otherwise` 的 `missing`。每个图集的序号、`at` 阈值或 `value` 精确匹配、`default` 和 `hide-missing` 保留各自的含义。编译器会合并相邻的相同图片，每个位置最多 254 个数值区间，另留一帧给无数据。

```xml
<choose style="top:140px;height:44px">
  <when test="{humidity} &lt; 20">
    <atlas value="{humidity}" style="left:40px">
      <frame at="0" src="images/n1.png"/>
      <frame at="7" src="images/n2.png"/>
    </atlas>
  </when>
  <otherwise>
    <atlas value="{humidity}" style="left:110px;rotate:90deg">
      <frame value="55" src="images/n5.png"/>
      <default src="images/n6.png"/>
      <missing src="images/n7.png"/>
    </atlas>
  </otherwise>
</choose>
```

### 整组旋转

固定排版的 `panel` 和 `group` 可用 `rotate: 90deg`、`-90deg` 或 `180deg`。正数顺时针。子项按照原来的宽高定位，整个组旋转后再放到 `left`、`top`。转 90° 时宽高交换，`translate` 的百分比及外层 `row`、`column` 按交换后的尺寸计算。可以嵌套。整块可点用 `panel action="timer"`，只点小图标可用 `group` 配合内部的 `tap`。

例如在手环 11 的 `screen` 内加入以下卡片，素材取自 [Orbit](../examples/watchface/orbit/images)。卡片转完是 88×184 像素，秒针、秒数、进度、图标、动画继续独立刷新，点卡片进入倒计时。

```xml
<panel action="timer" style="left:14px;top:163px;width:184px;height:88px;rotate:90deg">
  <rect style="width:100%;height:100%;background-color:#162137"/>
  <arc value="{second}" max="60" style="width:72px;height:72px;top:8px;radius:30px;stroke-width:4px;color:#24D9A8;background-color:#42596E"/>
  <hand src="images/needle.png" value="{second}" style="width:72px;height:72px;top:8px;transform-origin:4px 37px"/>
  <image src="images/hub.png" style="left:27px;top:35px"/>
  <atlas value="{second_ones}" style="left:72px;top:7px">
    <frame at="0" src="images/timer0.png"/>
    <frame at="3" src="images/timer1.png"/>
    <frame at="6" src="images/timer2.png"/>
    <frame at="9" src="images/timer3.png"/>
  </atlas>
  <digits src="images/n{digit}.png" value="{second}" cells="2" leading-zero="true"
          style="left:128px;top:15px;text-align:center"/>
  <animation interval-ms="260" play="ping-pong" style="left:133px;top:55px">
    <frame src="images/pulse0.png"/>
    <frame src="images/pulse1.png"/>
    <frame src="images/pulse2.png"/>
  </animation>
  <line value="{second_ones}" max="9" marker="images/dot.png"
        style="left:74px;top:69px;width:98px;height:12px;from:5px 50%;to:93px 50%;stroke-width:3px;color:#EF8B67;background-color:#57627B"/>
  <text media="(supports: rotated_system_text)" style="left:69px;top:52px;width:58px;height:19px;text-align:center;font-size:12px">TIMER</text>
</panel>
```

在同一屏复制这块卡片，分别设置 `left, top, rotate` 为 (14px, 68px, 0deg)、(110px, 163px, -90deg)、(14px, 355px, 180deg)，即可同时检查四个方向。要测试小热点，把第三张卡的 `panel` 改为 `group`，去掉 `action`，末尾加上 `<tap action="timer" style="left:72px;top:7px;width:50px;height:48px"/>`。

组内不支持固件动态重排、条件组或可编辑组件。可以反过来把旋转好的卡片放进 `when`、`choice` 或外层自动排版的 `panel`。系统平面文字依赖 `rotated_system_text`，其他机型可选本地字体。

## 设备端编辑

- 用 `<options default="Timer" focus="images/focus.png">` 定义一组自选内容。每个 `choice` 写唯一的 `name`、固定缩略图 `thumbnail`，内部摆放真实控件。允许为选项附加 `lang-zh-cn` 等译名、独立 `focus` 和 `action`。`default` 引用 `name`，缺省选第一项。
- 通常提供 2 项到 `max_choices` 项。只换位置时可以只留一项。在 `options` 里列出 2–15 个 `<position style="left:0;top:86px"/>` 这样的点，相对组件原位定位，第一点为默认位置。设备通过一个位置序号同步切换，第一套样式需含可移动组件，各可移动组件要提供一致的点数和对应顺序。其他固定组件可保持原位。
- 只换位置时可用一个普通 `panel` 代替所有 `choice`，省掉 `name`、缩略图和焦点图。下方倒计时按钮的横坐标由 `options` 决定，纵坐标随位置选择变化。同页的固定时区卡保持原位。若还想移动时区卡，给它单独写一组 `options`、同样数量的 `position` 和一个 `<panel action="timezone">`。时区卡自身无法生成位置菜单，需要同页的普通可移动组件。

```xml
<options style="left:50%;translate:-50% 0;width:100px;height:44px">
  <position style="top:96px"/>
  <position style="top:300px"/>
  <panel action="timer">
    <rect style="width:100%;height:100%;background-color:#184360"/>
    <text style="height:44px;text-align:center">TIMER</text>
  </panel>
</options>
```

- `link="1"` 到 `"9"` 让不同页面共享用户选择，需 `linked_options`。同一编号的候选按 `name` 对应，编译器会对齐顺序及默认项。息屏的 `options` 需要主屏对应项。参考 [Duo](../examples/watchface/duo/Duo.vwf) 的时间和电量两张卡片。联动编号和可选位置不能在同页混用。
- 在主屏加 `colors="#7EE6C5 #FFB96C"`。本地字体或进度设 `color: palette`，矩形可用 `background-color: palette`。图片路径 `images/{color}/ring.png` 依次取 `7ee6c5` 和 `ffb96c` 目录的等大图片。整盘最多 32 色。预览、选项缩略图与焦点图保持固定。
- `(palette:variants)` 选用按页切换图片的目标，支持[多色 SVG](#svg-跟随配色) 和 `{color}`。`(palette:global)` 选用全局换色目标。`(palette:none)` 选用未开放配色的目标。要让两种可换色的设备共用一个主屏，可写 `<screen media="(palette:variants), (palette:global)" colors="#f63 #09c" preview="#cover">`，另给 `(palette:none)` 一张不写 `colors` 的主屏。
- 手环 8 Pro 可编译单主屏的全局换色。用默认的 `auto` 或 `i8-rle`，主屏至少有一处使用 `palette` 的本地字体或单色图形。例如将时间字形和冒号一起换色，背景图保持原样。息屏要写固定颜色，不能用 `{color}` 切换整张图片。已核对内置表盘格式，尚未在设备上验证切换。REDMI Watch 4 暂未开放配色。

## Lua 和 Rive

`lua` 和 `rive` 是页面直属入口，每页各至多一个，可与原生内容同屏。编译器自动打包本次目标启用的入口和 `action="lua:…"` 引用的文件。VWF 不扫描 `app/`，脚本和动画的目录名可以自行选择。

在根元素下用 `files` 声明脚本动态加载的模块、图片等依赖。`src` 可指向单个文件或整个目录，目录会递归打包。下例仅在 `xmb10` 上打包两个脚本及 `icons/` 中的素材。

```xml
<watchface id="921736409" name="Counter">
  <files src="lua/helpers.lua" media="(target: xmb10)" />
  <files src="icons/" media="(target: xmb10)" />
  <screen preview="cover.png">
    <text>{second:D2}</text>
    <lua src="lua/main.lua" media="(target: xmb10)" />
  </screen>
</watchface>
```

同一作品的各页共享脚本资源。编译器在版本目录下保留相对路径，例如 `v65537/lua/main.lua`。某个目标没有启用脚本、脚本动作或 Rive 入口时，`files` 不打包。FPRJ 仍按 EasyFace 的 `app/` 约定收集资源。

`lua-images` 写在根元素，用法见[脚本资源](../compilers/watchface/AUTHORING.md)。脚本自行创建 LVGL 对象，安排透明背景、坐标、计时与触摸。CSS 只作用于原生布局，Lua 不能按这里的 XML id 查找控件。

### 脚本内切页与原生跳页

[Pocket](../examples/watchface/pocket) 里有三个不同的操作边界。

1. `<lua src="lua/main.lua" media="(supports:lua_entry)"/>` 让固件执行一个入口。原生 `{hour24:D2}:{minute:D2}:{second:D2}` 在卡片外独立刷新。不支持脚本的目标改用步数和电量面板，构建时排除所有脚本文件。
2. [main.lua](../examples/watchface/pocket/lua/main.lua) 按 `lv.HOR_RES()` 和 `lv.VER_RES()` 放置卡片。只在初始化时创建三个视图、绑定各按钮的 `lv.EVENT.CLICKED`。切换时给旧容器加 `lv.FLAG.HIDDEN`，移除新容器的同一标记。两个计数器是脚本内变量。返回主页再进入时保留数值，不承诺入口销毁后仍保存。水滴使用 `SCRIPT_PATH .. "drop.bin"`，由 `lua-images="native"` 将声明的 PNG 按设备色深转换。
3. 底部的 `<panel action="lua:lua/guide.lua" media="(supports:lua_shortcuts)">` 交给原厂系统打开独立的 [Guide](../examples/watchface/pocket/lua/guide.lua)。右滑返回。其余设备用 `(lacks:lua_shortcuts)` 提供倒计时。这个能力只影响独立入口，前两项没有这项依赖。

从仓库根目录执行 `velalab build examples/watchface/pocket --target xmb10`。安装后依次点 COUNTERS、WATER、+ 1、BACK、BREAKS、+ 1、BACK、HOME。主页应显示 1 cup 和 1 break。

要检查混排，请用 [Layers 的脚本](../examples/watchface/layers/lua/main.lua) 和 `xmb10`，唤醒后隔一两秒截两帧，同时观察原生秒值与脚本计数。位图字形要看截图，`widget-tree` 不会把它们还原成字符串。交付前请在自己的目标上复核，尤其注意同尺寸设备的文字、脚本和实时条件差异。
