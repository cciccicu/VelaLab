# VWF 源码语法

## 作品、页面与路径

- UTF-8 XML。小写根 `<watchface id="0000921" name="Mint" version="65537">`。ID 是 1–12 位十进制字符串，保留左侧零。更新原作沿用 ID 并递增版本码。`--id` 临时覆盖，别让示例 ID 覆盖用户的作品。
- 工程设置可只写 `{"type":"watchface","target":"xmb10"}`。每份 `.vwf` 的路径相对自身所在目录。其下任意子目录都可放素材。`{target}` 展开为资源 ID，`{canvas}` 如 `212x520`，`{theme}` 展开为样式名。生成物和脚本递归打包目录分开。
- 每个 `screen` 需要 `preview`，填符合目标尺寸的图片或 `#位图名`。一个或多个主屏按顺序排列，第一个是默认样式。可选 `aod` 无独立封面。根下至多一个 `style`。文件中先画背景再画前景。根还可放可复用 `bitmap` 和脚本资源 `files`。
- 全屏图片按其实际尺寸放置。分辨率不同需各自资源，或使用按框渲染的矢量图。多目标时别忘了模板里 `screen media` 的原始宽高条件和模板封面的尺寸。
- `firmware="M2401B1@3.1.190"` 用于对已支持的具体产品和固件进一步限缩能力。没有确切需求让编译器按目标处理。它和实例的型号代号是不同字段。

## 局部坐标与编译期样式

| 语法 | 如何排版 |
|---|---|
| `left`、`top` | 从父框左上角开始，默认零。没有网页文档流 |
| `width`、`height` | 百分比按父框对应轴，文字默认满宽、行高框默认字号。给大字留够高度 |
| `translate: -50% -50%` | 按自身宽高偏移。配合 `left:50%; top:50%` 居中 |
| `group` | 编译时展开，给子元素提供坐标和文字样式。不会自动裁剪或滚动 |
| `row`、`column` | 编译期横排或竖排。设置 `gap`、`justify-content`、`align-items`，对齐取 `start/center/end` |
| `panel` | 固件保留的一组控件，可整组点按或旋转。明确边界，子项坐标相对它 |
| `rect` | 指定宽高和填充或边框。`border-radius` 制作圆角，`opacity` 独立控制透明度 |

`px` 对应目标像素。`vw/vh/vmin/vmax` 参照整个画布。`calc(100% - 32px)` 的加减两侧留空格，算式里写 `0px`。长度只乘除无单位数。`min/max/clamp` 比较相同量纲。`font-size:clamp(22px, 10vmin, 42px)` 随目标变化，不读设备实时数据。

选择器用独立的标签、类、ID，逗号并列。行内样式高于 ID、类、标签，同级后写覆盖。要由媒体查询覆盖的属性放入样式表。文字颜色、字体、字号、字距、对齐可继承。颜色用 `#RGB` 或 `#RRGGBB`。

## 动态文字和字体

```xml
<watchface id="0000921" name="Mint">
  <screen preview="images/{target}.png">
    <text class="clock">{hour24:D2}:{minute:D2}</text>
    <text id="steps" cells="5">{steps}</text>
    <text style="top:74%;height:34px">{month:D2}/{day:D2}</text>
  </screen>
  <aod><text class="clock" id="dim">{hour24:D2}:{minute:D2}</text></aod>
  <style>
    @font-face { font-family: Dial; src: url("fonts/Dial.ttf"); }
    text { text-align:center; }
    .clock { top:32%; height:64px; font-family:Dial; font-size:46px; color:#7EE6C5; }
    #steps { top:58%; height:44px; font-family:Dial; font-size:32px; }
    #dim { color:#61706B; }
  </style>
</watchface>
```

上例依赖本地字体和目标封面。在两个时刻验证 09:59 → 10:00，观察冒号、字距和最大位数。

- `sources` 的 `name` 如 `@hour`，VWF 写 `{hour}`，FPRJ 可用编号 `code`，Vela XML 查 `manifest`，Lua 查 `dataman`。大小写敏感。`{hour24:D2}` 固定 24 小时，`{hour:D2}` 使用对应小时源。字段不能写 JS 算式。
- `D2` 表示整数至少两位，不足补零，本地数字最多 15 格，`F1/F2` 为小数位。`{battery}%` 是字段和字面单位。整点、跨日、步数过万时检查变化。
- `system` 文字由固件排版，适合动态字符串，字号 1–255px，每条最多 15 个动态字段，重复引用分别计数。`system-digits`、旋转、字重、溢出效果先查目标能力。系统弧文半径为 1–1023px，用 `arc-text` 的 `center/radius/start-angle/sweep-angle`。
- 本地 TTF/OTF 在构建时生成常量图和数字格。确认数字、冒号、负号、小数点和实际单位字形。变长数给够 `cells`，包括符号和小数点，单位另算。星期、月份可用 `{weekday:abbr}`、`{month:abbr}`。混排多个变长数时看编译提示核对各自格数。不要把任意动态字符串交给静态字形集。

## 条件编译与运行时

```xml
<text media="(source: recovery_hours)">恢复 {recovery_hours:F1} 小时</text>
<text media="(lacks-source: recovery_hours)">运动 {exercise_minutes} 分钟</text>
```

```css
.clock { font-size:42px; }
@media (min-width:300px) and (shape:rounded-rect) {
  .clock { font-size:60px; }
}
@media (shape:round), (target:xmb10) {
  .clock { top:40%; }
}
```

`media` 选择节点和整棵子树，未选中的资源不读取。`@media` 只改属性。尺寸以目标画布像素计算，形状写 `pill / rounded-rect / round`。`and` 同时满足，逗号表示或。能力如 `(supports:lua_entry)`、`(lacks:lua_shortcuts)`。上限用 `min-branches`、`min-choices`、`min-positions`。`(source: …)` 只说明可以编译。低电量等实时判断用 `choose`。无读数与确实为 0 要分别处理。
