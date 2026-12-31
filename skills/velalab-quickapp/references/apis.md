# 从功能定位 Vela 系统接口

以具体模块文档的接口声明、参数、回调、返回值、错误码和版本为准。清单写 `{"name":"system.fetch"}`，JS 写 `import fetch from '@system.fetch'`。权限按模块单独处理。`@system` 属于设备运行时，无需 npm 安装。`app.canIUse('@system.router.push')` 等能力查询从 API Level 3 起提供，调用前确认当前运行时有查询方法。清单的 `minPlatformVersion` 和固件版本不能直接当作 API Level。

## 读写与失败语义

- [storage](veladocs/features/data/storage.md) 适合小型键值。`get` 成功参数就是值，`default` 是缺键时使用的字符串。`set` 显式传字符串。保存对象时序列化并单独处理反序列化错误。完整用法见[计数器](tally.md)。
- [file](veladocs/features/data/file.md) 适合文件。应用持久数据用 `internal://files/…`，可丢缓存用 `internal://cache/…`。`file.readText` 取结果的 `text` 字段。打包资源、应用 URI、固件路径、电脑路径分属不同层。
- [通用约定](veladocs/features/grammar.md)区分同步、异步、订阅。异步回调常见 `fail(data, code)`，不要把两个参数写反。保留短上下文和原始错误码。订阅看该 API 指定的 `callback` 和取消方法。页面退出时取消持续任务，丢弃过期请求的回调。

```js
import file from '@system.file'

const uri = 'internal://files/note.txt'
file.writeText({
  uri, text: '明天继续',
  success: () => file.readText({
    uri,
    success: result => console.info('note', result.text),
    fail: (data, code) => console.error('read', code, data)
  }),
  fail: (data, code) => console.error('write', code, data)
})
```

## 网络请求和手机消息分开诊断

[fetch](veladocs/features/network/fetch.md) 的回调版 `success` 收到响应，`code` 是 HTTP 状态，`data` 的类型受 `responseType` 影响。Promise 版成功对象还包一层 `data`。选择一种写法，避免多解一层或重复 JSON.parse。以下 URL 由调用者传入。

```js
import fetch from '@system.fetch'

function readText(url, done, error) {
  fetch.fetch({
    url, method: 'GET', responseType: 'text',
    success: response => {
      if (response.code >= 200 && response.code < 300) done(response.data)
      else error('HTTP', response.code)
    },
    fail: (data, code) => error(data, code)
  })
}
```

连接手机的蓝牙状态、HTTP 请求与手机应用的消息通道要分别观察。若进入 fail，记录 Vela 码，查设备网络状态和伴侣支持。若进入 success 返回 4xx/5xx，先看 URL、方法、`header` 和服务响应。

[Interconnect](veladocs/features/network/interconnect.md) 声明 `system.interconnect`。把连接及监听者放到和业务一致的生命周期里。长连接交给应用持有，页面隐藏或销毁时解除自己的订阅，别让页面互相覆盖回调。

```js
import interconnect from '@system.interconnect'

const channel = interconnect.instance()
channel.onmessage = event => console.info('peer.in', event.data)
channel.onerror = event => console.error('peer', event.code, event.data)
channel.getReadyState({
  success: result => {
    if (result.status !== 1) return
    channel.send({
      data: {type:'ping', seq:1},
      success: () => console.info('peer.sent'),
      fail: (data, code) => console.error('peer.send', code, data)
    })
  },
  fail: (data, code) => console.error('peer.state', code, data)
})
```

[Python 手机端](../../velalab/references/python.md)用 `session.interconnect` 收发。MCP 用 `device_interconnect` 的 `messages` 查 `from_device`，用 `send` 向同一包名发 `text` 或 `base64`。真机联调核对包名和协议。

手环 10（3.1.33）实测中，手机端收到数据后，快应用的 `send` 回调仍未触发。发送下一片时避免等待回调，用对端带 `seq` 的回复确认收件。

## 传感器

声明 `system.sensor`。下列片段由一个页面独占订阅，`private` 字段放在当前页面。高频数据先聚合，再按显示需要更新控件。

```js
import sensor from '@system.sensor'

export default {
  private: { x: 0, watching: false },
  onShow() {
    if (this.watching) return
    this.watching = true
    sensor.subscribeAccelerometer({
      interval: 'normal',
      callback: v => { if (this.watching) this.x = v.x }
    })
  },
  stopWatching() {
    if (!this.watching) return
    this.watching = false
    sensor.unsubscribeAccelerometer()
  },
  onHide() { this.stopWatching() },
  onDestroy() { this.stopWatching() }
}
```

用 `device_hardware` 查 `input` 的轴数和单位后写入一个已知向量。对照 `samples`、应用回调和画面。不要默认硬件输入和应用返回值单位一致。

## 按任务找原文

| 功能 | 查阅章节 |
|---|---|
| 上下文、路由与版本 | [app](veladocs/features/basic/app.md) · [router](veladocs/features/basic/router.md) · [设备](veladocs/features/basic/device.md) · [版本](veladocs/guide/version/index.md) |
| 蓝牙、下载与网络状态 | [bluetooth](veladocs/features/system/bluetooth.md) · [request](veladocs/features/network/request.md) · [network](veladocs/features/system/network.md) |
| 传感器、定位与电池 | [sensor](veladocs/features/system/sensor.md) · [geolocation](veladocs/features/system/geolocation.md) · [battery](veladocs/features/system/battery.md) |
| 媒体与反馈 | [录音](veladocs/features/system/record.md) · [音频](veladocs/features/other/audio.md) · [振动](veladocs/features/system/vibrator.md) · [提示](veladocs/features/other/prompt.md) |
| 专项 | [国际化](veladocs/guide/framework/other/i18n.md) · [后台约束](veladocs/guide/framework/other/background-running.md) · [内存优化](veladocs/guide/best-practice/memory.md) |
