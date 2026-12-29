# Light Lab

在同一页观察两种不同的数据。上半屏每秒读一次 `@system.brightness.getValue` 返回的屏幕亮度，并在进入页面时用 `getMode` 查询亮度模式。下半屏只显示 `@system.sensor.subscribeLight` 返回的 `intensity` 和回调次数。没有回调时会保留 `-- lux` 和 `Waiting`。

应用在前台保持亮屏，离开页面时清除定时器并退订。它不会修改亮度模式，也不读取模拟器输入。

## 运行

准备 AIoT Toolkit 2.0.5 和一个已配对的 Watch S5 46mm 实例。以下在仓库根目录运行，示例实例名为 `s5`。使用本机已有工具时，可给 `build` 加上 `--tool-path` 指定 `aiot.cmd` 路径。

```powershell
velalab build emulator/examples/light_app --output .local/light-lab
velalab device s5 quickapp install .local/light-lab/org.velalab.light.debug.1.1.rpk
velalab device s5 wake
velalab device s5 quickapp launch org.velalab.light
velalab device s5 hardware light 2048 128
velalab device s5 widget-tree
velalab device s5 hardware light 22000 1500
velalab device s5 widget-tree
```

观察系统调光时确认页面显示 `Automatic`。如为 `Manual`，先到设备的显示设置中开启自动亮度。每次改变 ADC 输入后，等待数秒让固件重新采样和调光，再读取控件树。截图中数字表示固件返回值，截图像素的亮度不代表面板背光。

## Windows 原厂固件实测

2026 年 12 月 28 日，小米 Watch S5 46mm（`p62`，固件 `4.103.055`），Light Lab 1.1。下表的照度来自只读调试观察，快应用本身没有收到该数值。

| | 较暗 | 较亮 |
|---|---|---|
| HX322x 双通道 ADC | 2048、128 | 22000、1500 |
| 固件内的光感事件 | 11.87 lux | 130.81 lux |
| 快应用读到的屏幕亮度 | 10 | 86 |
| 快应用收到的光感回调 | 0 次 | 0 次 |
| 原厂固件画面 | ![较暗](p62-dim.png) | ![较亮](p62-bright.png) |

系统日志显示应用启动后 `sensor_light` 订阅数由 1 变为 2。用 `--debug` 启动实例，GDB 在这版固件的 `sensor_light_topic_cb` 函数内用硬件断点观察到，入口收到单条 16 字节事件，偏移 8 的浮点照度随输入变化。函数在 `0x107924a6` 将长度右移 5 位来计算条数。在 `0x107924a8` 观察到两次的长度寄存器 `r3` 均为 16，条数寄存器 `r5` 均为 0。函数直接退出，未向 JavaScript 分发这条事件。该结论只适用于本次固件及事件长度。
