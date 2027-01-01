---
name: velalab-quickapp
description: 为小米手环和手表开发或移植 Vela JS 快应用。适用于编写 .ux 页面、调用设备接口、适配不同屏幕，以及解决 RPK 构建和运行问题。
---

# Vela 快应用开发

Vela 快应用用 `.ux` 文件定义页面。每个页面可以包含模板、JavaScript 脚本和样式。写法与 Vue 有些相似，但可用的组件、样式和系统接口由 Vela 提供。遇到不熟悉的用法，从[小米文档索引](references/manual.md)打开相关章节即可，例如[列表循环](references/veladocs/guide/framework/template/for.md)或[通用样式](references/veladocs/components/general/style.md)。

## 工程结构

新建快应用时，在空目录执行以下命令，将 `org.example.tally` 换成应用的包名。

```sh
velalab init quickapp --id org.example.tally
```

模板自带页面和图标。只使用 Vela 系统接口时，通常无需安装 npm 依赖。已有官方工程可以直接打开，沿用原有包名、签名和构建配置。

| 文件 | 用途 |
|---|---|
| `src/manifest.json` | 声明包名、版本、页面路由、系统接口和设计宽度 |
| `src/app.ux` | 处理应用生命周期，管理多个页面共用的服务 |
| `src/pages/index/index.ux` | 示例首页。实际首页由 `router.entry` 指定 |
| `velalab.json` | 指定 VelaLab 的工程类型和工具链，官方工程可以没有这个文件 |

## 页面与交互

将 `src/pages/index/index.ux` 注册到清单的 `router.pages` 时，页面目录填 `pages/index`，`component` 填 `index`。默认路由为 `/pages/index`。

点击「记一次」会调用 `add`，修改 `private` 中声明的 `count`，页面随之更新。

```html
<template>
  <div class="page">
    <text>{{count}} 次</text>
    <text @click="add">记一次</text>
  </div>
</template>

<script>
export default {
  private: { count: 0 },
  add() { this.count += 1 }
}
</script>

<style>
.page { width: 100%; height: 100%; flex-direction: column; align-items: center; justify-content: center; }
</style>
```

需要退出后保留计数或跳转到详情页时，参考[两页计数器示例](references/tally.md)。使用系统接口前，核对清单中的 `features` 和目标设备支持的 API Level。

## 应用状态和手机通信

`app.ux` 和页面分别导入同一个 JavaScript 文件时，可能各自初始化一份模块。存储服务、计时器和手机连接需要跨页共享时，让 `app.ux` 负责初始化，页面通过 `this.$app.$def` 访问。页面重新显示时，注意避免重复订阅。

快应用通过 [Interconnect](references/apis.md) 与手机通信。用 Python 模拟手机端时，可直接使用 VelaLab SDK 的 `session.interconnect`，见 [Python 收发示例](../velalab/references/python.md)。

## 布局与输入

样式中的 `px` 按清单里的 `config.designWidth` 缩放。截图和点击坐标使用设备像素。圆屏和胶囊屏会裁掉边缘内容，底部导航和返回按钮要对照带屏幕轮廓的截图检查。

Vela 的 `input` 支持按钮、复选框和单选框。需要自由输入文字时，可以在手机上编辑后同步，或在应用里提供字符面板。

## 构建与调试

在工程根目录运行 `velalab build`，记下 RPK 路径。默认启用 JSC。用 `velalab inspect 文件.rpk` 核对包名、版本和字节码，检查证书是否存在时加 `--details`。发布时准备好签名并加 `--release`。工具链报错时运行 `velalab toolchain check --project .`，缺少工具链时运行 `velalab toolchain install quickapp`。

在目标机型的原厂固件模拟器上，用 `device_quickapp` 安装 RPK 并按包名启动。用 `device_widget_tree` 找到「记一次」，点击后检查计数是否增加。如果还实现了存储，重新打开应用后再检查一次。

排查问题时，可以在保存或同步处打印短标记，例如 `console.info('tally.save', next)`。先按标记查最近几条日志，追查异常时保留 INFO 级别，部分固件会在这里输出 JS 异常。

## 参考文档

- [模板与脚本](references/ux.md)介绍条件、循环、组件通信和生命周期。
- [控件与事件](references/controls.md)列出常用组件的属性和事件参数。
- [布局与多屏适配](references/screens.md)说明尺寸换算、滚动容器和屏幕边距。
- [系统接口](references/apis.md)提供存储、网络、手机通信和传感器示例。
- [构建与调试](references/run.md)涵盖工具链、签名、安装更新和白屏排查。
