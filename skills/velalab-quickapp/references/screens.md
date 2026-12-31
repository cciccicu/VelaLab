# 多屏、列表和图像

## 先选坐标系

| 看到的值 | 含义 | 在哪里用 |
|---|---|---|
| `config.designWidth` | 设计稿的基准宽度 D，可以沿用现有项目的 480、336 等值 | UX 样式的 `px` 参照 D 缩放 |
| `screenWidth / screenHeight` | 设备像素 W / H | 预估设计稿可用高度 `H × D / W`，截图和触控按实际像素 |
| `screenDensity` | 设备像素比 | `dp ≈ 设备像素 / screenDensity`，别把 DPI 当作比值 |
| `shape` | UX 媒体查询的形状值 | `rect`、`circle`、`pill-shaped`。VWF 和模拟器状态里的形状枚举另有写法 |

例如 D=480、W=212 时，样式中 40px 的文字约占 18 个物理像素的字号，320px 高的布局约占 141 个像素。宽度等比缩放不会自动利用所有纵向空间。窄手环可以放大文字和点击区域、减少列数。方表按内容决定是否分栏。圆屏将主要信息和触控放在中部，顶部与底部留出弧边。在屏幕最边缘放置返回按钮前，先看真实轮廓截图。

- 默认样式覆盖目标的共同区域，再写差异。小米将 `shape` 查询标为 API Level 2+，`pill-shaped` 和宽高查询为 3+。宽高阈值按 dp 理解，按官方示例写无单位值。布局属性仍可写设计 px。
- 适配分辨率时可读 `@system.device` 的 `getInfo({success: info => …})`，声明 `system.device`。优先用布局和媒体查询，只有业务确实依赖运行数据时才在脚本中分支。
- Toolkit 条件编译由构建配置传入变量，适合生成不同资源包。看清工程如何设置 `process.env` 再使用。VelaLab 快应用常规构建不会按模拟器型号自动定义这些变量。

```css
.page { width: 100%; height: 100%; flex-direction: column; align-items: center; }
.card { width: 88%; flex-direction: row; }
.title { font-size: 34px; color: #ffffff; }
@media (shape: circle) {
  .card { width: 68%; }
}
@media (shape: pill-shaped) {
  .title { font-size: 44px; }
}
@media (max-width: 160) {
  .card { flex-direction: column; }
}
```

## 胶囊屏边距

胶囊屏底部的导航即使在矩形控件树内，也会被圆角遮住。先让两侧按钮远离底端，点按位置和文字都对照带遮罩的截图检查。按理想半圆粗估，半径 `R=W/2`，距底边 `d` 的水平线上，每侧至少缩进 `R−√(2Rd−d²)` 个物理像素（`0≤d≤R`）。以宽 212 的屏幕为例，距底部 20 像素时每侧约缩进 44 像素。按内容最靠近边缘的一侧计算，再乘 `D/W` 转为设计 px。实际轮廓以目标设备为准。

## 让内容滚动

短内容用 `div`。需要滚动时给视口高度、明确方向，避免内容被 Flex 压缩到一屏。示例中 `rows` 每项有 `id` 和 `name`。

```html
<scroll class="viewport" scroll-y="true">
  <div class="items">
    <text class="item" for="{{rows}}" tid="id">{{$item.name}}</text>
  </div>
</scroll>
```

```css
.viewport { width:100%; height:100%; flex-direction:column; }
.items { width:100%; flex-direction:column; flex-shrink:0; }
.item { height:78px; flex-shrink:0; font-size:32px; color:#ffffff; }
```

长数据分页或使用 `list`。直接子节点用 `list-item`，同一 `type` 必须有相同节点结构。`tid` 代表数据身份，`type` 代表可复用的结构。标题、普通行、加载更多分别指定不同的类型。

```html
<list class="viewport">
  <list-item for="{{rows}}" tid="id" type="record">
    <text class="item">{{$item.name}}</text>
  </list-item>
</list>
```

选择器和属性先看对应组件支持表。跨组件边界把样式写在组件自己的文件内。页面空白先看父级尺寸、文字色、遮挡和绑定值。叠放时检查声明顺序与命中区域。需要导入共享样式时，沿用工程可用的 `@import` 并验证实际样式。

## 图片与代码入口

`<image class="icon" src="{{iconPath}}"></image>` 绑定完整字符串，例如 `/common/ok.png`。用显示大小接近目标的素材，尺寸由样式明确指定。避免每一行都解码全屏图。二维码优先查 `qrcode` 的 value、尺寸和颜色支持。在目标机确认码点和背景，不只看占位矩形。

- [布局单位](veladocs/guide/framework/style/page-style-and-layout.md) · [媒体查询](veladocs/guide/framework/style/media-query.md) · [编译条件](veladocs/guide/multi-screens/conditional-compilation.md) · [设备读数](veladocs/features/basic/device.md)
- [通用样式](veladocs/components/general/style.md) · [滚动](veladocs/components/container/scroll.md) · [列表](veladocs/components/container/list.md) · [列表项](veladocs/components/container/list-item.md) · [图片](veladocs/components/basic/image.md) · [二维码](veladocs/components/basic/qrcode.md)
