[VelaLab](../README.md) / [文档](../docs/README.md)

# 示例工程

下面的命令从仓库根目录执行，假设终端能找到 `velalab`。第一次试用可以先编译表盘，内置编译器无需安装其他工具。还没创建设备时，参照[快速开始](../docs/GETTING-STARTED.md)准备一台手环 10，下面用 `band10` 表示它。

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

## 快应用和原生模块

| 快应用 · [PulsePad](quickapp/pulsepad/) | Canopus · [Hydration](canopus/hydration/) |
| --- | --- |
| <img src="../docs/screens/o65m-pulsepad.png" height="230" alt="REDMI Watch 5 eSIM 上的 PulsePad，当前画面只能看到前 30 个键"> | <img src="../docs/screens/o66-hydration.png" height="230" alt="手环 10 上的喝水记录"> |
| 输入几个字符，切到统计页，再返回检查状态。示例保留官方 npm 工程目录。 | 点「记录一杯」观察计数和目标，再切换表盘，检查数据是否按预期保存。 |

### PulsePad

准备好[快应用工具链](../docs/CLI.md#快应用工程)后，执行 `velalab build examples/quickapp/pulsepad`。把输出的 RPK 拖到设备窗口，打开应用，按[示例步骤](quickapp/pulsepad/README.md)检查按键和翻页。

上图来自 REDMI Watch 5 eSIM 的原厂固件 `3.110.078`。页面定义了 36 个键，首屏只能看到 30 个。可以在控件树里选中键盘，检查容器宽度、按键宽度和外边距对每行按键数量的影响。

### Hydration

Canopus 必须匹配具体固件。先读[如何准备 SDK](../docs/CANOPUS.md#从示例开始)，再按[首次运行一个新模块](../docs/CANOPUS-DEVELOPMENT.md#首次运行一个新模块)选择设备和 Manager。想看模块怎样针对不同屏幕使用不同素材，打开 [Canopus.toml](canopus/hydration/Canopus.toml)。

## 让 Python 扮演手机

[Pressure Lab](../emulator/examples/xring_relay_app/) 和 [relay.py](../sdk/python/examples/relay.py) 是一对示例。快应用在设备上读气压，Python 在电脑上通过 Interconnect 发出测量请求、接收结果。使用前确认[目标机型有气压传感器](../docs/SENSORS.md)。更多自动化示例见 [Python SDK](../sdk/python/README.md)。
