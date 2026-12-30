# 表盘编译目标

选择设备时用 [表盘资源目标表](src/catalog.rs) 中的资源 ID。`.fprj` 中的 `DeviceType` 决定画布和默认编码，安装时用的十进制表盘 ID 单独指定。屏幕分辨率相同不代表两个工程可以互换。

| 资源 ID | 工程 DeviceType | 画布 | 可用预览 | 标准图片 | Lua 原生色深 |
|---|---:|---|---|---|---|
| xmb8p | 11 | 336×480 | 230×328、336×480 | BGRA RLE | 32 |
| xmb9 | 366 | 192×490 | 122×310、192×490 | RGB565+A8 RLE | 16 |
| xmb9p | 367 | 336×480 | 230×328、336×480 | BGRA RLE | 32 |
| xmb10、xmb10nfc、xmb11、xmb11nfc | 466 | 212×520 | 134×328、212×520 | BGRA 自适应压缩 | 16 |
| xmb10p | 567 | 336×480 | 230×328、336×480 | BGRA 自适应压缩 | 32 |
| xmrw4 | 365 | 390×450 | 234×270、390×450 | BGRA RLE | 32 |
| xmrw5、xmrw5xring | 465 | 432×514 | 432×514 | BGRA RLE | 不运行 Lua |
| xmrw6 | 565 | 432×514 | 432×514 | BGRA RLE | 32 |
| xmws3 | 362 | 466×466 | 326×326、464×464、466×466 | BGRA RLE | 32 |
| xmws4、xmws4xring、xmws441、xmws541 | 462 | 466×466 | 326×326、464×464、466×466 | BGRA RLE | 32 |
| xmws5 | 562 | 480×480 | 480×480 | BGRA RLE | 32 |

- 表中预览是主屏封面支持的尺寸。FPRJ 的 `Screen.Bitmap` 相对于 `images/`，VWF 的 `preview` 相对于工程目录。小尺寸预览不会改变控件坐标。
- FPRJ 未指定格式时保留标准目录。466、567 上比较真彩压缩前后的整块大小，计入图集每帧长度表，只在不增加体积时启用 RLE。要固定原始编码可指定 `truecolor-raw`。
- FPRJ 用 `standard`、`truecolor-rle`、`truecolor-raw` 选择标准布局，用 `auto`、`i8-rle`、`i8-raw` 选择索引布局。其余三个入口采用索引布局。VWF 的 `images` 可独立控制编码。`indexed_layout` 为 `short` 的两款早期设备只接受共用息屏。其他目标支持每个样式单独配置息屏（`per_theme_aod`），与编辑联动是两项能力。见[四款固件对照](../../docs/WATCHFACE-FIRMWARE.md#多样式息屏与编辑联动)。手环 8 Pro 支持单主屏的全局换色（`global_recolor`），REDMI Watch 4 暂未开放配色。手环 9 的普通真彩图是 [RGB565+A8](../../docs/WATCHFACE-FIRMWARE.md#手环-9-真彩与索引色)，取最近颜色等级。其余用 BGRA，不能把手环 10 和 11 的 Lua 色深照搬到普通控件。独立命令 `targets` 和库函数 `target_capabilities` 从同一份配置生成实际可选值。
- VWF `media` 和样式表的 `@media` 通过 `palette` 查询可编辑配色。对应 `targets` 的 `indexed_layout: named` 选 `variants`，可以切换完整图片。`short` 且 `global_recolor` 为真选 `global`，只可着色单色蒙版。其余 `short` 选 `none`，主屏不能声明 `colors`。查询与打包共用 [Profile 的判断](src/profiles.rs)，具体用法见 [SVG 跟随配色](../../docs/WATCHFACE-SOURCE.md#svg-跟随配色)。
- Lua 的 LVGL `CF_TRUE_COLOR_ALPHA` 随设备使用 3 或 4 字节像素，与普通表盘图片编码彼此独立。普通 S5 的 32 位透明图已经与原生控件逐像素对照。Watch 4 的色深依据见下文。
- 系统弧形文字在手环 9 和 9 Pro 上出现过错字或缺字。这两种工程请用本地字体绘制弧形字，或改用水平系统文字。
- REDMI Watch 6 上使用画布一致的 465 日历工程时显式指定 `--target xmrw6`，将按 565 机型能力处理。没有具体目标的 465 项目仍采用 Watch 5 系列的共同能力，不能加入 Lua。手环 Pro 的旧工程可以复用同画布、不含脚本的独立息屏素材，能力按主工程复核。
- 不提供隐式改尺寸或自动选择另一家编译器。将手环 9 Pro 工程改给 10 Pro 时，即使画布相同，主工程和息屏工程也要一起核对。S5 41mm 默认用 462。若作者在 562 编辑器里专门做了 466×466 的坐标和素材，保留其 480×480 预览，须在 `FaceProject` 显式声明 `v:canvas="466x466"` 并传 `--target xmws541`。这不会把常规 S5 的 480 像素控件缩放到小屏。

## 证据边界

小米手环 8 Pro（M67）和 REDMI Watch 4（N65）只登记编译目标。两者的型号、[代号与资源 ID](https://github.com/hrk666666/firmware-archives-public/blob/fc54f997df6920bf7e0f581fe48a184e9e212ef0/docs/devices-map.json) 与 [Vela 设备定义](https://github.com/YULIANGMAX/VelaWatchFaceEditor/tree/d85509b0bd3daab4bd294e1ada809deef434e4f5/src/app/device-definition/devices) 可互相核对。画布、预览和编码还对照了 [Lua 工程和图片](https://github.com/m0tral/MiWatchLuaWatchfaces)、[AeroTurbine](https://github.com/KadirYurekturk/aeroturbine-watchface)、EasyFace 4.51 输出及两份全量固件（1.6.113、1.6.161）的内置表盘。两者都没有在本仓库增加模拟器预设。手环 8 Pro 的 32 位 Lua 资源依据为公开示例自带的 LVGL 8 真彩透明图。Watch 4 的 N65 1.6.161 系统资源中，`miui_logo.bin` 为 120×120、57,604 字节，`qige.bin` 为 390×450、702,004 字节。两者的 LVGL 8 格式号都为 5，每像素四字节。另从 `phonemute.res` 读到两帧 100×100 的同格式透明图，RLE 步宽为 4，每帧解压 40,000 字节。因此开放 32 位原生图转换，Lua 实际显示待验证。

M67 固件 1.6.113 内置的“数据律动” 267130002 将五种颜色写入文件头后的全局表，偏移 29 为颜色数。主屏的时、分和冒号共 21 帧使用首色、I8 RLE 标志 5，息屏没有换色图。与[公开实现的换色标志](https://github.com/YULIANGMAX/VelaWatchFaceEditor/blob/d85509b0bd3daab4bd294e1ada809deef434e4f5/src/app/core/compiler/image.ts#L262-L305)一致。`inspect --details` 在全局色表与该标志同时出现时列出 `theme.recolor_images`。已核对读写和首色像素，未验证设备上的换色菜单。

对照工程、公开项目和固件内的表盘能说明资源布局、编码、预览和关联机型。固件里的表盘文件不保存原始 XML 的 DeviceType。上表表示 VelaLab 接受的创作配置，不能用来从一个 .face 文件反推出销售型号。`inspect` 给出的预览尺寸候选只用于排查。

[第三轮原厂固件验证](../../docs/WATCHFACE-FIRMWARE.md)与[前两轮记录](../../docs/WATCHFACE-VALIDATION.md)分别列出固件、表盘 ID、版本和看到的画面。另见 [Windows 与早期测试](../../docs/RESULTS.md)。第三轮在 18 个[原厂固件模拟器预设](../../docs/WATCHFACE-FIRMWARE.md#同一资源目标的-esim-版)上运行过部分工程。小米 Watch S4 和 Watch S5 46mm 的 eSIM 版各自与普通版共用一个资源目标。

[本轮 VWF 验证](../../docs/WATCHFACE-VALIDATION.md#vwf-图稿交互和读数)核对了全部 18 个目标的编译、读回与两条构建入口的输出。实装覆盖 16 个资源目标、[22 个原厂固件预设](../../docs/WATCHFACE-FIRMWARE.md#对照组的最终复查)。新增对照的手环 9 NFC、手环 9 Pro 国际版、Watch S4 国际版和 REDMI Watch 6 国际版分别复用原有资源目标。手环 8 Pro 和 REDMI Watch 4 仍只做离线验证。

## 同一布局内的能力差异

[Pace](../../examples/watchface/pace/Pace.vwf) 的纵排在编译时完成，混排本地字体读数用原生数字与横排面板。18 个目标共用同一布局，恢复时长按 `(source:recovery_hours)` 选择，室内跑步按 `(workout:treadmill)` 选择。

以下是编译器按目标开放的功能。未传目标时只接受该格式所对应的机型都能确定的能力。设备固件、系统语言与应用是否已安装仍会改变实际效果。

- 完整实时条件（`conditional_groups`）可用于手环 10、10 Pro、11 系列、REDMI Watch 5 eSIM、Watch 6、小米 Watch S3、S4 和 S5 系列。它们都接受指定运动跳转。普通 REDMI Watch 5 也可打开指定运动，但 3.100.105 在新装表盘后切换条件会停住，465 工程含完整实时条件时要指定 `--target xmrw5xring`。手环 9、9 Pro、普通 Watch 5、手环 8 Pro 和 Watch 4 可用单个整数切换[静态图层、同源图集与有限范围数字](../../docs/WATCHFACE-SOURCE.md#单数据源图层)。同一有界时钟读数的[整值、十位与个位](../../docs/WATCHFACE-FIRMWARE.md#整秒与数位)也能合用。其中手环 8 Pro 和 Watch 4 只有离线验证。
- [完整 SVG](../../docs/WATCHFACE-SOURCE.md#完整-svg)、[路径绘图](../../docs/WATCHFACE-SOURCE.md#路径绘图)、圆角、渐变和页内位图都由编译器生成图片。18 个目标共用这套绘制方式，设备只需显示自己的图片格式。[曲线进度和游标](../../docs/WATCHFACE-SOURCE.md#曲线进度和游标)可[复用当前 SVG 的元素](../../docs/WATCHFACE-SOURCE.md#按元素-id-复用轨迹)，按固定整数范围生成原生状态图集。[分块预绘](../../docs/WATCHFACE-SOURCE.md#分块存储预绘进度)允许一条进度使用多个互不重叠的图集，每块分别计入固件控件数。可用生成的素材组合进度、指针和状态控件。[Regatta](../../examples/watchface/regatta/Regatta.vwf) 的[刻度](../../docs/WATCHFACE-SOURCE.md#径向刻度)按读数选帧，封面用固定角度，主屏和息屏均写入原生时针、分针。
- [按读数循环帧](../../docs/WATCHFACE-SOURCE.md#按读数循环帧)可在全部目标编译为状态图。亮屏和息屏都可用，息屏取决于原厂刷新周期。息屏页的普通帧动画在同一设备不同进入路径上仍出现停帧，继续拒绝，见[逐机对照](../../docs/WATCHFACE-FIRMWARE.md#息屏时钟和帧动画的刷新路径)。
- `animation_clips` 开放给手环 10、11 全系列、REDMI Watch 6、Watch S4 15 周年版、S4 41mm 和两种 S5，共 10 个目标。`0x903` 的一条动画记录可以绑定多个图集并响应点按。普通 S4 与 S4 15 周年版存在差异。见[分段动画](../../docs/WATCHFACE-SOURCE.md#点按切换动画片段)和[固件对照](../../docs/WATCHFACE-FIRMWARE.md#点按切换动画片段)。其他目标仍可用单段动画。
- `timezone_picker` 开放给手环 9 普通版、10 和 11 全系列、Watch S3、S4 和 S5 系列，共 12 个目标。正常页的 `timezone` 热区可选择第二时区，`world_city`（`4014`）按 0–42 标识城市和时制。手环 9 Pro 和 REDMI 系列未确认可用，仍能单独写原有的 `world_hour24` 等时钟字段。见[逐固件记录](../../docs/WATCHFACE-FIRMWARE.md#直接在表盘选择第二时区)。
- `workout_shortcuts` 仅表示能直达具体运动。用 `workouts --target 资源ID` 查询名称和编号。14 个支持参数的目标共有 158 项，另有六项依赖目标。手环 10、11 的普通版和 NFC 版没有开放水域游泳、铁人三项。操场跑见于手环 10 Pro 和两款 S5。S5 41mm 没有浮潜。详见[逐机型表与实测证据](../../docs/WATCHFACE-FIRMWARE.md#运动项目与原生跳转)。可在 `media` 中按[具体项目](../../docs/WATCHFACE-SOURCE.md#按运动项目选择入口)安排不同动作。
- 上述 13 个 `conditional_groups` 目标支持[同一分支轮换面板](../../docs/WATCHFACE-SOURCE.md#再次进入分支时轮换面板)，也都能轮换电量与步数，或仅根据电量改变数字颜色。[步数实际增加的验证](../../docs/WATCHFACE-FIRMWARE.md#轮换期间步数增长)已有八个目标的记录。[独立调试版](../../docs/WATCHFACE-ACTIVITY.md)又验证了 o62、o63、p65、q63，合计 12 个。p62 的单次运动有步数，日累计只看到零。[活动目标](../../docs/WATCHFACE-FIRMWARE.md#活动目标首次取值)另有独立缓存，首次进入目标分支的对照覆盖手环 11、REDMI Watch 5 eSIM 和 Watch S5 46mm。其他数据源和同页重复订阅的组合见[切换时的读数](../../docs/WATCHFACE-SOURCE.md#切换时的读数)。`conditional_weather` 进一步要求原生条件组刷新时能保留正确的当前天气。除 `xmws3`、`xmrw5xring` 外，其余 11 个完整条件目标开放。两款例外在含当前天气的页面上会改用单源状态图，不能等价表示的条件会报错。
- `conditional_editing` 表示开启编辑时，**第一套样式的主屏**能否使用原生条件组。13 个条件目标中只有 Watch S3 未开放。多样式、配色、可编辑组件都会打开编辑入口。S3 的首屏会尝试等价状态图层，其余样式、息屏和不开编辑的单主屏仍能用原生分支。见[安装与样式切换对照](../../docs/WATCHFACE-FIRMWARE.md#可编辑首屏的条件组)。
- `max_branches` 是一个原生条件组的分支数上限，含默认分支。[两张相邻卡片共享读数](../../docs/WATCHFACE-FIRMWARE.md#不同条件的相邻卡片)时按合并后的实际组合数计算。`max_choices` 是一个可编辑组件的候选数上限。手环 10 Pro、11 系列、REDMI Watch 6 与两种 S5 都是 128 和 128。其余完整条件目标为 32 和 32。普通 REDMI Watch 5 为 0 和 32。手环 8 Pro、9、9 Pro 与 Watch 4 为 0 和 255。255 是早期格式读入一个字节的编码上限，尚未验证最大菜单。所有目标的 `max_positions` 都是 15。数量上限不保证可用内存或菜单体验。
- `quick_app_shortcuts` 表示转发任意快应用包名，限手环 10 Pro、11 系列、REDMI Watch 6 和 S5 系列。`quick_app_routes` 列出设备支持的短名称及映射包名。S4 41mm 只解析 `wechat`。用 [`(app: 包名或路由名)`](../../docs/WATCHFACE-SOURCE.md#按应用选择入口) 按目标选择。能否进入页面还取决于系统是否提供该入口或已经安装相应应用，见[实测与对照](../../docs/WATCHFACE-FIRMWARE.md#从表盘启动应用)。
- `lua_entry` 表示能否运行表盘 Lua 控件，`lua_shortcuts` 表示能否从原生热区打开独立脚本页。REDMI Watch 5 和 5 eSIM 的实测固件省略整个 Lua 控件，两个目标只接受原生内容。脚本管理内部视图只需入口能力，见 [Pocket 实测](../../docs/WATCHFACE-FIRMWARE.md#pocket-的三个视图与独立指南页)。
- 通用目标只有手环 10 普通版与 NFC 版开放独立 Lua 页。同属 `xmb9p` 的两个版本行为不同。仅当 VWF [限定固件版本](../../docs/WATCHFACE-SOURCE.md#限定固件版本)为 `M2402B1@2.1.59` 时，工程查询缩小到这个型号并开放独立页。`M2401B1@3.1.190` 和不指定固件的 `xmb9p` 都保留脚本内视图和原生动作。此差异只涉及 Lua 跳页，快应用入口权限不变。
- 系统字重和换行可查 `system_text_weights` 和 `system_text_wrap`。手环 10 Pro 与 Watch S3 只开放折行，滚动、截断等模式需 `system_text_overflow`。可旋转的平面系统文字限手环 10 Pro、11 系列与两种 S5。系统弧形文字未在 8 Pro、9、9 Pro 和 Watch 4 开放。系统数字字体 `system_digits` 适用于手环 10、10 Pro、11 系列、REDMI Watch 6、S4 41mm 与两种 S5。
- 所有已登记目标都接受 `charging_visibility`。手环 9、10、11 的普通版及 10、11 NFC 版已实际接通和断开模拟电源，系统充电提示覆盖时需先退回表盘。`weather_icon` 提供带日夜区分的天气图标编号，手环 11 系列和两款 S5 开放。其他机型可用 `weather`。`linked_options` 用于跨页面共用用户选择，限手环 10 Pro、11 系列、REDMI Watch 6 和两种 S5。
- `training_metrics` 在手环 11、手环 11 NFC 和两款 S5 上提供 `training_state`、`training_load_level`、`recovery_hours`。训练状态入口用 `trainingstatus`。已核对[固件数据路径和无记录时的显示](../../docs/WATCHFACE-FIRMWARE.md#训练状态和恢复时长)。[运动后复查](../../docs/WATCHFACE-ACTIVITY.md#室内跑步和恢复时长)中三台有运动报告但平均心率为 0，q63 运动页无响应，四台均未获得非零训练数据。
- `sources --target`、[字段条件](../../docs/WATCHFACE-SOURCE.md#数据与字体) `(source: 名称)` / `(lacks-source: 名称)` 与编译检查共用字段限制。S5 两个尺寸都有 `wrist_attitude`（横滚、俯仰角），仅 46mm 的 `xmws5` 有 `solar_hours_12`（日出日落的 12 小时制小时），仅 41mm 的 `xmws541` 有 `uv_exposure`（当日 UVA、UVB）。[原厂验证](../../docs/WATCHFACE-FIRMWARE.md#s5-的手腕角度日照与负值)区分了可订阅和实际输入，未确认的 Lua 键留空。
- Rive 入口只开放给两种 S5，两款都实测播放。选择 Lua 的 LVGL 9 图片时请检查 `targets` 输出的 `lvgl9` 列表。手环 9、9 Pro 和 REDMI Watch 5 系列不开放，LZ4 限两种 S5。独立图片转换工具不依赖设备。
- 各工程格式对应同名唯一的资源 ID 列表。选择 `--target` 时填写目录第一列，不能传模拟板代号、硬件型号或工程编号。

## 对齐依据

除源码、预览及资源表的布局对照外，本轮只读检查了原厂 OTA 的内置表盘。o66 普通和 NFC 版共有 11 份内容相同的成品，q66 两版有 7 份。o62 与 o62m 有 23 份相同，o65 与 o65m 有 14 份相同。此处仅以相同内容作为复用基础布局的旁证。

当前版本不再生成历史机型和 Active、Lite 旁支的专用格式。遇到旧工程号应重新选择所需机型的画布、素材和控件，不能仅改数字后发布。
