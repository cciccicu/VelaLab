# PulsePad

用于检查圆屏输入和页面跳转的快应用。36 个按键在 480 设计宽度内排列。首页显示累计输入次数和最后十个字符，可切换大小写。点 Stats 查看统计，再点 Back 检查页面状态。

在 VelaLab 根目录用 `velalab toolchain check --project examples/quickapp/pulsepad` 检查工具链，根据提示补齐工程依赖。使用自己的本地发布签名，运行 `velalab build examples/quickapp/pulsepad --release --target watch --output out`。项目中不包含签名材料。

在表上启动 `org.velalab.pulsepad` 后，可用 `velalab device <实例> widget-tree` 找到按键的可见位置并逐个点击。先输入 `0DQ3GT6JW9`，再切到小写输入 `7kxan0dq3g`。核对末十位、计数和切页后保留的状态。操作步骤见[工程与部署接口](../../../docs/CLI.md)。
