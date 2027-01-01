[VelaLab](../README.md) / [文档](../docs/README.md)

# 示例工程

下面的命令从仓库根目录执行，假设终端能找到 `velalab`。第一次试用可以先编译表盘，内置编译器无需安装其他工具。还没创建设备时，参照[快速开始](../docs/GETTING-STARTED.md)准备一台手环 10，下面用 `band10` 表示它。

## 快应用

| [计数器](quickapp/tally/src/pages/index/index.ux) | [专注钟](quickapp/focus/src/pages/index/index.ux) | [传个信](quickapp/ping/src/pages/index/index.ux) |
| :---: | :---: | :---: |
| ![点击计数](../docs/screens/o65m-tally.png) | ![暂停计时](../docs/screens/o65m-focus.png) | ![收到手机回复](../docs/screens/o65m-ping.png) |
| 从一次点击学数据绑定 | 用结束时间计算倒计时 | 和 Python 脚本双向通信 |

准备好[快应用工具链](../docs/CLI.md#快应用工程)后，执行 `velalab build examples/quickapp/tally`。把生成的 RPK 拖入设备窗口，从「应用与资源」打开。另两个应用的运行方法和手机端脚本见[三个单页快应用](quickapp/README.md)。

## 一份表盘，三种屏幕

[Flight](watchface/flight/Flight.vwf) 的纸飞机沿着航线移动。打开源码，找一找手环和圆表分别怎样排列时间、电量和步数，再对照[绘制山景的 SVG](watchface/flight/art/sky.svg)。

```sh
velalab build examples/watchface/flight --target xmb9 --output out/band9
velalab build examples/watchface/flight --target xmb10p --output out/band10pro
velalab build examples/watchface/flight --target xmws5 --output out/watchs5
```

选择与你的设备匹配的文件安装。试着改变系统时间，看看纸飞机的位置怎样随秒数变化。[不同屏幕上的运行结果](../docs/WATCHFACE-SVG.md#flight-逐秒核对)

### 看原生控件和 Lua 如何一起刷新

[Layers](watchface/layers/Layers.vwf) 用原生控件显示时间和日期。手环 10 上另有[一个 Lua 计数器](watchface/layers/lua/main.lua)。在已开机的手环 10 上安装，回到表盘，隔几秒截两张图，比较秒数和计数器。

```sh
velalab build examples/watchface/layers --output out/layers
velalab device band10 watchface install out/layers/Layers.face
velalab device band10 watchface list
velalab device band10 screenshot out/layers/first.png
```

如果设备没有自动切换，用 `velalab device band10 watchface set 921736408` 选中 Layers，再执行一次截图命令。几秒后运行 `velalab device band10 screenshot out/layers/second.png`。已有传统工程可以对照 [Pulse.fprj](watchface/pulse/Pulse.fprj) 和 [FPRJ 构建说明](../compilers/watchface/README.md)。

从本地字体到指针动画、主题编辑和天气显示，见[全部表盘示例](watchface/README.md)。

## Canopus 原生模块

| 示例 | 适合学习 |
| --- | --- |
| [Counter](canopus/counter/) | 用 C 写一个训练计数器，将计数保存在模块私有文件中 |
| [Meter](canopus/meter/) | 记录模块激活次数，了解最小的 C 模块结构 |
| [Hydration](canopus/hydration/) | 记录喝水杯数，按设备选择资源，支持多种语言。[手环 10 运行截图](../docs/screens/o66-hydration.png) |
| [Rally](canopus/rally/) | 用 Rust 编写计分器，或通过 [混合工程清单](canopus/rally/Canopus.mixed.toml) 调用 C 计分逻辑 |

Canopus 必须匹配具体固件。先看[如何准备 SDK](../docs/CANOPUS.md#从示例开始)，再按[首次运行一个新模块](../docs/CANOPUS-DEVELOPMENT.md#首次运行一个新模块)选择设备和 Manager。

## 让 Python 扮演手机

简单收发可以直接用[传个信](quickapp/README.md#传个信)。想在通信中加入传感器数据，[Pressure Lab](../emulator/examples/xring_relay_app/) 和 [relay.py](../sdk/python/examples/relay.py) 是一对示例。快应用在设备上读气压，Python 在电脑上通过 Interconnect 发出测量请求、接收结果。使用前确认[目标机型有气压传感器](../docs/SENSORS.md)。更多自动化示例见 [Python SDK](../sdk/python/README.md)。
