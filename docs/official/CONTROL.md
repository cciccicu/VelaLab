[文档](../README.md) / [官方模拟器](../OFFICIAL.md)

# 官方 SDK 无窗口控制

从[独立会话](../OFFICIAL.md#启停日志和终端)中取得已就绪的 `session`。下文模块只用于官方 SDK。调用时使用该会话发布到本机的带认证 gRPC 服务及 2.0.5 控制模块的协议定义。不会开放外部监听、读取其他设备的凭据或操作全局桌面。会话结束后连接自动关闭，也可显式调用 `controller.close()`。

## 设备状态与暂停

```js
import { Controller } from './emulator/official/controller.mjs'
const controller = new Controller(session)
console.log(await controller.status(), await controller.state())
console.log(await controller.setPaused(true))
console.log(await controller.setPaused(false))
```

`status()` 读 SDK 报告的版本、booted 以及屏幕宽高、DPI、形状和设备类型。booted 不代表应用管理服务已可用。暂停和恢复均向 SDK 发一次请求，再读取一次虚拟机状态，分别返回 `requested` 与 `observed`。暂停时不向客户机发命令。Linux 0.1.0 + `vela-watch-5.0` 20250716 实测 RUNNING → PAUSED → RUNNING，恢复后成功安装 PulsePad。未做虚拟机快照。

## 截图与实时帧

```js
import { writeFile } from 'node:fs/promises'
import { screenshot, frames } from './emulator/official/display.mjs'
const still = await screenshot(controller)
if (!still.empty) await writeFile('official.png', still.image, { flag: 'wx' })

const signal = AbortSignal.timeout(30000)
for await (const frame of frames(controller, { width: 168, height: 240, signal })) {
  console.log(frame.width, frame.height, frame.seq, frame.timestampUs, frame.dropped)
  if (!frame.empty) break
}
```

截图发 `getScreenshot`。持续画面订阅 `streamScreenshot`，可直接在循环内消费 `frame.image`。支持 PNG、RGB888 与 RGBA8888，默认原始分辨率 PNG。缩放由 SDK 完成，以回传宽高为准。帧序号跳变时报告 `dropped`，时间戳为设备服务的微秒数字串。静止时可能没有后续帧。中止信号会取消 RPC 并抛出对应错误，提前退出循环也会关闭订阅。空字节标记为 `empty`，黑色的有效图片仍正常返回。

Linux 0.1.0 + `vela-watch-5.0` 20250716，PulsePad 进入页面、点击数字 1，读到 168×240 PNG 流的序号 0、1、2，分别为 717、8643、8033 字节。原始 336×480 RGB888 截图为 483840 字节。实测应用 `resumed` 和 `Page show` 事件均可能早于画面到达，不能用作截图内容已更新的保证。

### 同一页面的帧大小

Linux 0.2.0 + `vela-miwear-watch-5.0-beta` 20260717，运行[框架查询包](MATRIX.md#复现框架查询)，保持首页 PulsePad / 0、API 2 静止，不发送输入。分别订阅三个流，各取序号 0 的首帧。采样前后原尺寸 PNG 截图与中间同尺寸 PNG 流帧逐字节相同。

| SDK 返回尺寸 | 格式 | 每帧图像字节 |
| --- | --- | ---: |
| 466×466 | RGB888 | 651468 |
| 466×466 | PNG | 29702 |
| 233×233 | PNG | 12818 |

此场景的原尺寸 PNG 比 RGB888 少 95.4% 图像字节。SDK 端缩到一半宽高后，PNG 又减少了 56.8%，同时丢失细节。适合预览时按需选择，坐标操作仍用原始分辨率。结果只统计 `image`，未测协议开销、编码耗时、帧率或连续变化场景。先前一次采样在 Page show 后仍取到 2018 字节的黑屏 PNG，结束时画面已变，该组未参与比较。

确认收到正确首页后复现，调用方自行检查画面内容。下例会拒绝空帧及前后 PNG 不一致的场景。

```js
const before = await screenshot(controller)
const samples = []
for (const options of [{ format: 'RGB888' }, {}, { width: 233, height: 233 }]) {
  for await (const frame of frames(controller, { ...options, signal: AbortSignal.timeout(40000) })) {
    if (frame.empty) throw new Error('画面数据为空')
    samples.push(frame)
    break
  }
}
const after = await screenshot(controller)
if (samples.length !== 3 || !samples[1].image.equals(before.image) ||
    !after.image.equals(before.image)) throw new Error('无法确认同一画面')
console.table(samples.map(({ width, height, format, image }) =>
  ({ width, height, format, bytes: image.length })))
```
