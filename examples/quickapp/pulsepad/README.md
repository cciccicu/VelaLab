# PulsePad

用于检查圆屏输入和页面跳转的快应用。36 个按键在 480 设计宽度内排列。首页显示累计输入次数和最后十个字符，可切换大小写。点 Stats 查看统计，再点 Back 检查页面状态。

本示例保留官方 npm 工程结构，可直接用 `velalab build examples/quickapp/pulsepad` 构建调试包。准备好自己的发布签名后，运行 `velalab build examples/quickapp/pulsepad --release --output out`。默认使用共享 Toolkit。要使用示例 `package.json` 中启用 JSC 的 `release` 脚本，请先安装项目依赖，再[显式配置构建命令](../../../docs/CLI.md#快应用工程)。

在表上启动 `org.velalab.pulsepad` 后，可用 `velalab device <实例> widget-tree` 找到按键的可见位置并逐个点击。先输入 `0DQ3GT6JW9`，再切到小写输入 `7kxan0dq3g`。核对末十位、计数和切页后保留的状态。操作步骤见[工程与部署接口](../../../docs/CLI.md)。
