---
name: velalab-watchface
description: 使用 VelaLab 为小米和 REDMI 穿戴设备制作、编译和调试表盘。适用于新建 VWF 表盘、修改已有的 EasyFace、Vela XML 或 GMF 工程，以及检查 .face 文件。
---

# VelaLab 表盘开发

VelaLab 用 `.vwf` 文件描述一款表盘的布局、样式和动态数据，编译后生成可以安装的 `.face` 文件。已有的 EasyFace、Vela XML 和 GMF 工程可以保留原来的格式和资源目录，具体入口见[兼容工程](references/targets.md)。

## 选择机型

选择编译目标时要考虑屏幕尺寸、形状和可用控件。分辨率相同的两款设备也可能支持不同的数据源和交互方式。

用 `velalab targets watchface` 查询表盘编译目标。MCP 的 `emulator_models` 返回通用资源 ID `astrobox_id`，共用 ID 创建设备时会选标准版。以小米手环 10 为例，编译表盘用 `xmb10`，创建模拟器用 `o66`，安装时用实例标识，如 `lab10`。

## 创建表盘

在空目录运行以下命令，生成带有数字时钟和息屏样式的 `main.vwf`。

```sh
velalab init watchface --target xmb10
```

每个 `.vwf` 文件代表一款独立的表盘。同一工程可以包含多款表盘，共用图片和字体。同一款表盘的不同样式写在同一文件的多个 `screen` 中。

模板会生成安装 ID。更新同一款表盘时保留 `id` 并递增 `version`。ID 是十进制字符串，开头的零也要保留。素材路径相对于引用它的 `.vwf` 文件。

## 显示时间和实时数据

在 `screen` 中添加文字控件，即可显示两位小时和两位分钟。

```xml
<text class="time">{hour24:D2}:{minute:D2}</text>
```

`D2` 表示不足两位时在左边补零。小时和分钟由固件更新。运行 `velalab watchface sources --target xmb10` 可以查询该机型的数据源。查询结果中的 `@minute` 在 VWF 表达式里写成 `minute`。

每个 `screen` 的 `preview` 都要指定一张静态封面，供设备在表盘列表中显示。时间、电量和进度等动态控件直接写在 `screen` 中。背景和固定装饰可以用内联 SVG 绘制。[晨线示例](references/dial.md)展示了如何在一个文件里组合封面、动态时钟、电量环和息屏画面。

## 构建与安装

```sh
velalab targets --project main.vwf
velalab build main.vwf --target xmb10 -o dist/xmb10
velalab inspect dist/xmb10/main.face --details
```

`targets` 列出候选机型、画布尺寸和屏幕形状。需要核对封面尺寸或 Lua 支持时，给 `targets` 加 `--details`。适配多款设备时，每个目标使用独立的输出目录。

在已配对的原厂固件模拟器上，将本次构建输出的 `.face` 路径传给 `device_watchface` 安装。`watchface.current` 为 `true` 时，设备已选中新表盘。核对画面，并观察秒数或分钟是否正常变化。

## 息屏显示

用 `aod` 定义息屏画面。在支持并启用 AOD 的设备上，运行 `velalab device lab10 screen-off` 即可手动灭屏，调试常亮时同样有效。

当 `screen_state` 为 `always_on` 时，截图检查息屏表盘。`off` 表示屏幕已关闭。用 `velalab device lab10 wake` 返回亮屏表盘。

## 参考文档

- [VWF 语法](references/vwf.md)介绍坐标、样式、字体、数据源和条件编译。
- [控件与图形](references/graphics.md)介绍图集、指针、动画、SVG 和自定义轨迹。
- [交互与脚本](references/interaction.md)介绍点击动作、可编辑样式、Lua 和 Rive。
- [工程格式与设备验证](references/targets.md)介绍其他源码格式、产物检查和安装问题。
