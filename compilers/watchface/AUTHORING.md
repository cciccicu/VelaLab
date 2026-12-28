# 编写表盘

所有入口都由同一个 Rust 编译器检查设备能力、布局和资源引用。指定控件的位置和大小时使用目标屏幕像素。编译器不更改画布比例。

## EasyFace 工程

在 `.fprj` 根元素声明 `xmlns:v="urn:velalab:watchface"` 后可使用下文的扩展属性。一个只需要预览图 `images/cover.png` 和静态图 `images/star.png` 的 Watch S3 工程如下。预览可用 326×326，画布为 466×466。

```xml
<FaceProject DeviceType="362" xmlns:v="urn:velalab:watchface" v:format="auto" v:version="65537">
  <Screen Title="夜航" Bitmap="cover.png">
    <Widget Name="star" Shape="30" Bitmap="star.png" X="17" Y="52"/>
    <Widget Shape="33" X="93" Y="192" Width="280" Height="82"
            Data_Src_List="@hour|@minute" Format="{0:D2}:{1:D2}"
            v:font="system" v:size="52" Alignment="1" Color="FFFFFF"/>
  </Screen>
</FaceProject>
```

- XML 文档含一个 `FaceProject`、一个或多个 `Screen`，子元素为有序 `Widget`。UTF-8 可带 BOM，UTF-16 支持 LE/BE 和可识别的无 BOM 起始字节，也接受声明为 GBK、GB2312 或 GB18030 的文本。有些公开工程保存为 UTF-8 后仍有 `encoding="utf-16"`，遇到文件开头为逐字节 ASCII `<?xml` 时严格按 UTF-8 解析。拒绝无效编码、DTD、未知节点、未实现的属性及不匹配的 `xsi:type`。
- 工程图片从各页自己的 `images/` 读取，支持多级相对路径，反斜杠统一为斜杠。优先原拼写，找不到时接受唯一的 ASCII 大小写匹配。禁止上级目录、绝对路径、链接资源、Windows 保留设备名。PNG 支持调色板和 tRNS、灰度、RGB、RGBA，16 位样本按 `(x+128)/257` 整数除法缩到 8 位。用 `v:animation` 单独指定动画，不做 ICC 校色。
- 主屏 `Title` 按 UTF-8 计最多 64 字节，允许为空。`X/Y` 默认 0，叠加后须落在 i16 内。给出 `Width/Height` 时须在 1..65535。`Alpha` 检查 0..255，对照中不改变普通图片和 Lua 负载。像素透明度按 PNG 和目标格式处理。`Visible_Src` 默认为 0，部分可见性信号可转换为双帧图集，见下文。

`standard` 使用设备默认编码。`v:format="auto"` 使用完整样式目录，逐图或按整套图集选择真彩和无额外量化损失的索引色。明确选 `i8-rle`、`i8-raw` 时会把超过 256 色的素材量化。渐变或半透明细节明显时优先使用 auto。选择 truecolor 系列则按设备写入压缩或未压缩的原生真彩图。

### 数字、图标与动画

用 `velalab-watchface sources` 查询名称、编号、XML 名和可用的 Lua 键。比如 `@hour` 在 .fprj 对应 `0811`，在 Vela XML 可写 `timeHour` 或 `1108`。不要跨入口照搬编号，通用写法是 `@hour`。传感器数据由固件、配对状态和权限决定。

- Shape 30 读取 `Bitmap`。给静态图命名 `unit_ref[temp]`，可作为同页唯一名为 `temp` 的数字控件的单位图。Shape 44 用 `Width`、`Height`、`Color`、`Alpha` 绘制矩形。
- Shape 32 用 `Value_Src`、`Digits` 和 `BitmapList`。列表以竖线分隔，按 0..9、负号、小数点排序。整数可省略小数点。也可直接使用相对工程目录的 TTF 或 OTF。数字总格数为 1..15，小数用 `v:decimals="1"` 或 2，总格数包含小数点。小数源也接受高四位为精度的 Digits。用 `v:trailing-zero="0"` 去掉小数末尾零，`Blanking="1"` 省略整数前导零。Alignment 的 0/1/2 分别为左、中、右，X 为整行最大宽度的左端，固件用数字格宽计算对齐锚点，Spacing 为有符号字距。
- Shape 31 用 Index_Src 选择帧。普通列表按 0 递增，带索引的列表需严格递增。Shape 1000 对应天气，1001 对应星期，星期从周日 0 开始。用 `v:missing="unknown.png"` 单设无数据时的帧。零值、天气编号 99 和无数据是不同情形。数字、选择图集、仪表和进度可用 `v:refresh-ms="100"` 请求刷新，范围 30..1000 毫秒。温度可用 `v:match-unit="1"` 按系统单位显示对应的摄氏或华氏控件。
- 所有图集最多 255 个等大帧。Shape 41 的 `BitmapList="eye{00,05}.png"` 包含 00..05 六帧。动画可写 `Name="anim_spin[2@80]"`，也可用下例的扩展属性。自动合成 GIF 和 APNG 的局部帧、透明叠加与清屏，按固定间隔展开，若过长请用 `v:interval-ms` 指定统一间隔。`v:repeat="0"` 表示循环，播放顺序为 forward、reverse 或 ping-pong。息屏页不接受帧动画。
- `Name="icon_angle[450]"` 代表顺时针 45 度。选择图集只支持整数度，旋转中心为图片中心或 `v:pivot="8,16"`。数字角度的单位是十分之一度。

```xml
<Widget Shape="32" X="14" Y="24" Digits="2" Value_Src="@hour"
        v:font="fonts/digits.ttf" v:size="42" v:color="FFA275"/>
<Widget Shape="31" X="18" Y="98" Index_Src="@battery" v:missing="offline.png"
        BitmapList="(0):low.png|(20):half.png|(80):full.png"/>
<Widget Shape="31" X="26" Y="174" v:animation="pulse.apng" v:play="ping-pong" v:repeat="0"/>
```

### 分组索引

```xml
<Widget Shape="31" X="18" Y="32" Index_Src="3031" DefaultIndex="3"
        BitmapList="(0,3/5):sun.png|(1,2):cloud.png|(6):rain.png"/>
```

这与逐项写 `0→sun、1→cloud、2→cloud、3→sun、4→sun、5→sun、6→rain` 编译结果一致。圆括号中的逗号表示多个整数，斜杠表示含两端的闭区间。仅采用分组写法时按数值升序展开，拒绝重复、倒序区间或超出容量的展开。原有逐项图集保留声明顺序。`DefaultIndex` 可为有序阈值之间的示例值，不据此合成新的帧。

### 文字与绘制

`Shape="33"` 使用 `v:font="system"` 时由设备排字。字号为 12..96。可组合 `{0}`、`{1:D2}`、`{2:F1}` 等字段，对应 Data_Src_List 中的文字、整数或小数。普通排版用 Width、Height，弧线用 Radius、StartAngle 和 EndAngle。用 `v:weight` 选 normal、medium、bold，`v:overflow` 支持 wrap、dots、scroll、scroll_circular 和 clip，`v:line-gap` 设置行距，`v:radial` 在弧线上选 top、center、bottom。设备差异见 [PROFILES.md](PROFILES.md)。

本地字体可预绘常量、多字段数字和状态文字。给单个变量加 `v:values="0:关闭|1:连接"` 可将编号替换为指定文字。编译时须有对应字形，字体文件无需安装到设备。固定排列用 Shape 39，动态重排用后文的 row 和 column。

### 仪表、缓存序列和状态图

```xml
<Widget Shape="43" Width="48" Height="48" Origo_x="24" Origo_y="24"
        Pointer_Bitmap="hand.png" Pointer_Rotate_xc="3" Pointer_Rotate_yc="20"
        StartAngle="-110" EndAngle="110" Range_Val_Src="0841" Range_Max="100"
        Render_Height_Quality_En="1"/>
<Widget Shape="42" Width="48" Height="48" Foreground_ImageName="brush.png"
        StartAngle="0" EndAngle="360" Range_Min="0" Range_Max="100"
        Range_Val_Src="1021" Rotate_xc="24" Rotate_yc="24" Radius="20"
        Line_Width="3" v:render="frames"/>
<Widget Shape="41" Name="anim_blink[3@120]" BitmapList="eye{0,5}.png"/>
<Widget Shape="44" Color="70A0FF" Alpha="192" Width="6" Height="6" Visible_Src="2041"/>
```

- Shape 27 的时、分、秒针用 HourHand_ImageName、MinuteHand_Image、SecondHand_Image 及各自的 HourImage_rotate_xc、HourImage_rotate_yc 等局部轴心。表盘中心与局部轴心共同决定初始位置，单针同样适用。秒针可用名称后缀 `_smooth[45]` 指定毫秒。
- 29、42 支持进度背景与前景、正反向圆弧或 `Name="lineprogress_bar"` 直线。直线从 Rotate_xc、Rotate_yc 到 StartAngle、EndAngle 所指的终点。用 `v:marker="head.png"` 添加端点图，圆弧可写 `v:marker-radius="22"`，直线可写 `v:marker-offset="-4,-4"`。原生进度与 43 仪表可指定固定 Range_Min/Max 或动态 Range_Min_Src/Range_Max_Src。
- Shape 43 的默认输出是原生指针。设 `v:outside="hide"` 按左闭右开区间隐藏越界指针。步长大于 1、高质量重采样或 `v:render="frames"` 使用预绘图集，要求固定范围。原生控件用 `v:render="native"`，不支持的组合会报错。
- 30、44 和固定文字可使用 Visible_Src 状态，例如 `2041` 蓝牙连接、`1841` 睡眠、`3041` 锁定。静态分组的同一开关会传给子项。两个不同开关组合请使用支持条件的目标。

## 样式、配色和息屏

一个 `Screen` 就是一页。先确定页面关系，再选择资源编码。

- 普通单页工程只需在主屏写 `Title` 和 `Bitmap`。需要息屏时，在根目录的 `AOD/` 中只放一个同 DeviceType 的息屏工程。它在自己的 `images/` 下取图。不要把临时备份放到 AOD 目录。
- 有多个单独的项目文件时，在主工程写 `v:themes="light.fprj|dark.fprj"`。只读取指定的同目录工程，按列表排序。主工程有息屏时，各样式共用该息屏。版本、文件编码和 Lua 图片模式在主工程声明。
- 需要每个样式有自己的息屏页，或要提供可编辑的配色时，把多个 `Screen` 写在同一个文件中，选择 `v:format="auto"`、`i8-rle` 或 `i8-raw`。每个正常页有唯一的 `v:theme` 和预览图。息屏页写同名的 `v:theme` 和 `v:aod="1"`，放在对应正常页之后，省略预览。要么每种样式都配对，要么都没有息屏。编译器按正常页出现的次序排列样式，自动让每个息屏和相应的正常页相邻。不能再混用 AOD 目录和 `v:themes`。
- `v:colors="3ee5d1|4377fe"` 给出两种或更多 RRGGBB 颜色。在根节点声明默认值，也可在正常页单独声明。每个正常页可以有自己的菜单顺序，息屏沿用同名正常页。没有声明默认值时，省略颜色的页面只有固定样式。整个表盘合计最多 32 种颜色。
- 对可变图片写 `Bitmap="{color}/panel.png"`，编译器寻找 `images/3ee5d1/panel.png` 和 `images/4377fe/panel.png`。不同颜色的对应图须等大。普通 PNG 按作者提供的像素编码。本地字形的 `v:color="{color}"` 和矩形的 `Color="{color}"` 会生成所需的颜色。编辑缩略图与预览用固定图。
- 英文主标题和组件名可附加翻译。在 `FaceProject` 上写 `v:lang-zh-cn="棱镜"`，在某一候选项上写 `Name="Timer" v:lang-zh-cn="计时器"`。系统按当前语言读取，语言位置见 [locales.rs](src/locales.rs)。不能靠翻译控件名称切换作者绘制的正文。

### 可编辑组件、排版和点击

```xml
<Widget Shape="34" X="32" Y="300" v:options="1" v:default="Timer" v:focus="focus.png">
  <Widget Shape="34" Name="Alarm" v:thumbnail="alarm-icon.png" v:lang-zh-cn="闹钟"
          Width="148" Height="88" v:action="alarm">
    <Widget Shape="30" Bitmap="alarm.png"/>
  </Widget>
  <Widget Shape="34" Name="Timer" v:thumbnail="timer-icon.png" v:lang-zh-cn="计时器"
          Width="148" Height="88" v:action="timer">
    <Widget Shape="30" Bitmap="timer.png"/>
  </Widget>
</Widget>
```

以上控件用于完整样式目录。每个候选项有自己的缩略图和实际内容。`v:focus` 是用户编辑时的选中框。`v:default` 以原始 `Name` 指定首次使用的候选项，省略时显示第一个，不改变菜单顺序。已保存的设备设置可以覆盖默认值。

给分组指定 `Width`、`Height` 和 `v:layout="row"` 或 `column`，固件会按实时内容的宽高重新排列直接子项。子项的 X、Y 应为 0。`v:align` 与 `v:cross` 分别控制主方向和垂直方向的对齐，取 `start`、`center` 或 `end`。`v:gap` 支持 -511 到 511 的有符号间距。可以嵌套。给同一分组指定 `v:action` 会让整个矩形都能点按。单张图也可以用 `Name="btn_open[settings]"` 配合宽高。实际能打开哪些功能取决于手表系统和区域。

给顶层的 `v:options` 增加 `v:positions="13,340|13,83"`，可让用户移动组件。坐标是相对整块屏幕的绝对位置，每项在 0..1023 内。固件用第一套样式建立一个共用的位置菜单。第一套样式必须包含可移动组件，所有可移动组件都要提供同样数量的坐标，选项为 2..255 个。选择第几个位置时，同页可移动组件一起切换。固定组件保持原位。不能让两套组合完全相同。

除 `alarm`、`timer` 等系统功能外，`v:action` 还可写 `workout:walk`、`app:com.vela.calculator`、`lua:lua/Stop.lua`。后两项分别需要设备上已有的快应用和表盘自带的独立脚本。Lua 点击入口目前仅开放给 `xmb10`，各项能力见 [PROFILES.md](PROFILES.md)。

### 条件分组

在支持此功能的目标上，`Shape="34" v:choose="1"` 使固件按实时数据选择首个满足条件的子组。每个子组都用 `Shape="34"`，填写 `v:when="@second_ones &gt;= 3 and @second_ones &lt; 7"` 等表达式。支持与有符号整数作 `==`、`>`、`>=`、`<`、`<=` 比较，`and` 优先于 `or`，末项必须是 `v:when="else"`。小于号在 XML 属性里须转义。

分支能显示图片、时间日期、动画等。条件可用电量等数值，分支内显示的动态值只允许时间和日期。切换分支会重新创建控件，实测电量等订阅数据可能先变成 0，直至下次数据到达。把这些数据控件放到分组外，或让条件选择不同的静态图。可运行的例子见 [Journal](../../examples/watchface/journal/Journal.fprj)。

## 应用、Lua 与 Rive

```xml
<FaceProject DeviceType="567" xmlns:v="urn:velalab:watchface" v:format="auto" v:version="70120">
  <Screen Title="Kite" Bitmap="cover.png">
    <Widget Shape="34" Name="app_lua%2Fmain.lua"/>
  </Screen>
</FaceProject>
```

这个入口会运行 `app/lua/main.lua`。目录名中的斜杠在名称里写成 `%2F`。保持空分组，没有子控件。编译器按相对路径收集 `app/` 里的文件，脚本按原始字节打包。在 Lua 里用 `SCRIPT_PATH .. "clock/000.png"` 读取脚本旁边的资源。独立的息屏工程可引用同一目录的另一入口，也可以有自己的 `AOD/app/`。分段和唤醒示例见 [Kite](../../examples/watchface/kite)。

- 更新同一 ID 时应增大 `v:version`（无符号 32 位整数）。显式设置版本会让脚本和资源放在带版本号的安装目录，如 `v70120/`，独立息屏目录为 `a70120/`。这样可以避免部分系统覆盖较短脚本时残留旧文件末尾内容。必须使用固定路径时写 `v:app-paths="fixed"`。未指定版本时默认使用固定路径，独立息屏目录为 `_aod/`。显式选 `versioned` 时必须声明版本。
- 默认保留原始 PNG。用 `v:lua-images="native"` 自动按目标色深生成 LVGL 8 图片，也可选 `i8` 或 `i8-rle`。LVGL 9 有 `v9-i8`、`v9-argb8888`，可追加 `-rle` 或 `-lz4`。先查 `targets` 确认机型。转换后的 RLE 文件名后缀是 `.rle`，其他是 `.bin`。脚本需要引用转换后的文件名。转换不改写工程，已有同名文件则报错。
- S5 系列可用 `Name="app_wave.riv"` 引用 `app/wave.riv`。示例 [Drift](../../examples/watchface/drift) 面向 S5 41mm。编译器检查资源头并打包，播放、外部资源和状态机行为受固件版本限制。

## Vela 表盘 manifest.xml

用 `--target` 指定资源 ID。建议从 [Metro](../../examples/watchface/metro/resources/manifest.xml) 开始。资源路径相对于清单。若清单位于 `resources/`，上一级的 `description.xml` 可提供产品码、尺寸和版本，例如 `<watch><deviceType>Q66</deviceType><size>212x520</size><version>1.0.4</version></watch>`。该版本为 65540，显式的 `v:version` 优先。有设备和尺寸声明时会和目标核对。

```xml
<Watchface id="009217364465" name="Metro" width="212" height="520">
  <Resources>
    <Image name="cover" src="art/cover.png" format="indexed8" compressMethod="RLEReversed"/>
    <DataItemText name="time" string="%02d:%02d" fontSize="38" w="182" h="58" align="center" color="#FFFFFF">
      <Content source="timeHour"/>
      <Content source="timeMinute"/>
    </DataItemText>
  </Resources>
  <Theme type="normal" preview="@cover"><Layout ref="@time" x="15" y="180"/></Theme>
  <Theme type="AOD"><Layout ref="@time" x="15" y="212"/></Theme>
</Watchface>
```

`Resources` 用名字声明资源，`Layout` 和 `Item` 通过 `@名称` 引用。支持 Image、ImageArray、Sprite、File、Translation、Widget、Slot 以及 DataItemImageNumber、DataItemImageValues、DataItemPointer、DataItemArcProgressBar、DataItemLineProgressBar、DataItemText。用 `File name="entry" filename="lua/main.lua"` 和 `Layout ref="@entry"` 关联入口，并为脚本所用的其他文件分别声明 File。这里仅读取已声明的文件。

允许 1..32 个正常主题，息屏主题可以没有、共用一份或与正常主题按顺序一一对应。需要在系统里编辑配色、位置和候选项时，在 Watchface 上显式指定 `editable="true"`。版本路径和 Lua 图片选项与上文相同。带有未实现的控件、SKU、高级或交互模式声明时不生成猜测的结果。

## GMF wfDef.json

必须传 `--target`。以下最小工程需要 `images/cover.png` 和 `images/dial.png`。表盘 ID 按字符串保存。实际安装 ID 由编译参数指定。

```json
{
  "name": "Dial", "id": "012345678901", "version": 65537, "previewImg": "cover",
  "elementsNormal": [{"type":"element", "x":0, "y":0, "image":"dial"}]
}
```

- 正常页和可选的 `elementsAod` 分别读 `images/`、`images_aod/`。另一种写法是 `faces` 数组，每项有 `name`、`imageDir`、`elements`，对应多个独立的正常样式。两种写法不可混用。图片名允许省略 .png，暂不支持 JPG。强制索引色可用 `forceIndex256`。
- 支持静态图 `element`、`element_anim`（imageList、animInterval、animRepeat）、`widge_imagelist`（imageIndexList 与帧数相等时，每帧给一个递增阈值。列表更长时，每个位置给出该数值对应的帧号，从 0 算起。例如用两张图给出 24 小时的昼夜变化，编译时只保存发生切换的区间）、`widge_dignum`（数字图集和可选单位图）、`widge_process`（水平进度图和 maximum）。数字的 dataSrc 可以是四位编号加 showCount，也可以用六位编号，末字节高四位是小数精度、低四位为格数。align 的 0/1/2 为右、左、中，spacing 接受有符号字距或存储字节。jumpName 支持系统快捷方式，如同时给出 jumpCode 必须一致。
- `widge_pointer` 使用 `dataSrc`、`image`、`imageRotateX/Y`、`maxValue` 和 `interval`。旋转中心相对图片左上角，取值从 0 到正整数上限，刷新间隔以毫秒计，最小 16。起始角由 `pointerUnknow25` 和 `pointerUnknow26` 按低字节在前合成有符号整数，缺省为零。`allAngle` 为非零扫角，两种角度的单位均为 0.1°。
- 气温的 `imageIndexList` 阈值接受负数及其 16 位无符号表示，例如 65516 对应 −20。逐值映射中的帧号不做温度换算。
- 支持以 `jumpRaw`、`jumpCode`、`prop9Length` 描述的透明点击区和分组。分组可引用静态图及常显数字，可带尺寸、系统跳转和自动布局。正常页与息屏页分别从 `extraProp7Normal` 和 `extraProp7Aod` 查找数字。采用 `faces` 时只查当前样式的 `extraProp7`。数字资源按 `imagelist_0000_0000.png` 的图集号和帧号解析，单图按 `image_0001.png` 解析。
- 普通控件以结构化字段为准。分组解出成员并按新资源表重新编号，不复制 `prop7Raw` 缓存。缺少成员、图帧断号和不支持的分组结构会报告所在样式与控件。带原始数据的分组暂不支持嵌套和快应用跳转。可参考 [GMF 编译和原厂固件运行记录](../../docs/WATCHFACE.md)。
