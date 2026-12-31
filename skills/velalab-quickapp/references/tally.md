# 可编译例子 · 两页计数器

在空目录运行 `velalab init quickapp --id org.example.tally`。保留模板的 `src/app.ux` 和 `src/common/logo.png`，写入下列三个文件。应用从本地读计数，写入成功后才更新画面。进入详情页传入当前次数。真机固件下可用三个不同的文本状态分别检查初始值、点击和导航。

## src/manifest.json

```json
{
  "package": "org.example.tally",
  "name": "计次",
  "versionName": "1.0",
  "versionCode": 1,
  "minPlatformVersion": 1000,
  "icon": "/common/logo.png",
  "deviceTypeList": ["watch"],
  "features": [{"name":"system.storage"}, {"name":"system.router"}],
  "permissions": [],
  "config": {"designWidth":480},
  "router": {
    "entry":"pages/index",
    "pages":{
      "pages/index":{"component":"index"},
      "pages/detail":{"component":"detail"}
    }
  }
}
```

## src/pages/index/index.ux

```html
<template>
  <div class="page">
    <text class="value">{{count}} 次</text>
    <text class="hint" if="{{note}}">{{note}}</text>
    <div class="add" @click="add">
      <text class="label">记一次</text>
    </div>
    <text class="more" @click="detail">查看详情</text>
  </div>
</template>

<script>
import storage from '@system.storage'
import router from '@system.router'

export default {
  private: { count: 0, note: '正在读取', busy: true, alive: true },
  onInit() {
    storage.get({
      key: 'count',
      default: '0',
      success: value => {
        if (!this.alive) return
        this.count = Number(value)
        this.note = ''
        this.busy = false
      },
      fail: (data, code) => {
        if (this.alive) this.note = '读取失败 ' + code
      }
    })
  },
  add() {
    if (this.busy) return
    const next = this.count + 1
    this.busy = true
    storage.set({
      key: 'count',
      value: String(next),
      success: () => {
        if (!this.alive) return
        this.count = next
        this.note = ''
        this.busy = false
      },
      fail: (data, code) => {
        if (!this.alive) return
        this.busy = false
        this.note = '保存失败 ' + code
      }
    })
  },
  detail() {
    if (!this.busy) router.push({uri:'/pages/detail', params:{total:String(this.count)}})
  },
  onDestroy() { this.alive = false }
}
</script>

<style>
.page {
  width: 100%;
  height: 100%;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  background-color: #101622;
}
.value { font-size: 68px; color: #ffffff; height: 96px; }
.hint { font-size: 28px; color: #ffcc80; height: 42px; }
.add {
  width: 62%;
  height: 86px;
  border-radius: 43px;
  background-color: #85e2c5;
  justify-content: center;
  align-items: center;
}
.label { font-size: 38px; color: #101622; }
.more { font-size: 32px; color: #c3d5eb; margin-top: 18px; height: 58px; }
@media (shape: pill-shaped) {
  .add { width: 82%; height: 116px; }
  .label { font-size: 48px; }
  .more { font-size: 42px; height: 80px; }
}
</style>
```

## src/pages/detail/detail.ux

```html
<template>
  <div class="page">
    <text class="total">已记录 {{total}} 次</text>
    <text class="back" @click="goBack">返回</text>
  </div>
</template>

<script>
import router from '@system.router'
export default {
  protected: { total: '0' },
  goBack() { router.back() }
}
</script>

<style>
.page {
  width: 100%;
  height: 100%;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  background-color: #101622;
}
.total { color: #ffffff; font-size: 42px; height: 70px; }
.back { color: #85e2c5; font-size: 40px; height: 80px; margin-top: 24px; }
</style>
```

## 观察结果

执行 `velalab build`。安装本次生成的 RPK，启动 `org.example.tally`，等待读取提示消失。记下初值 N，点一次「记一次」，检查 N+1。打开详情，检查「已记录 N+1 次」。退出并重新打开，数值应保持。这个操作也适合有存档的设备，无需先清空数据。读取出错时示例保留锁定，避免用初始 0 覆盖已有值。

这是小型语法样例。实际产品要根据数值上限和可视区域处理长数字与错误后的恢复。
