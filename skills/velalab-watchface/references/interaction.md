# 交互、编辑与脚本

## 实时分支

```xml
<choose style="left:50%;top:68%;translate:-50% 0;width:100px;height:8px">
  <when test="{battery} &lt; 20">
    <rect style="width:100%;height:8px;background-color:#EE763B"/>
  </when>
  <otherwise>
    <rect style="width:100%;height:8px;background-color:#77D3BE"/>
  </otherwise>
</choose>
```

`choose` 放在页面顶层或展开后位于顶层的 `group`。比较整数用 `== != &lt; &lt;= &gt; &gt;=`、`and/or` 和括号。XML 属性里的小于号必须转义。先检查目标 `conditional_groups` 和 `max_branches`。缺少完整条件组时，单整数源切换静态图片、背景或同源状态图可由编译器合成。不同动态字段、动作或位置不能随意互换。多面板按分支再次进入轮换用 `<when test="…" cycle="forward">` 和至少两个 `panel`。

没数据时按控件支持用 `unavailable="{weather_icon}"`、`hide-missing="true"`、图集 `missing` 等。天气、健康和训练数据能编译，不代表设备有同步过数据。

## 点击与编辑

- 透明热区用 `<tap action="timer" style="left:40px;top:240px;width:120px;height:60px"/>`。图文整体可点就包在 `<panel action="steps">`。原生动作包括 `weather`、`settings`、`alarm`、`calendar`、`hrm`、`stopwatch`。息屏不放点击动作。
- 运动入口查 `velalab watchface workouts --target xmb11` 后写 `action="workout:hiking"` 等。快应用跳转写 `action="app:org.example.tally"`，先查 `quick_app_shortcuts` 和允许的路由，再核实设备上已安装。
- 同一布局有多套素材时，`<screen themes="Day|Night" preview="images/{theme}/cover.png">` 会逐套展开。也可逐屏写唯一 `theme`。息屏可省略、全局一张不写 theme，或按能力 `per_theme_aod` 为每套各写同名 `aod`。多个样式、配色或位置会启用设备编辑，第一主屏还要考虑 `conditional_editing`。
- `options` 放顶层。`default` 对应候选的 `name`。各自提供缩略图，实际内容另写。目标限制见 `max_choices`。只移动时使用 `position` 列出候选点和一个 `panel`。检查 `max_positions`。`linked_options` 支持 `link="1"` 等在主屏和息屏按名字共享选择，同页不能同时用联动和可选位置。

```xml
<options default="Timer" focus="img/focus.png" style="top:52%;height:60px">
  <choice name="Timer" thumbnail="img/timer.png" action="timer">
    <text style="text-align:center">倒计时</text>
  </choice>
  <choice name="Walk" thumbnail="img/walk.png" action="steps">
    <text style="text-align:center">{steps} 步</text>
  </choice>
</options>
```

## 原生控件与 Lua 分工

| 需求 | 实现 |
|---|---|
| 原生时钟旁有自绘区 | `screen` 直属的 `lua` 入口，需 `lua_entry`。两部分各自刷新 |
| 同一脚本里的菜单、详情、返回 | 在 Lua 中创建对象树，显示和隐藏容器。保持脚本自己的局部状态 |
| 点击表盘热区打开单独脚本页 | `action="lua:lua/detail.lua"`，另需 `lua_shortcuts` |
| Rive 作品 | 核对 `rive`，页面直属 `<rive src="art/scene.riv"/>`，在实际固件核对动画 |

下例是根元素内的片段，要求有对应资源。每页 Lua 和 Rive 入口各至多一个。编译器收集选中的入口与脚本动作，动态加载的依赖要用根下 `files` 显式声明，目录递归。只有使用原生转码图片时才按需在根上加 `lua-images="native"`，脚本引用相应的 `.bin`。

```xml
<files media="(supports:lua_entry)" src="lua/icons/"/>
<screen preview="cover.png">
  <text style="top:15%;text-align:center">{hour24:D2}:{minute:D2}</text>
  <lua media="(supports:lua_entry)" src="lua/main.lua"/>
  <tap media="(supports:lua_shortcuts)" action="lua:lua/detail.lua"
       style="top:72%;width:100%;height:60px"/>
</screen>
```

Lua 使用固件提供的绑定。下例表达创建一个居中按钮并切换文字的做法，具体字体和事件能力随固件而异。

```lua
local lv = require("lvgl")
local button = lv.Object(nil, {
  w = 140, h = 64, align = lv.ALIGN.CENTER,
  bg_color = 0x203448, bg_opa = 255, border_width = 0
})
button:clear_flag(lv.FLAG.SCROLLABLE)
button:add_flag(lv.FLAG.CLICKABLE)
local label = lv.Label(button, {
  text = "0", align = lv.ALIGN.CENTER, text_color = 0xffffff,
  text_font = lv.Font("MiSans-Demibold", 28, "normal")
})
label:clear_flag(lv.FLAG.CLICKABLE)
local n = 0
button:onevent(lv.EVENT.CLICKED, function()
  n = n + 1
  label:set({text = tostring(n)})
end)
```

脚本区域避免遮住原生时间和捕获别处的触摸。按 `lv.HOR_RES()`、`lv.VER_RES()` 定位。脚本内切页可用 `old:add_flag(lv.FLAG.HIDDEN)`、`next_page:clear_flag(lv.FLAG.HIDDEN)`。用 `SCRIPT_PATH` 定位随包资源。VWF 的 XML id 在编译期使用，不提供给 Lua 查找节点。脚本卸载后需持久化的状态另行设计。
