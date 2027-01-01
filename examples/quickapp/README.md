[VelaLab](../../README.md) / [示例工程](../README.md) / 快应用

# 三个单页快应用

每个目录都是独立工程。选一个复制出来，在它的根目录执行 `velalab build` 就能开始改。三个例子共用 [AIoT Toolkit](../../docs/CLI.md#快应用工程)，不用在工程里安装 npm 依赖。

| [计数器](tally/src/pages/index/index.ux) | [专注钟](focus/src/pages/index/index.ux) | [传个信](ping/src/pages/index/index.ux) |
| :---: | :---: | :---: |
| ![计数器显示 2](../../docs/screens/o65m-tally.png) | ![专注钟暂停在 04:59](../../docs/screens/o65m-focus.png) | ![页面收到 Pong](../../docs/screens/o65m-ping.png) |
| 点击和数据绑定 | 计时与页面生命周期 | Interconnect 双向消息 |

截图来自 REDMI Watch 5 eSIM 的原厂固件模拟器（`3.110.078`）。三个例子也在小米手环 9（`3.1.32`）上验证过。

## 运行

先[启动一台设备](../../docs/GETTING-STARTED.md#创建小米手环-10)。从仓库根目录选一条命令，构建你要看的应用。

```sh
velalab build examples/quickapp/tally
velalab build examples/quickapp/focus
velalab build examples/quickapp/ping
```

把生成的 RPK 拖到模拟器窗口，在「应用与资源」中启动。使用终端时，先用 `velalab emulator list` 找到实例标识。下面以 `band10` 上的计数器为例。

```sh
velalab device band10 quickapp install examples/quickapp/tally/dist/org.velalab.tally.debug.1.0.rpk
velalab device band10 quickapp launch org.velalab.tally
```

## 计数器

先看[首页](tally/src/pages/index/index.ux)里的 `count`。点三次「+1」，再点一次「-1」，屏幕会显示 2。试着把每次增加的步长改成 5，再把按钮上的文字一起改掉。

计数只保留在当前页面。要在下次启动时继续计数，参考[本地存储和页面跳转](../../skills/velalab-quickapp/references/tally.md)。

## 专注钟

点「开始」，等一会再暂停。点「继续」接着计时，点「重置」回到五分钟。

[首页](focus/src/pages/index/index.ux)用结束时刻减去当前时间得到剩余时长。页面隐藏时停止刷新，回到页面后重新计算。应用进程退出就会结束计时。想快速观察倒计时结束时的效果，可以把 `duration` 改成 `10 * 1000` 毫秒。

## 传个信

准备好 [Python SDK](../../sdk/python/README.md)，保持模拟器使用内置伴侣。在设备上打开「传个信」，然后在仓库根目录运行[手机端脚本](ping/phone.py)，用自己的实例标识替换 `band10`。

```sh
python examples/quickapp/ping/phone.py band10
```

点「发给手机」。[手环端](ping/src/pages/index/index.ux)发送 `{"type":"ping","seq":1}`，Python 返回 `{"type":"pong","seq":1}`。页面收到对应序号的回复后显示 **Pong**。再点一次，序号加一。按 `Ctrl+C` 结束脚本。

如果一直在等待，在另一个终端运行 `velalab device band10 interconnect messages org.velalab.ping --follow`，检查两个方向的[消息记录](../../docs/CLI.md#调试-interconnect)。
