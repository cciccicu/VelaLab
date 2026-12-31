# 常用控件的语法差异

[原生 input](veladocs/components/form/input.md) 支持 `button`、`checkbox`、`radio`。自由文本可由手机端输入后用 Interconnect 传回，或提供自己的字符面板。只需选择时，给常用选项即可。

内置控件的事件参数直接取各自的字段。自定义组件通过 `$emit` 上报时读 `evt.detail`。两者不要套用浏览器的 `event.target.value`。

| 用途 | 绑定 | 回调读值 |
|---|---|---|
| [input](veladocs/components/form/input.md) 按钮 | `type="button" value="保存" @click="save"` | 点击事件，不靠 change |
| [switch](veladocs/components/form/switch.md) 开关 | `checked="{{enabled}}" @change="toggle"` | `e.checked` |
| [slider](veladocs/components/form/slider.md) 拖动 | `min="0" max="100" step="5" value="{{level}}"` | `change` 的 `e.progress` 和 `e.isFromUser` |
| [picker](veladocs/components/form/picker.md) 文本选择 | `type="text" range="{{items}}" selected="{{index}}"` | `e.newValue` 是值，`e.newSelected` 是索引 |
| 同一组件的时间选择 | `type="time" selected="08:30"` | `e.hour` 和 `e.minute` |
| [swiper](veladocs/components/container/swiper.md) 翻页 | `@change="pageChanged"` | `e.index` |

### 交互示例

```html
<template>
  <div class="page">
    <text class="value">{{enabled ? '已开' : '已关'}} · {{level}}</text>
    <switch checked="{{enabled}}" @change="toggle"></switch>
    <slider min="0" max="100" step="5" value="{{level}}" @change="adjust"></slider>
  </div>
</template>
<script>
export default {
  private: { enabled: true, level: 35 },
  toggle(e) { this.enabled = e.checked },
  adjust(e) { this.level = e.progress }
}
</script>
<style>
.page { width:100%; height:100%; flex-direction:column; align-items:center; justify-content:center; }
.value { font-size:34px; color:#ffffff; }
</style>
```

实际写设备设置或发请求时，要区分用户输入和程序更新，避免回执再次触发写入。`input` 支持按钮、复选框和单选框。自由文本输入优先复用工程现有键盘或使用候选、数字键等项目内交互，别假定 `type="text"` 会调出系统键盘。含大词典的输入页按需加载，离开时释放页面持有的索引和缓存。

### 二维码与国际化

```html
<qrcode value="{{payload}}" style="width:200px;height:200px;color:#000000;background-color:#ffffff"></qrcode>
```

[二维码](veladocs/components/basic/qrcode.md)传字符串内容。用非空短值检查基础渲染，再换真实数据。保证正方形和对比度，保留白边。若只有白块，比较截图和控件边界、文字内容是否就绪、颜色、设备和固件。仅有节点无法证明图码可扫。

[多语言](veladocs/guide/framework/other/i18n.md)在 `src/i18n/defaults.json` 定义默认资源，例如 `{"counter":{"add":"记一次"}}`，按需添加 `zh-CN.json`、`en.json` 等同结构文件。模板使用 `<text>{{ $t('counter.add') }}</text>`，脚本使用 `this.$t('counter.add')`。在目标屏幕用较长的译文检查裁剪。
