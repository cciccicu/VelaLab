import { setTimeout as delay } from 'node:timers/promises'
import { Controller } from './controller.mjs'
import { profile } from './profile.mjs'
import { waitForGuest } from './session.mjs'

function checkDuration(duration) {
  if (!Number.isFinite(duration) || duration < 0 || duration > 2147483647) throw new RangeError('输入时长无效')
}

// Physical coordinates always refer to the native LCD, even when a client
// consumes scaled frames. Use the controller's single-pointer SDK path.
export async function input(controller) {
  const { screen: { width, height } } = await controller.status()
  function position({ x, y }) {
    if (!Number.isInteger(x) || !Number.isInteger(y) || !(x >= 0 && x < width && y >= 0 && y < height)) {
      throw new RangeError(`触摸点超出 ${width}×${height} 屏幕`)
    }
    return { x, y }
  }

  function touch(point, down) {
    if (typeof down !== 'boolean') throw new TypeError('按下状态必须是布尔值')
    return controller.call('sendMouse', { ...position(point), buttons: down ? 1 : 0 })
  }

  function key(value, down) {
    if (typeof down !== 'boolean') throw new TypeError('按下状态必须是布尔值')
    const eventType = down ? 'keydown' : 'keyup'
    if (Number.isInteger(value) && value > 0 && value <= 0x2ff) {
      return controller.call('sendKey', { eventType, codeType: 'Evdev', keyCode: value })
    }
    if (typeof value !== 'string' || !value.length) throw new Error('须指定按键名或 Linux 输入键码')
    return controller.call('sendKey', { eventType, key: value })
  }

  async function press(value, { duration = 120, signal } = {}) {
    checkDuration(duration)
    signal?.throwIfAborted()
    await key(value, true)
    try {
      await delay(duration, null, { signal })
    } finally {
      await key(value, false)
    }
  }

  async function swipe(from, to, { duration = 300, steps = 12, signal } = {}) {
    checkDuration(duration)
    if (!Number.isInteger(steps) || steps < 1) throw new RangeError('滑动步数无效')
    const start = position(from)
    const end = position(to)
    const stationary = start.x === end.x && start.y === end.y
    if (stationary) steps = 1
    signal?.throwIfAborted()
    let point = start
    await touch(point, true)
    const begin = performance.now()
    try {
      for (let i = 1; i <= steps; i++) {
        const due = begin + duration * i / steps
        if (due > performance.now()) await delay(due - performance.now(), null, { signal })
        signal?.throwIfAborted()
        if (stationary) break
        point = {
          x: Math.round(start.x + (end.x - start.x) * i / steps),
          y: Math.round(start.y + (end.y - start.y) * i / steps)
        }
        await touch(point, true)
      }
    } finally {
      await touch(point, false)
    }
  }

  function tap(point, { duration = 120, signal } = {}) {
    return swipe(point, point, { duration, steps: 1, signal })
  }

  return { touch, tap, swipe, key, press }
}

const driver = /^(?:\[[^\]]+\] \[\s*\d+\] )?\[ap\] \[touch\] touchpad_read: (pressed|released)$/
const touches = new WeakSet()

// For isolated Miwear application tests. Keep the pointer down until the
// selected touch driver has consumed it. A mouse RPC acknowledges the host,
// not the guest's screen, hit test or application callback.
export async function miwearPointer(session) {
  const image = profile(session.device.image.id)
  if (image.manager !== 'xms') throw new Error('需使用 Miwear 触摸驱动')
  const controller = new Controller(session)
  let controls
  try {
    controls = await input(controller)
  } catch (error) {
    controller.close()
    throw error
  }
  async function tap(point, { duration = 180, timeout = 10000, signal } = {}) {
    checkDuration(duration)
    if (!Number.isInteger(timeout) || timeout < 1 || timeout > 2147483647) throw new RangeError('触摸等待时间无效')
    if (touches.has(session)) throw new Error('本次点击尚未结束')
    session.guestLifetime?.throwIfAborted()
    signal?.throwIfAborted()
    touches.add(session)
    try {
      const location = { x: point.x, y: point.y }
      const after = session.log.cursor
      await controls.touch(location, true)
      let down, beforeRelease
      try {
        down = await waitForGuest(session, ({ text }) =>
          driver.exec(text)?.[1] === 'pressed', { after, timeout, signal })
        await delay(duration, null, { signal })
      } finally {
        beforeRelease = session.log.cursor
        await controls.touch(location, false)
      }
      const up = await waitForGuest(session, ({ text }) =>
        driver.exec(text)?.[1] === 'released', { after: beforeRelease, timeout, signal })
      return { pressed: down.value.text, released: up.value.text }
    } finally {
      touches.delete(session)
    }
  }
  return { tap, close: () => controller.close() }
}
