[文档](../README.md) / [官方模拟器](../OFFICIAL.md)

# 官方 SDK 触摸与按键

使用[官方控制模块](CONTROL.md)已连接的 `controller`。输入坐标为设备原始分辨率下的像素，即使预览缩小也要传入原始坐标。触摸按 Toolkit `sendMouse` 的单指方式发送，可逐点操作，也可请求定时动作。取消已按下的动作仍会尝试释放。按键可用 SDK 定义的 W3C 名称或整数 Evdev 键码。

```js
import { input } from './emulator/official/input.mjs'
const deviceInput = await input(controller)
await deviceInput.tap({ x: 66, y: 164 }, { duration: 240 })
await deviceInput.swipe({ x: 10, y: 230 }, { x: 325, y: 230 }, { steps: 14, duration: 500 })
await deviceInput.press('GoBack')
```

`touch({ x, y }, true)` 与 `touch({ x, y }, false)` 分别按下、释放。按键对应 `key('Power', true)` 与 `key('Power', false)`。使用低级操作时由调用方保证正确配对。

Linux 0.1.0 + `vela-watch-5.0` 20250716，336×480 的 PulsePad 依次点击 (66,164)、(105,164)，页面显示计数 2、输入 12。点击 (225,365) 后进入 Stats，能看到 Keys entered 2 和 Last ten 12。另试 SDK 的多点 `sendTouch` 未产生第二个数字，原型仅提供验证过的单指路径。

操作成功返回表示 SDK 逐事件确认接收。此版开发镜像中，GoBack、GoHome、Power、Escape、Evdev 158 和 102 均收到了确认，Stats 页面未见变化。从左向右滑动也没有返回。不能把回执当作客户机的返回、退出或息屏证据。

## 等待 Miwear 触摸驱动

在独占的 Miwear 测试实例上可选用 `miwearPointer`，它从同一会话取得输入通道和系统日志。

```js
import { miwearPointer } from './emulator/official/input.mjs'
const pointer = await miwearPointer(session)
try {
  const result = await pointer.tap({ x: 93, y: 132 }, { duration: 180, timeout: 10000 })
  console.log(result.pressed, result.released)
} finally {
  pointer.close()
}
```

每次只发送一次按下和一次释放。在按下前记录日志游标，收到设备 `[touch] touchpad_read: pressed` 后再保持指定时长，然后发出释放并等待本次 `released`。超时分别作用于两个阶段。按下已被 SDK 接收后，取消或等待失败仍会请求释放。不要同时使用其他输入来源。驱动日志不包含坐标，不能证明特定控件或应用回调已经执行。

Linux 0.2.0、Miwear 5.0 20261106、466×466 测试中，用固定 300 ms 点击 (93,132) 时，曾在更新页面后及另一次首次进入首页时分别看到驱动按下和释放，30 秒内没有收到应用的 Pressed 回调。独立会话改用按下确认和 180 ms 保持后，首页、更新后的同一位置均取得驱动两条记录和应用的 `Pressed 1 1`、`Pressed 1 3`。以上是单机观测，主机负载与初始渲染时序仍会影响输入。

Linux 0.2.0、Miwear 5.0 实验版 20260717、466×466 上也验证了同一流程。在首页 (93,132) 保持 260 ms，进入 Stats 的 (314,408) 保持 300 ms，分别取得按下和释放日志。第一处触发 Pressed 1 1，第二处显示 Stats，页面结果由 [Inspector](INSPECTOR.md#圆屏调试验证) 单独确认。
