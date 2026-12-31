# UX 页面、组件和路由

## 文件落点

| 路径 | 职责 |
|---|---|
| `src/manifest.json` | 应用标识、版本、功能声明、权限、设计宽度、页面注册 |
| `src/app.ux` | 应用生命周期、跨页服务。可以只有 `<script>`，页面用 `this.$app.$def` 访问应用定义 |
| `src/pages/item/item.ux` | 在 `router.pages` 写 `"pages/item":{"component":"item"}`，`router.entry` 只写首页目录 |
| `src/components/value-row.ux` | 由父组件 `import`，无需登记为路由 |
| `src/common/` | 共享资源。`/common/logo.png` 从所选源码根解析，检查文件名大小写 |

页面与自定义组件一般为 `<template>…</template>`、`<script>export default {…}</script>`、`<style>…</style>`。根节点用一个能容纳内容的组件，`block` 只用来包一组指令。可见文字放 `text` 内，内联文字可用 `span`。常见图像用 `image`，按钮可用可点击的容器或 `<input type="button" value="确认" @click="save"/>`。避免把浏览器的 button、img、canvas、DOM 方法和 Vue 指令当成默认能力。

## 共享状态放在哪里

在实测的 JSC 构建中，`app.ux` 与页面分别 import 同一文件会各自初始化模块。存储、计时器和 Interconnect 连接等有状态服务只让应用创建一次。页面通过 `this.$app.$def.store` 读取，纯函数可以各处导入。

```js
// app.ux 的 script
import store from './common/store'
export default {
  store,
  onCreate() { this.store.init() }
}
```

应用初始化若异步，向页面提供就绪通知。可在初始化处打印一次业务标记。若同一次启动出现两条相同日志，检查重复导入与生命周期注册。参见[全局数据和方法](veladocs/guide/framework/script/global-data-method.md)。

## 短列表与条件

```html
<template>
  <div class="page">
    <text if="{{busy}}">读取中</text>
    <text elif="{{rows.length === 0}}">暂无记录</text>
    <div else class="rows">
      <div class="row" for="{{rows}}" tid="id" @click="choose($item.id)">
        <text>{{$idx + 1}}. {{$item.name}}</text>
        <text show="{{$item.id === current}}">已选</text>
      </div>
    </div>
  </div>
</template>
<script>
export default {
  private: {
    busy: false,
    current: 'tea',
    rows: [{id:'tea', name:'茶'}, {id:'water', name:'水'}]
  },
  choose(id, evt) { this.current = id }
}
</script>
<style>
.page, .rows { width: 100%; flex-direction: column; }
.rows { flex-shrink: 0; }
.row { height: 64px; flex-shrink: 0; }
</style>
```

**计数正确但一行也看不见时**，先打印数组长度和首项，再看列表前后两个标题的坐标。在手环 10 固件 3.1.33 上，遇到过数据已到、两标题却紧挨着的页面。保留 `if`、`for` 和 `tid`，只为列表外层设置 `width:100%; flex-direction:column; flex-shrink:0`，首行即恢复显示。若内容超出一屏，另给滚动视口确定高度。见[滚动布局](screens.md)。

- `if / elif / else` 写在相邻同级节点上，分支会增删节点。`show` 用于保留组件状态的频繁显隐。
- `for="{{rows}}"` 提供 `$idx` 和 `$item`。具名写法 `for="(i, row) in rows"` 的索引在前。`tid="id"` 填对象的稳定唯一属性名，不带花括号。不要把显示序号用作会插入、重排的记录的持久 ID。
- `onclick="choose($item.id)"` 与 `@click="choose($item.id)"` 均可。先传显式参数，再接事件对象。把复杂业务放进方法，用状态或计算属性驱动模板。不要把 `this`、赋值语句和异步调用塞进模板。
- 页面在 `export default` 上定义方法，读取 `this.current`。把需要更新的字段声明在数据模型里，批量更新时生成新数组一次赋给字段。计算属性示例为 `computed: { total() { return this.rows.length } }`。使用依赖的字段，避免在计算时写回。
- 只对确定不会变化的内容做静态优化。若状态已变而文字不变，查属性是否预声明、模板引用名、作用域和静态标记。

## 组件数据向下，事件向上

父页面在 `template` 前导入。以下父页面假定自身位于 `src/pages/index/index.ux`。

```html
<import name="value-row" src="../../components/value-row"></import>
<template>
  <div>
    <value-row label="{{label}}" onpick="onPick"></value-row>
  </div>
</template>
<script>
export default {
  private: { label:'茶' },
  onPick(evt) { console.info('picked', evt.detail.label) }
}
</script>
```

子组件 `src/components/value-row.ux`

```html
<template>
  <div @click="pick"><text>{{label}} · {{hits}}</text></div>
</template>
<script>
export default {
  props: ['label'],
  data: {hits:0},
  pick() {
    this.hits++
    this.$emit('pick', {label:this.label})
  }
}
</script>
```

自定义组件本地数据用 `data` 对象。驼峰事件 `pickItem` 的监听名为 `onpick-item`。父级以 `evt.detail` 取载荷。不要在子组件复制一次 prop 后期望副本自动随父级更新。

## 状态范围与页面栈

| 声明 | 传入参数能否覆盖 |
|---|---|
| `private` | 保持页面自己的值 |
| `protected` | 允许本应用内部路由覆盖 |
| `public` | 允许内外部路由覆盖，仍应先声明字段 |
| `data` | 不能与前三项在同一组件混用，自定义组件用它 |

`import router from '@system.router'`。`router.push({uri:'/pages/item', params:{id:String(id)}})` 入栈，详情页声明 `protected:{id:''}`。`router.replace` 替换当前页，`router.back()` 返回。自定义过路由的 `path` 以清单为准。传短值或记录 ID，避免在多个页面传整份大对象。

初始化读参数用 `onInit`，要操作已创建的节点用 `onReady`。`onShow` 可能由返回或重新亮屏触发，避免重复创建定时器、重复发请求。只需要可见时运行的监听在 `onHide` 释放，销毁时 `onDestroy` 做最终清理，避免晚到回调改写已销毁页面。跨页共享服务由应用持有，页面只持有自己的订阅。

查阅小米文档的[清单](veladocs/guide/framework/manifest.md)、[循环](veladocs/guide/framework/template/for.md)、[条件](veladocs/guide/framework/template/if.md)、[事件](veladocs/guide/framework/template/event.md)、[组件通信](veladocs/guide/framework/template/component.md)、[页面数据](veladocs/guide/framework/script/page-data.md)、[生命周期](veladocs/guide/framework/script/lifecycle.md)和[路由](veladocs/features/basic/router.md)。
