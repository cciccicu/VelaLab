# 选控件与准备图稿

| 想要的效果 | 先选 |
|---|---|
| 实时钟或数值 | `text`。自绘字模用 `digits`，不必画 60 张时间图 |
| 少量图标按状态切换 | `atlas`。时间轴动画用 `animation` |
| 时针、刻度、可量化进度 | `hand`、`ticks`、`gauge`、`line` 或 `arc` |
| 海报、背景、复用矢量图 | `bitmap` + 完整 `svg` 或外部 `vector` |
| 沿曲线前进 | 保留底图，给 VWF `path` 绑定数值、描边或游标 |
| 设备响应交互且原生控件无法表达 | 查 `lua_entry` 和设备脚本 API |

## 数字、状态、帧

以下片段分别置于页面。调整位置以免互相覆盖。

```xml
<digits value="{second}" cells="2" leading-zero="true" src="digits/n{digit}.png"/>
<atlas value="{battery}">
  <frame at="0" src="icons/low.png"/>
  <frame at="20" src="icons/mid.png"/>
  <frame at="80" src="icons/high.png"/>
  <missing src="icons/unknown.png"/>
</atlas>
<animation interval-ms="280" play="ping-pong">
  <frame src="anim/0.png"/>
  <frame src="anim/1.png" duration-ms="560"/>
  <frame src="anim/2.png"/>
</animation>
```

- `digits` 需要 0–9 的字图，例子是 `n0.png` 至 `n9.png`。值含负数、小数则准备相应符号。`velalab watchface glyphs Dial.ttf --size 48 --chars 0123456789 -o glyphs` 可生成统一基线的帧，实际路径要与 `src` 一致。
- 图集用同尺寸帧。省略索引就是从 0 开始顺排。`at` 按阈值递增，`value` 匹配精确整数并可用 `default` 指其余状态。三类不要混在同一组。`missing` 是缺失值。`period="2"` 等做周期映射。`animation_clips` 允许点按切换 `clip`。要跟随秒值时以数据源驱动，普通动画有自己的计时。
- `visible="{charging}"` 与 `hidden="{charging}"` 控制充电状态图层，先查 `charging_visibility`。图片色差先查透明与编码。根 `images="auto"` 让编译器选择，手动强制 `i8-raw/i8-rle` 可能量化超过 256 色的素材。

## 复用封面与指针

`bitmap` 声明静态素材，`image src="#needle"` 才将它画到当前层。放在根下可跨页面复用。避免同一张全屏背景在多个动画帧中重复栅格化。

```xml
<bitmap id="needle" style="width:6px;height:72px">
  <rect style="width:6px;height:72px;border-radius:3px;background-color:#FFCC75"/>
</bitmap>
```

```xml
<group style="left:50%;top:50%;translate:-50% -50%;width:180px;height:180px">
  <ticks count="60" style="stroke:#58697F;stroke-width:2px;tick-length:5px"/>
  <hand src="#needle" value="{minute}"
        style="width:180px;height:180px;center:90px 90px;transform-origin:3px 68px"/>
</group>
```

图片在 0 度朝正上方，`center` 在控件框里，`transform-origin` 在指针图里。轴点对齐。`hand` 接时分秒，`gauge` 用 `value="{battery}"` 配 `start-angle:-108deg; sweep-angle:216deg`。封面可把 `value` 换为静态 `angle="60deg"`。静态角度和实时值不能并用。

```xml
<line value="{steps}" max="{step_target}"
      style="width:160px;height:16px;from:4px 50%;to:156px 50%;
             stroke-width:6px;color:#7EE6C5;background-color:#41434C"/>
<arc value="{second}" max="60"
     style="width:180px;height:180px;radius:84px;stroke-width:4px;color:#FF7655"/>
```

线和弧要设置框、半径或端点，给线宽留边。默认范围 0–100。原生绘制适合连续变化和动态上限。固定范围可用 `render="frames"`，增大 `step` 会预绘。`hide-missing="true"` 需要支持该模式的固定量程。控件整体的 `action` 热区不会跟着游标移动。

## SVG 与曲线

将完整 `<svg viewBox="…">…</svg>` 内联，去掉外层 XML 声明。独立文件写 `<vector src="art/sky.svg" style="width:160px;height:80px"/>`。用其中的 `symbol` 加 `symbol="#plane"`。需要复用轨迹时先在 SVG 内给几何元素命名，再在同一 `vector` 内、`</svg>` 后面放动态路径。

```xml
<vector style="width:180px;height:60px">
  <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 90 30">
    <path id="road" d="M4 24 C27 24 48 6 86 6"
          stroke="#253345" stroke-width="3" fill="none"/>
  </svg>
  <path href="#road" value="{battery}" step="5"
        style="stroke:#89F0CD;stroke-width:4px"/>
</vector>
```

- SVG 在构建时按外框栅格化。默认等比居中。图内 ID、CSS 独立，VWF 选择器不会改图内节点。SVG 文本是静态图形，要明确声明本地 `@font-face` 或转路径。绑定读数放图外。勿依赖脚本、远程资源、宿主字体或 SVG 运行时动画。
- 路径引用底图时不再写 `d`、`viewBox` 或自己的布局框。单独使用 VWF `path` 才自己写 `d` 和大小。曲线用 `marker="#图名"` 或描边，`direction="reverse"` 反向，固定 `progress` 可用于封面。
- 曲线预绘需要 `ceil((max-min)/step)+1` 个采样。步数优先用 `step_progress`，或缩小变化区域、增大步长。`slices="auto"` 会比较 1–8 块的网格，更多分块可直接指定，例如 `slices="3x3"`。分块后连续相同的画面共用一帧，每块最多 255 帧，含缺失帧。压缩编码不减少绘制次数。
- 用户要求设备调色时在 `screen` 声明 `colors="#7EE6C5 #FFB96C"`，`vector` 使用 `color:palette`，SVG 内需变色的部分用 `fill="currentColor"`。封面使用固定颜色。
