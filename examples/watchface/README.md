[VelaLab](../../README.md) / [示例工程](../README.md) / 表盘

# 表盘示例

想改一张简单的表盘，先看 [Mint](mint/Mint.vwf)。想看同一份代码怎样适配不同屏幕，从 [Flight](flight/Flight.vwf) 开始。以下命令在仓库根目录执行，目标是小米手环 10。

```sh
velalab build examples/watchface/mint --target xmb10
```

| 想学什么 | 打开这些文件 |
| --- | --- |
| 字体、时间和息屏 | [Mint](mint/Mint.vwf) 使用本地字体。[Layers](layers/Layers.vwf) 同时展示原生时间和 Lua 计数器 |
| 绘制和复用 SVG | [Flight](flight/Flight.vwf) 沿航线移动纸飞机。[Regatta](regatta/Regatta.vwf) 绘制指针和刻度。[Transit](transit/Transit.vwf) 用一个文件画出列车和桥 |
| 设备上的实时数据 | [Pace](pace/Pace.vwf) 以步数控制游标。[Skies](skies/Skies.vwf) 处理天气和世界时间。[Solstice](solstice/Solstice.vwf) 根据电量换色 |
| 主题和自选组件 | [Sky](sky/Sky.vwf) 复用布局。[Duo](duo/Duo.vwf) 同步亮屏和息屏配置。[Shift](shift/Shift.vwf) 支持调整卡片和配色 |
| 点击、动画和脚本 | [Deck](deck/Deck.vwf) 用卷轴表示秒数。[Orbit](orbit/Orbit.vwf) 组合仪表与进度。[Pocket](pocket/Pocket.vwf) 在 Lua 脚本内切换视图 |

## 已有其他格式的工程

- **FPRJ**　[Pulse](pulse/Pulse.fprj) · [Journal](journal/Journal.fprj) · [Kite](kite/Kite.fprj) · [Drift](drift/Drift.fprj)
- **Vela XML**　[Metro](metro/resources/manifest.xml)
- **GMF**　[Relay](relay/wfDef.json)

选用不同型号时，先核对[示例支持的编译目标](../../compilers/watchface/README.md#从项目开始)和[机型差异](../../compilers/watchface/PROFILES.md)。按自己的作品修改时，请更换表盘 ID，以免安装时替换原表盘。
