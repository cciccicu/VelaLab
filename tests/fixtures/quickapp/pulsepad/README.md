# PulsePad 调试样本

这个固定工程用于复现固件、增量编译与应用生命周期测试。日常开发请从[快应用示例](../../../../examples/quickapp/README.md)开始。

在仓库根目录运行 `velalab build tests/fixtures/quickapp/pulsepad`。默认调试包位于本目录的 `dist/org.velalab.pulsepad.debug.1.0.rpk`。[跨固件升级验证](../../../../docs/OFFLINE.md)按此路径读包。发布包需要自行准备签名。

- [Guest Tools 交互检查](../../../../emulator/examples/guest_matrix/interaction.rs)按包名、键盘文本和统计页验证点击与页面跳转。
- [官方模拟器热更新](../../../../emulator/official/verify/watch.mjs)复制 `src` 和 `package.json`，替换页面中的 `PulsePad` 字样来比较构建结果。
- [Trail 表盘](../../watchface/trail/resources/manifest.xml)第三个按钮用包名打开本应用。构建命令为 `velalab build tests/fixtures/watchface/trail`。

原布局保留用于复现。480 设计宽度下共 36 个键，[REDMI Watch 5 eSIM 的实际首屏](o65m.png)每行排五个，最后一行是 P 到 T。
