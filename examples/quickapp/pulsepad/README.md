# PulsePad

用这个快应用检查屏幕边缘的按键是否好点、翻页时输入是否保留。[首页](src/pages/index/index.ux)按 480 设计宽度排布 36 个按键，显示累计输入次数和最后十个字符。点 Stats 查看统计，再点 Back 返回。

本示例保留官方 npm 工程结构，可直接用 `velalab build examples/quickapp/pulsepad` 构建调试包。准备好自己的发布签名后，运行 `velalab build examples/quickapp/pulsepad --release --output out`。默认使用共享 Toolkit。要使用示例 `package.json` 中启用 JSC 的 `release` 脚本，请先安装项目依赖，再[显式配置构建命令](../../../docs/CLI.md#快应用工程)。

## 试一试

启动 `org.velalab.pulsepad` 后，先输入 `123ABC`。点 Stats，查看输入次数是否为 6。返回首页，切到小写，再输入 `abcd1`。这时计数应为 11，输入框只保留末十位 `23ABCabcd1`。

## 不同屏幕上的差异

在 [REDMI Watch 5 eSIM 的截图](../../../docs/screens/o65m-pulsepad.png)中，每行显示 5 个键，最后一行是 P 到 T。U 到 Z 没有出现在首屏。想定位这个问题，可以在亮屏时运行 `velalab device band10 widget-tree`，将 `band10` 换成自己的设备标识，然后对照截图查看每行实际放下了几个键。详见[控件检查](../../../docs/DESKTOP.md#调试工具)。
